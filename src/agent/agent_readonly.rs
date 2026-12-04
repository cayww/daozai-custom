//! 其它 AI Agent 的只读会话状态：不写任何文件、不装 hook、不提供审批。
//! 只读各自的会话日志，判断是否有正在进行的回合，显示在设置页。
//!
//! - WorkBuddy：`~/.workbuddy/projects/<folder>/<session>.jsonl`（Responses 风格）
//! - CodeBuddy：`~/.codebuddy/projects/<folder>/<session>.jsonl`（同格式）
//! - Kimi Code：`~/.kimi/sessions/<hash>/<id>/wire.jsonl`（TurnBegin/TurnEnd）
//! - DSH：`~/.dsh` / `~/.dsh-beta` 下 `storages/session_projcache/sessions/*.json`（checkpoint）
//! - Cursor / Hermes / Antigravity：SQLite 只读（见 agent_sqlite.rs）

use std::{fs, io::{Read, Seek, SeekFrom}, path::{Path, PathBuf}};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadonlyAgent { WorkBuddy, CodeBuddy, KimiCode, Dsh, Cursor, Hermes, Antigravity }

impl ReadonlyAgent {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::WorkBuddy => "WorkBuddy", Self::CodeBuddy => "CodeBuddy",
            Self::KimiCode => "Kimi Code", Self::Dsh => "DeepSeek",
            Self::Cursor => "Cursor", Self::Hermes => "Hermes", Self::Antigravity => "Antigravity",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ReadonlyStatus {
    pub(crate) agent: ReadonlyAgent,
    pub(crate) active: usize,
    pub(crate) recent: usize,
    pub(crate) title: String,
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
}

/// 读文件尾部 256KB（避免大文件全读），按完整行解析。
fn tail_lines(path: &Path, bytes: u64) -> Vec<String> {
    let Ok(mut file) = fs::File::open(path) else { return Vec::new() };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(bytes);
    if file.seek(SeekFrom::Start(start)).is_err() { return Vec::new(); }
    let mut buf = Vec::new();
    if file.read_to_end(&mut buf).is_err() { return Vec::new(); }
    let text = String::from_utf8_lossy(&buf);
    // 丢掉第一行（可能是不完整的半行）。
    text.lines().skip(if start > 0 { 1 } else { 0 }).map(str::to_owned).collect()
}

/// Responses 风格会话（WorkBuddy / CodeBuddy）：最后一条是否仍在回合中。
/// 规则与 fly-island 一致：user 消息/工具调用/reasoning 表示还在跑；
/// assistant 消息且 status=completed 且没有待回执的工具调用表示回合结束。
fn responses_working(lines: &[String]) -> (bool, String) {
    let mut pending: Vec<String> = Vec::new();
    let mut working = false;
    let mut title = String::new();
    for line in lines {
        let Ok(record) = serde_json::from_str::<Value>(line) else { continue };
        if title.is_empty() {
            title = record["aiTitle"].as_str().filter(|s| !s.is_empty())
                .map(|s| s.chars().take(60).collect()).unwrap_or_default();
        }
        let ty = record["type"].as_str().unwrap_or("");
        let role = record["role"].as_str().unwrap_or("");
        match (ty, role) {
            ("message", "user") => { pending.clear(); working = true; }
            ("message", "assistant") => {
                let complete = record["status"].as_str() == Some("completed");
                working = !complete || !pending.is_empty();
            }
            ("function_call", _) => {
                if let Some(id) = record["callId"].as_str() { pending.push(id.to_owned()); }
                working = true;
            }
            ("function_call_result", _) => {
                let id = record["callId"].as_str();
                pending.retain(|c| Some(c.as_str()) != id);
                working = true;
            }
            ("reasoning", _) => working = true,
            _ => {}
        }
    }
    (working, title)
}

/// Kimi wire.jsonl：TurnBegin 开始、TurnEnd/StepInterrupted 结束；未回执的 Approval 也算在等。
fn kimi_working(lines: &[String]) -> bool {
    let mut in_turn = false;
    for line in lines {
        let Ok(record) = serde_json::from_str::<Value>(line) else { continue };
        match record["message"]["type"].as_str().unwrap_or("") {
            "TurnBegin" => in_turn = true,
            "TurnEnd" | "StepInterrupted" => in_turn = false,
            _ => {}
        }
    }
    in_turn
}

fn collect_jsonl(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() { collect_jsonl(&path, out); }
        else if path.extension().is_some_and(|e| e == "jsonl") { out.push(path); }
    }
}

