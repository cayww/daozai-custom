//! AI Agent 工具审批：本地 127.0.0.1 HTTP 服务接收 hook 的 PermissionRequest，
//! 岛仔弹卡片让用户决定，决定后回复 hook；超时/离开则把决定权交还终端。
//!
//! 协议与 Claude Code / Codex 的 PermissionRequest hook 对齐（参照 fly-island 的实现）：
//! - POST /claude/permission-request  Claude Code 原生 HTTP hook
//! - POST /codex/permission-request   Codex 经脚本转发
//! - Authorization: Bearer <token>    token 存在 agent-approval.json
//! - 请求体：{session_id,cwd,tool_name,tool_input,permission_suggestions}
//! - 响应：Claude 期望的 hookSpecificOutput JSON；`{}` 表示交还终端
//!
//! 安全：只绑定 127.0.0.1、校验 Bearer token、120s 超时、关闭时全部交还终端。

use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{atomic::{AtomicBool, Ordering}, Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};


#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Agent { ClaudeCode, Codex }

impl Agent {
    #[cfg(test)]
    fn path(self) -> &'static str {
        match self { Self::ClaudeCode => "/claude/permission-request", Self::Codex => "/codex/permission-request" }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decision { Allow, AllowAlways, Deny, Terminal }

#[derive(Debug, Clone)]
pub(crate) struct ApprovalRequest {
    pub(crate) id: u64,
    pub(crate) agent: Agent,
    pub(crate) tool_name: String,
    /// 给卡片显示用的参数摘要（已截断）。
    pub(crate) summary: String,
}

#[derive(Default)]
struct Queue {
    next_id: u64,
    pending: Vec<Pending>,
}

struct Pending {
    request: ApprovalRequest,
    /// 服务端回复给 hook 的通道：None 表示请求线程已离开（挂断/超时）。
    answer: Option<Decision>,
    done: bool,
}

impl Queue {
    fn add(&mut self, mut request: ApprovalRequest) -> u64 {
        self.next_id += 1;
        request.id = self.next_id;
        self.pending.push(Pending { request, answer: None, done: false });
        self.next_id
    }
    fn visible(&self) -> Vec<ApprovalRequest> {
        self.pending.iter().filter(|p| !p.done && p.answer.is_none()).map(|p| p.request.clone()).collect()
    }
    fn decide(&mut self, id: u64, decision: Decision) -> bool {
        if let Some(p) = self.pending.iter_mut().find(|p| p.request.id == id && !p.done) {
            p.answer = Some(decision);
            true
        } else { false }
    }
    fn take_answer(&mut self, id: u64) -> Option<Decision> {
        if let Some(p) = self.pending.iter_mut().find(|p| p.request.id == id) {
            // 只有真正拿到决策才结束请求。之前无条件写 done=true，会让 pending()
            // 在 250ms 后变空：岛内审批面板打不开，设置页也看不到待处理项。
            if p.answer.is_some() { p.done = true; p.answer.take() } else { None }
        } else { None }
    }
    fn settle(&mut self, id: u64) {
        if let Some(p) = self.pending.iter_mut().find(|p| p.request.id == id) { p.done = true; }
    }
    fn hand_back_all(&mut self) {
        for p in &mut self.pending {
            if !p.done && p.answer.is_none() { p.answer = Some(Decision::Terminal); }
        }
    }
    fn retain_active(&mut self) {
        self.pending.retain(|p| !p.done);
    }
}

pub(crate) struct Shared {
    queue: Mutex<Queue>,
    changed: Condvar,
    enabled: AtomicBool,
    token: String,
}

impl Shared {
    fn queue(&self) -> MutexGuard<'_, Queue> { self.queue.lock().unwrap_or_else(PoisonError::into_inner) }
    pub(crate) fn set_enabled(&self, on: bool) { self.enabled.store(on, Ordering::Relaxed); }
    pub(crate) fn enabled(&self) -> bool { self.enabled.load(Ordering::Relaxed) }
    pub(crate) fn pending(&self) -> Vec<ApprovalRequest> { self.queue().visible() }
    pub(crate) fn decide(&self, id: u64, d: Decision) -> bool {
        let ok = self.queue().decide(id, d);
        self.changed.notify_all();
        ok
    }
}

static SERVICE: std::sync::OnceLock<(Arc<Shared>, u16)> = std::sync::OnceLock::new();

fn config_path() -> PathBuf { crate::model::config_dir().join("agent-approval.json") }

#[derive(Serialize, Deserialize)]
struct ApprovalConfig { #[serde(default = "default_port")] port: u16, #[serde(default)] token: String }
fn default_port() -> u16 { 47830 }

fn load_config() -> (ApprovalConfig, bool) {
    let mut cfg: ApprovalConfig = fs::read_to_string(config_path()).ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or(ApprovalConfig { port: default_port(), token: String::new() });
    let mut changed = false;
    if cfg.token.len() != 64 || !cfg.token.bytes().all(|b| b.is_ascii_hexdigit()) {
        use ring::rand::{SecureRandom, SystemRandom};
        let mut bytes = [0u8; 32];
        if SystemRandom::new().fill(&mut bytes).is_ok() {
            cfg.token = bytes.iter().map(|b| format!("{b:02x}")).collect();
            changed = true;
        }
    }
    if cfg.port == 0 { cfg.port = default_port(); changed = true; }
    (cfg, changed)
}

fn save_config(cfg: &ApprovalConfig) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// 启动审批服务（幂等，进程内只起一次）。返回实际监听端口。
pub(crate) fn start() -> Result<u16, String> {
    if let Some((_, port)) = SERVICE.get() { return Ok(*port); }
    let (cfg, changed) = load_config();
    if changed { save_config(&cfg)?; }
    let listener = TcpListener::bind(("127.0.0.1", cfg.port))
        .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
        .map_err(|e| format!("无法启动审批服务：{e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let shared = Arc::new(Shared {
        queue: Mutex::new(Queue::default()),
        changed: Condvar::new(),
        enabled: AtomicBool::new(false),
        token: cfg.token,
    });
    let accepting = Arc::clone(&shared);
    thread::Builder::new().name("daozai-approval".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let shared = Arc::clone(&accepting);
            let _ = thread::Builder::new().spawn(move || handle_request(&shared, stream));
        }
    }).map_err(|e| e.to_string())?;
    let _ = SERVICE.set((shared, port));
    Ok(port)
}

