//! AI Agent 工具审批：本地 127.0.0.1 HTTP 服务接收 hook 的 PermissionRequest / AskUserQuestion，
//! 岛内直接展开面板让用户决定，决定后回复 hook；超时/交还则把决定权还给工具。
//!
//! 协议参考 BrimDeck 的 AgentHook / NoticeWire 设计（Apache-2.0，见 THIRD_PARTY_NOTICES.txt）：
//! - POST /claude/permission-request  Claude Code 原生 HTTP hook
//! - POST /codex/permission-request   Codex 经脚本转发
//! - POST /workbuddy/permission-request WorkBuddy / CodeBuddy 经脚本转发
//! - POST /claude/question-request   Claude Code PreToolUse 的 AskUserQuestion
//! - Authorization: Bearer <token>    token 存在 agent-approval.json
//!
//! 安全：只绑定 127.0.0.1、校验 Bearer token、120s 超时、关闭时全部交还工具。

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
pub(crate) enum Agent { ClaudeCode, Codex, WorkBuddy }

impl Agent {
    #[cfg(test)]
    fn path(self) -> &'static str {
        match self {
            Self::ClaudeCode => "/claude/permission-request",
            Self::Codex => "/codex/permission-request",
            Self::WorkBuddy => "/workbuddy/permission-request",
        }
    }
    fn label(self) -> &'static str {
        match self { Self::ClaudeCode => "Claude Code", Self::Codex => "Codex", Self::WorkBuddy => "WorkBuddy" }
    }
    /// 该工具在 hook 等待期间是否自己显示确认框；为 true 时岛内要提供「在工具中处理」。
    fn holds(self) -> bool { matches!(self, Self::Codex | Self::WorkBuddy) }
    /// 是否接受 permission_suggestions 的 always 按钮。
    fn suggestions(self) -> bool { matches!(self, Self::ClaudeCode) }
    pub(crate) fn suggestions_available(self) -> bool { self.suggestions() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decision { Allow, Always(usize), Deny, Terminal }

#[derive(Debug, Clone)]
pub(crate) struct Suggestion {
    pub(crate) label: String,
    rule: Value,
}

#[derive(Debug, Clone)]
pub(crate) struct ApprovalRequest {
    pub(crate) id: u64,
    pub(crate) agent: Agent,
    pub(crate) tool_name: String,
    /// 标题（请求运行命令 / 请求修改文件 / 请求使用某工具）。
    pub(crate) title: String,
    /// 给卡片显示用的内容摘要（命令 / 文件 / URL）。
    pub(crate) code: String,
    /// 给状态胶囊和 tooltip 用的短摘要。
    pub(crate) summary: String,
    /// Claude Code 提供的其它允许方式，转成岛内按钮。
    pub(crate) suggestions: Vec<Suggestion>,
    /// 工具是否还在等 hook；为 true 时显示「在工具中处理」。
    pub(crate) holds: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct QuestionOption { pub(crate) key: String, pub(crate) label: String, description: Option<String> }

#[derive(Debug, Clone)]
pub(crate) struct Question {
    pub(crate) id: String,
    pub(crate) header: Option<String>,
    pub(crate) prompt: String,
    pub(crate) options: Vec<QuestionOption>,
    pub(crate) allow_other: bool,

}

#[derive(Debug, Clone)]
pub(crate) struct QuestionRequest {
    pub(crate) id: u64,
    pub(crate) agent: Agent,
    pub(crate) tool_name: String,
    pub(crate) questions: Vec<Question>,
}

#[derive(Debug, Clone)]
pub(crate) struct QuestionAnswer {
    pub(crate) id: String,
    pub(crate) keys: Vec<String>,
    pub(crate) text: String,
}

enum PendingKind { Approval(ApprovalRequest), Question(QuestionRequest) }
enum Outcome { Decision(Decision), Question(Vec<QuestionAnswer>) }

#[derive(Default)]
struct Queue {
    next_id: u64,
    pending: Vec<Pending>,
}

struct Pending {
    kind: PendingKind,
    decision: Option<Decision>,
    question_answer: Option<Vec<QuestionAnswer>>,
    done: bool,
}

impl Queue {
    fn next(&mut self) -> u64 { self.next_id += 1; self.next_id }

    fn add_approval(&mut self, mut request: ApprovalRequest) -> u64 {
        let id = self.next();
        request.id = id;
        self.pending.push(Pending { kind: PendingKind::Approval(request), decision: None, question_answer: None, done: false });
        id
    }

    fn add_question(&mut self, mut request: QuestionRequest) -> u64 {
        let id = self.next();
        request.id = id;
        self.pending.push(Pending { kind: PendingKind::Question(request), decision: None, question_answer: None, done: false });
        id
    }

    fn visible_approvals(&self) -> Vec<ApprovalRequest> {
        self.pending.iter().filter_map(|p| match &p.kind {
            PendingKind::Approval(r) if !p.done && p.decision.is_none() => Some(r.clone()),
            _ => None,
        }).collect()
    }

    fn visible_questions(&self) -> Vec<QuestionRequest> {
        self.pending.iter().filter_map(|p| match &p.kind {
            PendingKind::Question(r) if !p.done && p.question_answer.is_none() => Some(r.clone()),
            _ => None,
        }).collect()
    }

    fn decide(&mut self, id: u64, decision: Decision) -> bool {
        if let Some(p) = self.pending.iter_mut().find(|p| p.id() == id && !p.done) {
            p.decision = Some(decision);
            true
        } else { false }
    }

    fn answer_question(&mut self, id: u64, answers: Vec<QuestionAnswer>) -> bool {
        if let Some(p) = self.pending.iter_mut().find(|p| p.id() == id && !p.done) {
            p.question_answer = Some(answers);
            true
        } else { false }
    }

    fn take_answer(&mut self, id: u64) -> Option<Outcome> {
        let p = self.pending.iter_mut().find(|p| p.id() == id)?;
        // 只有真正拿到回答才结束请求；未回答时靠 done=false 保持在 pending 里。
        if let Some(d) = p.decision.take() { p.done = true; return Some(Outcome::Decision(d)); }
        if let Some(a) = p.question_answer.take() { p.done = true; return Some(Outcome::Question(a)); }
        None
    }

    fn settle(&mut self, id: u64) {
        if let Some(p) = self.pending.iter_mut().find(|p| p.id() == id) { p.done = true; }
    }

    fn hand_back_all(&mut self) {
        for p in &mut self.pending {
            if p.done { continue; }
            match &p.kind {
                PendingKind::Approval(_) if p.decision.is_none() => p.decision = Some(Decision::Terminal),
                PendingKind::Question(_) if p.question_answer.is_none() => p.question_answer = Some(Vec::new()),
                _ => {}
            }
        }
    }

    fn retain_active(&mut self) { self.pending.retain(|p| !p.done); }
}

impl Pending {
    fn id(&self) -> u64 {
        match &self.kind { PendingKind::Approval(r) => r.id, PendingKind::Question(r) => r.id }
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
    pub(crate) fn pending(&self) -> Vec<ApprovalRequest> { self.queue().visible_approvals() }
    pub(crate) fn pending_questions(&self) -> Vec<QuestionRequest> { self.queue().visible_questions() }
    pub(crate) fn decide(&self, id: u64, d: Decision) -> bool {
        let ok = self.queue().decide(id, d);
        self.changed.notify_all();
        ok
    }
    pub(crate) fn answer_question(&self, id: u64, answers: Vec<QuestionAnswer>) -> bool {
        let ok = self.queue().answer_question(id, answers);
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

/// 关闭时把所有等待中的请求交还工具，避免 AI 卡住。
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

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(|v| v.as_str()).unwrap_or("").to_owned()
}

fn normalize(name: &str) -> String {
    name.chars().filter(|c| c.is_ascii_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn summarize(input: &Value) -> String {
    let mut parts = Vec::new();
    for key in ["command", "file_path", "path", "pattern", "url", "prompt", "query"] {
        if let Some(v) = input.get(key).and_then(|v| v.as_str()) {
            let short: String = v.chars().take(160).collect();
            parts.push(format!("{key}: {short}"));
        }
    }
    if parts.is_empty() { input.to_string().chars().take(200).collect() } else { parts.join(" · ") }
}

fn approval_title(tool: &str, args: &Value) -> String {
    if normalize(tool) == "applypatch" { return crate::t!("appr.wants_change_file").to_owned(); }
    if args.get("command").and_then(|v| v.as_str()).is_some() { return crate::t!("appr.wants_run_command").to_owned(); }
    if args.get("file_path").or_else(|| args.get("path")).or_else(|| args.get("url")).is_some() { return crate::t!("appr.wants_change_file").to_owned(); }
    crate::t!("appr.wants_use_tool", tool = tool)
}

fn approval_code(args: &Value) -> String {
    for key in ["command", "file_path", "path", "pattern", "url"] {
        if let Some(v) = args.get(key).and_then(|v| v.as_str()) { return v.chars().take(600).collect(); }
    }
    args.to_string().chars().take(600).collect()
}

fn scope_suffix(rule: &Value) -> String {
    match rule.get("destination").and_then(|v| v.as_str()) {
        Some("session") => crate::t!("appr.scope_session").to_owned(),
        Some("localSettings") | Some("projectSettings") => crate::t!("appr.scope_project").to_owned(),
        Some("userSettings") => crate::t!("appr.scope_all_projects").to_owned(),
        _ => String::new(),
    }
}

fn suggestion_label(rule: &Value) -> String {
    let suffix = scope_suffix(rule);
    let label = match rule.get("type").and_then(|v| v.as_str()) {
        Some("addRules") => {
            let rules = rule.get("rules").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let first = rules.first().and_then(|r| r.get("ruleContent").or_else(|| r.get("toolName"))).and_then(|v| v.as_str()).unwrap_or("");
            crate::t!("appr.always_allow_with_scope", what = first, scope = suffix)
        }
        Some("addDirectories") => {
            let dirs = rule.get("directories").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let first = dirs.first().and_then(|v| v.as_str()).unwrap_or("");
            crate::t!("appr.allow_access_with_scope", what = first, scope = suffix)
        }
        Some("setMode") => crate::t!("appr.switch_mode", scope = suffix),
        _ => crate::t!("appr.allow_with_scope", scope = suffix),
    };
    label.chars().take(40).collect()
}

fn parse_suggestions(agent: Agent, value: &Value) -> Vec<Suggestion> {
    if !agent.suggestions() { return Vec::new(); }
    value.get("permission_suggestions").and_then(|v| v.as_array()).cloned().unwrap_or_default()
        .into_iter().filter_map(|rule| {
            let mut stored = rule.clone();
            stored["destination"] = json!("session");
            let label = suggestion_label(&stored);
            Some(Suggestion { label, rule: stored })
        }).take(3).collect()
}

fn parse_questions(args: &Value) -> Vec<Question> {
    let Some(list) = args.get("questions").and_then(|v| v.as_array()) else { return Vec::new(); };
    list.iter().enumerate().filter_map(|(i, q)| {
        let prompt = q.get("question").and_then(|v| v.as_str()).unwrap_or("");
        if prompt.is_empty() { return None; }
        let options = q.get("options").and_then(|v| v.as_array()).cloned().unwrap_or_default()
            .into_iter().enumerate().filter_map(|(j, o)| {
                let label = o.get("label").and_then(|v| v.as_str())?;
                Some(QuestionOption {
                    key: j.to_string(),
                    label: label.to_owned(),
                    description: o.get("description").and_then(|v| v.as_str()).map(str::to_owned),
                })
            }).collect();
        Some(Question {
            id: i.to_string(),
            header: q.get("header").and_then(|v| v.as_str()).map(str::to_owned),
            prompt: prompt.to_owned(),
            options,
            allow_other: q.get("multiSelect").and_then(|v| v.as_bool()).unwrap_or(false) || q.get("allowOther").and_then(|v| v.as_bool()).unwrap_or(false),
        })
    }).take(4).collect()
}

fn handle_request(shared: &Arc<Shared>, mut stream: TcpStream) {
    let Some((request_line, headers, body)) = read_http(&mut stream) else {
        write_http(&mut stream, "400 Bad Request", "{}");
        return;
    };
    let authorized = headers.get("authorization")
        .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
        .is_some_and(|v| v == shared.token);
    if !authorized { write_http(&mut stream, "401 Unauthorized", "{}"); return; }

    let path = request_line.split_whitespace().nth(1).unwrap_or("");
    enum Route { Approval(Agent), Question }
    let route = match path {
        "/claude/permission-request" => Route::Approval(Agent::ClaudeCode),
        "/codex/permission-request" => Route::Approval(Agent::Codex),
        "/workbuddy/permission-request" | "/codebuddy/permission-request" => Route::Approval(Agent::WorkBuddy),
        "/claude/question-request" => Route::Question,
        "/claude/activity" => { write_http(&mut stream, "200 OK", "{}"); return; }
        _ => { write_http(&mut stream, "404 Not Found", "{}"); return; }
    };

    let value: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => { write_http(&mut stream, "400 Bad Request", "{}"); return; }
    };
    let session = text(&value, "session_id");
    if session.is_empty() { write_http(&mut stream, "400 Bad Request", "{}"); return; }
    let tool_name = text(&value, "tool_name");
    let args = value.get("tool_input").cloned().unwrap_or_else(|| json!({}));

    if !shared.enabled() { write_http(&mut stream, "200 OK", "{}"); return; }

    let mut approval_agent = Agent::ClaudeCode;
    let mut approval_suggestions: Vec<Suggestion> = Vec::new();
    let mut question_request: Option<QuestionRequest> = None;
    let (id, question) = match route {
        Route::Approval(agent) => {
            approval_agent = agent;
            approval_suggestions = parse_suggestions(agent, &value);
            let request = ApprovalRequest {
                id: 0, agent, tool_name: tool_name.clone(),
                title: approval_title(&tool_name, &args),
                code: approval_code(&args),
                summary: summarize(&args),
                suggestions: approval_suggestions.clone(),
                holds: agent.holds(),
            };
            (shared.queue().add_approval(request), false)
        }
        Route::Question => {
            if normalize(&tool_name) != "askuserquestion" { write_http(&mut stream, "200 OK", "{}"); return; }
            let questions = parse_questions(&args);
            if questions.is_empty() { write_http(&mut stream, "200 OK", "{}"); return; }
            let request = QuestionRequest { id: 0, agent: Agent::ClaudeCode, tool_name, questions };
            question_request = Some(request.clone());
            (shared.queue().add_question(request), true)
        }
    };
    shared.changed.notify_all();

    let deadline = Instant::now() + Duration::from_secs(120);
    let outcome = loop {
        if let Some(outcome) = shared.queue().take_answer(id) { break Some(outcome); }
        if Instant::now() >= deadline {
            if question { shared.queue().answer_question(id, Vec::new()); }
            else { shared.queue().decide(id, Decision::Terminal); }
            shared.changed.notify_all();
            continue;
        }
        let mut probe = [0u8; 1];
        if matches!(stream.peek(&mut probe), Ok(0)) {
            shared.queue().settle(id);
            shared.changed.notify_all();
            break None;
        }
        let (queue, _) = shared.changed.wait_timeout(shared.queue(), Duration::from_millis(250))
            .unwrap_or_else(PoisonError::into_inner);
        drop(queue);
    };
    shared.queue().retain_active();

    let response = match outcome {
        Some(Outcome::Decision(d)) => approval_response(approval_agent, &d, &approval_suggestions),
        Some(Outcome::Question(answers)) => question_request
            .as_ref().map(|r| question_response(r, &answers)).unwrap_or_else(|| "{}".into()),
        None => "{}".to_owned(),
    };
    write_http(&mut stream, "200 OK", &response);
}

fn approval_response(agent: Agent, decision: &Decision, suggestions: &[Suggestion]) -> String {
    let behavior = match decision { Decision::Deny | Decision::Terminal => "deny", _ => "allow" };
    let mut obj = json!({ "behavior": behavior });
    if behavior == "deny" { obj["message"] = json!(crate::t!("appr.denied_in_daozai")); }
    if let (Decision::Always(idx), true) = (decision, agent.suggestions()) {
        if let Some(rule) = suggestions.get(*idx) {
            obj["updatedPermissions"] = json!([rule.rule]);
        }
    }
    json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": obj } }).to_string()
}

fn question_response(request: &QuestionRequest, answers: &[QuestionAnswer]) -> String {
    let mut map = json!({});
    for q in &request.questions {
        let Some(answer) = answers.iter().find(|a| a.id == q.id) else { continue; };
        let mut picked: Vec<String> = answer.keys.iter().filter_map(|k| {
            q.options.iter().find(|o| o.key == *k).map(|o| o.label.clone())
        }).collect();
        if !answer.text.trim().is_empty() { picked.push(answer.text.trim().to_owned()); }
        if !picked.is_empty() { map[q.prompt.clone()] = json!(picked.join(", ")); }
    }
    json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "permissionDecision": "allow", "updatedInput": { "answers": map } } }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_paths() {
        assert_eq!(Agent::ClaudeCode.path(), "/claude/permission-request");
        assert_eq!(Agent::Codex.path(), "/codex/permission-request");
        assert_eq!(Agent::WorkBuddy.path(), "/workbuddy/permission-request");
    }

    #[test]
    fn hook_response_allow_deny_handback() {
        let allow = approval_response(Agent::ClaudeCode, &Decision::Allow, &[]);
        assert!(allow.contains("\"behavior\":\"allow\""));
        let deny = approval_response(Agent::ClaudeCode, &Decision::Deny, &[]);
        assert!(deny.contains("\"behavior\":\"deny\""));
        assert!(deny.contains(&crate::t!("appr.denied_in_daozai")));
        assert!(approval_response(Agent::Codex, &Decision::Terminal, &[]).contains("\"behavior\":\"deny\""));
    }

    #[test]
    fn session_rules_only() {
        let rule = json!({"type":"addRules","rules":[{"ruleContent":"Bash(npm *)"}]});
        let suggestions = vec![Suggestion { label: "总是允许 Bash(npm *)".into(), rule: rule.clone() }];
        let r = approval_response(Agent::ClaudeCode, &Decision::Always(0), &suggestions);
        assert!(r.contains("\"ruleContent\":\"Bash(npm *)\""));
    }

    #[test]
    fn summarize_prefers_command() {
        let s = summarize(&json!({"command":"npm test","file_path":"a.rs"}));
        assert!(s.contains("npm test"));
    }

    #[test]
    fn pending_request_stays_visible_until_decided() {
        let mut queue = Queue::default();
        let id = queue.add_approval(ApprovalRequest {
            id: 0, agent: Agent::Codex, tool_name: "shell".into(), title: "请求运行命令".into(),
            code: "git status".into(), summary: "git status".into(), suggestions: Vec::new(), holds: true,
        });
        assert_eq!(queue.visible_approvals().len(), 1);
        assert!(queue.take_answer(id).is_none());
        assert_eq!(queue.visible_approvals().len(), 1);
        assert!(queue.decide(id, Decision::Allow));
        assert!(queue.visible_approvals().is_empty());
        assert!(matches!(queue.take_answer(id), Some(Outcome::Decision(Decision::Allow))));
    }
}