/// 会话标题在 jsonl 头部（aiTitle），尾部 256KB 常常读不到。
fn head_title(path: &Path) -> String {
    let Ok(mut file) = fs::File::open(path) else { return String::new() };
    let mut buf = vec![0u8; 32 * 1024];
    let n = file.read(&mut buf).unwrap_or(0);
    for line in String::from_utf8_lossy(&buf[..n]).lines() {
        if let Ok(value) = serde_json::from_str::<Value>(line) {
            if let Some(title) = value["aiTitle"].as_str().filter(|s| !s.is_empty()) {
                return title.chars().take(40).collect();
            }
        }
    }
    String::new()
}

fn scan_responses(agent: ReadonlyAgent, root: PathBuf) -> ReadonlyStatus {
    let mut files = Vec::new();
    collect_jsonl(&root, &mut files);
    // 只取最近修改的 64 个，避免扫描耗时。
    files.sort_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
    files.reverse();
    files.truncate(64);
    let now = std::time::SystemTime::now();
    let stale = std::time::Duration::from_secs(10 * 60); // 10 分钟没动就不算活跃
    let mut active = 0;
    let mut title = String::new();
    for path in &files {
        let fresh = fs::metadata(path).and_then(|m| m.modified()).ok()
            .is_some_and(|at| now.duration_since(at).unwrap_or(stale) < stale);
        let (working, t) = responses_working(&tail_lines(path, 256 * 1024));
        if working && fresh {
            active += 1;
            if title.is_empty() { title = head_title(path); }
            if title.is_empty() { title = t; }
        }
    }
    ReadonlyStatus { agent, active, recent: files.len(), title }
}

fn scan_kimi(root: PathBuf) -> ReadonlyStatus {
    let mut files = Vec::new();
    collect_jsonl(&root, &mut files);
    let now = std::time::SystemTime::now();
    let stale = std::time::Duration::from_secs(10 * 60);
    let active = files.iter().filter(|p| {
        let fresh = fs::metadata(p).and_then(|m| m.modified()).ok()
            .is_some_and(|at| now.duration_since(at).unwrap_or(stale) < stale);
        fresh && kimi_working(&tail_lines(p, 256 * 1024))
    }).count();
    ReadonlyStatus { agent: ReadonlyAgent::KimiCode, active, recent: files.len(), title: String::new() }
}

/// DSH checkpoint：`{version, record:{identity, rows}}`，rows 里 turnBoundary.openTurnStartSeq
/// 存在表示回合还在跑。只读，不打开压缩日志、不激活会话。
fn dsh_working(value: &Value) -> bool {
    if !value["version"].as_u64().is_some_and(|v| v >= 3)
        || !value["record"]["rows"].is_object() { return false; }
    let Some(boundary) = value["record"]["rows"]["turnBoundary"].get("val") else { return false };
    boundary["openTurnStartSeq"].as_u64().is_some()
}

fn dsh_roots(home: &Path) -> Vec<PathBuf> {
    vec![home.join(".dsh"), home.join(".dsh-beta")]
}

fn scan_dsh(home: &Path) -> ReadonlyStatus {
    let mut active = 0;
    let mut recent = 0;
    for root in dsh_roots(home) {
        let dir = root.join("storages/session_projcache/sessions");
        let Ok(entries) = fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.extension().is_some_and(|e| e == "json") { continue; }
            let Ok(text) = fs::read_to_string(&path) else { continue };
            let Ok(value) = serde_json::from_str::<Value>(&text) else { continue };
            recent += 1;
            let fresh = fs::metadata(&path).and_then(|m| m.modified()).ok()
                .is_some_and(|at| std::time::SystemTime::now().duration_since(at).unwrap_or_default() < std::time::Duration::from_secs(10 * 60));
            if dsh_working(&value) && fresh { active += 1; }
        }
    }
    ReadonlyStatus { agent: ReadonlyAgent::Dsh, active, recent, title: String::new() }
}