pub(crate) fn service() -> Option<&'static Arc<Shared>> { SERVICE.get().map(|(s, _)| s) }

/// 给 hook 安装用的凭据：端口与 token（从 agent-approval.json 读，与服务端一致）。
pub(crate) fn credentials() -> (u16, String) {
    let (cfg, _) = load_config();
    (cfg.port, cfg.token)
}

/// 关闭时把所有等待中的请求交还终端，避免 AI 卡住。
pub(crate) fn hand_back_all() {
    if let Some(shared) = service() {
        shared.queue().hand_back_all();
        shared.changed.notify_all();
    }
}

fn read_http(stream: &mut TcpStream) -> Option<(String, HashMap<String, String>, Vec<u8>)> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line).ok()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_owned();
    let path = parts.next()?.to_owned();
    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 { break; }
        if line == "\r\n" || line == "\n" { break; }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }
    let len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    if len == 0 || len > 256 * 1024 { return None; }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).ok()?;
    Some((format!("{method} {path}"), headers, body))
}

fn write_http(stream: &mut TcpStream, status: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{}",
        body.as_bytes().len(), body
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn summarize(input: &Value) -> String {
    let mut parts = Vec::new();
    for key in ["command", "file_path", "path", "pattern", "url", "prompt", "query"] {
        if let Some(v) = input.get(key).and_then(|v| v.as_str()) {
            let short: String = v.chars().take(160).collect();
            parts.push(format!("{key}: {short}"));
        }
    }
    if parts.is_empty() {
        let text = input.to_string();
        text.chars().take(200).collect()
    } else {
        parts.join(" · ")
    }
}

fn handle_request(shared: &Arc<Shared>, mut stream: TcpStream) {
    let Some((request_line, headers, body)) = read_http(&mut stream) else {
        write_http(&mut stream, "400 Bad Request", "{}");
        return;
    };
    // token 鉴权：只接受 Bearer <token>。
    let authorized = headers.get("authorization")
        .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
        .is_some_and(|v| v == shared.token);
    if !authorized { write_http(&mut stream, "401 Unauthorized", "{}"); return; }

    let path = request_line.split_whitespace().nth(1).unwrap_or("");
    let agent = match path {
        "/claude/permission-request" => Agent::ClaudeCode,
        "/codex/permission-request" => Agent::Codex,
        "/claude/activity" => { write_http(&mut stream, "200 OK", "{}"); return; }
        _ => { write_http(&mut stream, "404 Not Found", "{}"); return; }
    };

    let value: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => { write_http(&mut stream, "400 Bad Request", "{}"); return; }
    };
    let session_id = value["session_id"].as_str().unwrap_or("").to_owned();
    if session_id.is_empty() { write_http(&mut stream, "400 Bad Request", "{}"); return; }
    let tool_name = value["tool_name"].as_str().unwrap_or("").to_owned();
    let request = ApprovalRequest {
        id: 0,
        agent,
        tool_name: tool_name.clone(),
        summary: summarize(&value["tool_input"]),
    };

    // 关闭或未开启审批：立刻交还终端，装了 hook 也没有副作用。
    if !shared.enabled() {
        write_http(&mut stream, "200 OK", "{}");
        return;
    }

    let id = shared.queue().add(request);
    shared.changed.notify_all();

    // 每 250ms 检查：用户决定 / 超时 / 客户端挂断（读不到数据说明 agent 放弃）。
    let deadline = Instant::now() + Duration::from_secs(120);
    let answer = loop {
        {
            let mut queue = shared.queue();
            if let Some(d) = queue.take_answer(id) { break Some(d); }
        }
        if Instant::now() >= deadline {
            shared.queue().decide(id, Decision::Terminal);
            shared.changed.notify_all();
            continue;
        }
        // 探活：对端关闭时 read() 返回 0，立刻结束等待。
        let mut probe = [0u8; 1];
        match stream.peek(&mut probe) {
            Ok(0) => {
                shared.queue().settle(id);
                shared.changed.notify_all();
                break None;
            }
            _ => {}
        }
        let (queue, _timeout) = shared.changed.wait_timeout(
            shared.queue(), Duration::from_millis(250)
        ).unwrap_or_else(PoisonError::into_inner);
        drop(queue);
    };
    shared.queue().retain_active();

    let response = match answer {
        Some(Decision::Allow) => hook_response("allow", None),
        Some(Decision::AllowAlways) => hook_response("allow", value.get("permission_suggestions")),
        Some(Decision::Deny) => hook_response("deny", None),
        _ => "{}".to_owned(),
    };
    write_http(&mut stream, "200 OK", &response);
}

/// Claude Code PermissionRequest hook 的响应格式。
/// `updatedPermissions` 只回传本次会话有效的规则，不写用户配置文件。
fn hook_response(behavior: &str, suggestions: Option<&Value>) -> String {
    let mut decision = json!({ "behavior": behavior });
    if behavior == "allow" {
        if let Some(rules) = suggestions.and_then(|v| v.as_array()) {
            let session_rules: Vec<Value> = rules.iter().filter_map(|r| r.as_object()).map(|r| {
                let mut r = r.clone();
                r.insert("destination".into(), json!("session"));
                Value::Object(r)
            }).collect();
            if !session_rules.is_empty() {
                decision["updatedPermissions"] = json!(session_rules);
            }
        }
    } else {
        decision["message"] = json!("Denied in Daozai");
    }
    json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_paths() {
        assert_eq!(Agent::ClaudeCode.path(), "/claude/permission-request");
        assert_eq!(Agent::Codex.path(), "/codex/permission-request");
    }

    #[test]
    fn hook_response_allow_deny_handback() {
        let allow = hook_response("allow", None);
        assert!(allow.contains("\"behavior\":\"allow\""));
        let deny = hook_response("deny", None);
        assert!(deny.contains("\"behavior\":\"deny\""));
        assert!(deny.contains("Denied in Daozai"));
    }

    #[test]
    fn session_rules_only() {
        let suggestions = json!([{"type":"allow","rule":"Bash(npm *)"}]);
        let r = hook_response("allow", Some(&suggestions));
        assert!(r.contains("\"destination\":\"session\""));
    }

    #[test]
    fn summarize_prefers_command() {
        let s = summarize(&json!({"command":"npm test","file_path":"a.rs"}));
        assert!(s.contains("npm test"));
    }

    #[test]
    fn pending_request_stays_visible_until_decided() {
        let mut queue = Queue::default();
        let id = queue.add(ApprovalRequest {
            id: 0,
            agent: Agent::Codex,
            tool_name: "shell".into(),
            summary: "git status".into(),
        });
        assert_eq!(queue.visible().len(), 1);
        assert!(queue.take_answer(id).is_none());
        assert_eq!(queue.visible().len(), 1, "未决策时不能从待处理列表消失");
        assert!(queue.decide(id, Decision::Allow));
        assert!(queue.visible().is_empty(), "决策后应立即从待处理列表消失");
        assert_eq!(queue.take_answer(id), Some(Decision::Allow));
    }
}