/// 扫描结果缓存 30 秒：设置页每帧都会问，但读磁盘不能每帧做。
static CACHE: std::sync::Mutex<Option<(std::time::Instant, Vec<ReadonlyStatus>)>> = std::sync::Mutex::new(None);

pub(crate) fn statuses() -> Vec<ReadonlyStatus> {
    if let Ok(guard) = CACHE.lock() {
        if let Some((at, value)) = guard.as_ref() {
            if at.elapsed() < std::time::Duration::from_secs(30) { return value.clone(); }
        }
    }
    let Some(home) = home_dir() else { return Vec::new() };
    let mut out = Vec::new();
    let wb = scan_responses(ReadonlyAgent::WorkBuddy, home.join(".workbuddy/projects"));
    if wb.recent > 0 { out.push(wb); }
    let cb = scan_responses(ReadonlyAgent::CodeBuddy, home.join(".codebuddy/projects"));
    if cb.recent > 0 { out.push(cb); }
    let kimi = scan_kimi(home.join(".kimi/sessions"));
    if kimi.recent > 0 { out.push(kimi); }
    let dsh = scan_dsh(&home);
    if dsh.recent > 0 { out.push(dsh); }
    out.extend(crate::agent_sqlite::statuses());
    if let Ok(mut guard) = CACHE.lock() { *guard = Some((std::time::Instant::now(), out.clone())); }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn responses_turn_states() {
        let working = vec![
            r#"{"type":"message","role":"user","content":[]}"#.to_owned(),
            r#"{"type":"function_call","callId":"c1"}"#.to_owned(),
        ];
        assert!(responses_working(&working).0);
        let done = vec![
            r#"{"type":"message","role":"user","content":[]}"#.to_owned(),
            r#"{"type":"message","role":"assistant","status":"completed","content":[]}"#.to_owned(),
        ];
        assert!(!responses_working(&done).0);
    }

    #[test]
    fn kimi_turn_states() {
        assert!(kimi_working(&[
            r#"{"message":{"type":"TurnBegin"}}"#.to_owned(),
            r#"{"message":{"type":"ApprovalRequest"}}"#.to_owned(),
        ]));
        assert!(!kimi_working(&[
            r#"{"message":{"type":"TurnBegin"}}"#.to_owned(),
            r#"{"message":{"type":"TurnEnd"}}"#.to_owned(),
        ]));
    }

    #[test]
    fn labels() {
        assert_eq!(ReadonlyAgent::WorkBuddy.label(), "WorkBuddy");
        assert_eq!(ReadonlyAgent::KimiCode.label(), "Kimi Code");
        assert_eq!(ReadonlyAgent::Dsh.label(), "DeepSeek");
    }

    #[test]
    fn dsh_checkpoint_states() {
        let running = serde_json::json!({
            "version": 3,
            "record": { "rows": { "turnBoundary": { "ver": 2, "val": { "lastTurn": 1, "openTurnStartSeq": 2 } } } }
        });
        assert!(dsh_working(&running));
        let done = serde_json::json!({
            "version": 3,
            "record": { "rows": { "turnBoundary": { "ver": 2, "val": { "lastTurn": 1 } } } }
        });
        assert!(!dsh_working(&done));
    }

    /// 实机诊断：cargo test -- --ignored --nocapture agent_readonly::tests::diagnose_local
    #[test]
    #[ignore = "实机诊断：打印本机只读 agent 扫描结果"]
    fn diagnose_local() {
        for st in statuses() {
            println!("{}: active={} recent={} title={}", st.agent.label(), st.active, st.recent, st.title);
        }
    }
}
