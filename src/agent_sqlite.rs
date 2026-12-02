//! Cursor / Hermes / Antigravity 的只读会话状态。
//! 用 rusqlite 只读连接打开它们自己的 SQLite 库，不写、不阻塞对方。
//! 只有状态（running/waiting/completed），没有审批——这些工具没有外部审批接口。

use std::{path::{Path, PathBuf}, time::Duration};
use rusqlite::{Connection, OpenFlags, params};

use crate::agent_readonly::{ReadonlyAgent, ReadonlyStatus};

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
}

/// 只读打开（owner 可能在 WAL 模式下持续写入），200ms busy timeout 拿不到就放弃。
fn open(path: &Path) -> Option<Connection> {
    if !path.is_file() { return None; }
    let db = Connection::open_with_flags(path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
    db.busy_timeout(Duration::from_millis(200)).ok()?;
    Some(db)
}

/// Cursor：composerHeaders 列会话，cursorDiskKV 里 composerData:<id> 的 status 判断生成中。
fn cursor_status() -> ReadonlyStatus {
    let mut result = ReadonlyStatus {
        agent: ReadonlyAgent::Cursor, active: 0, recent: 0, title: String::new(),
    };
    let Some(home) = home_dir() else { return result };
    let candidates = [
        home.join("AppData/Roaming/Cursor/User/globalStorage/state.vscdb"),
        home.join(".cursor/globalStorage/state.vscdb"),
    ];
    let Some(db) = candidates.iter().find(|p| p.is_file()).and_then(|p| open(p)) else { return result };
    let mut stmt = match db.prepare(
        "SELECT composerId, COALESCE(recency, lastUpdatedAt, createdAt) AS changed, value \
         FROM composerHeaders WHERE COALESCE(isArchived,0)=0 AND COALESCE(isSubagent,0)=0 \
         ORDER BY changed DESC LIMIT 64"
    ) { Ok(s) => s, Err(_) => return result };
    let rows = match stmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, Option<String>>(2)?))
    }) { Ok(r) => r, Err(_) => return result };
    for row in rows.flatten() {
        result.recent += 1;
        // value 是 JSON，status 在 composerData 里；这里用 SQL json_extract 更省事。
        let generating: Option<String> = db.query_row(
            "SELECT json_extract(CAST(value AS TEXT), '$.status') FROM cursorDiskKV WHERE key=?1",
            params![format!("composerData:{}", row.0)], |r| r.get(0)).ok();
        if generating.as_deref().is_some_and(|s| s == "generating") { result.active += 1; }
        if result.title.is_empty() {
            result.title = row.2.as_deref()
                .and_then(|v| serde_json::from_str::<serde_json::Value>(v).ok())
                .and_then(|v| v["name"].as_str().map(str::to_owned))
                .unwrap_or_default();
        }
    }
    result
}

/// Hermes：sessions 表 + messages 表。最后一条消息是 user/tool/带工具调用的 assistant 表示还在跑。
fn hermes_status() -> ReadonlyStatus {
    let mut result = ReadonlyStatus {
        agent: ReadonlyAgent::Hermes, active: 0, recent: 0, title: String::new(),
    };
    let Some(home) = home_dir() else { return result };
    let candidates = [
        home.join("AppData/Local/hermes/state.db"),
        home.join(".hermes/state.db"),
    ];
    let Some(db) = candidates.iter().find(|p| p.is_file()).and_then(|p| open(p)) else { return result };
    let mut stmt = match db.prepare(
        "SELECT id, COALESCE(title, display_name) FROM sessions \
         WHERE parent_session_id IS NULL AND COALESCE(archived,0)=0 AND COALESCE(hidden,0)=0 \
         ORDER BY COALESCE(last_activity_at, started_at) DESC LIMIT 64"
    ) { Ok(s) => s, Err(_) => return result };
    let rows = match stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))) {
        Ok(r) => r, Err(_) => return result
    };
    for row in rows.flatten() {
        result.recent += 1;
        if result.title.is_empty() {
            result.title = row.1.clone().unwrap_or_default();
        }
        let newest: Option<(String, bool)> = db.query_row(
            "SELECT role, COALESCE(tool_calls,'') NOT IN ('','[]','null') FROM messages \
             WHERE session_id=?1 ORDER BY id DESC LIMIT 1",
            params![row.0], |r| Ok((r.get(0)?, r.get(1)?))).ok();
        let working = newest.is_some_and(|(role, calls_tool)| match role.as_str() {
            "assistant" => calls_tool, "user" | "tool" => true, _ => false
        });
        if working { result.active += 1; }
    }
    result
}

/// Antigravity：conversation_summaries 表，status 字段含 RUNNING/WAITING 就是活跃。
fn antigravity_status() -> ReadonlyStatus {
    let mut result = ReadonlyStatus {
        agent: ReadonlyAgent::Antigravity, active: 0, recent: 0, title: String::new(),
    };
    let Some(home) = home_dir() else { return result };
    let candidates = [
        home.join(".gemini/antigravity/conversation_summaries.db"),
        home.join(".gemini/antigravity-cli/conversation_summaries.db"),
        home.join(".gemini/antigravity-ide/conversation_summaries.db"),
    ];
    let Some(db) = candidates.iter().find(|p| p.is_file()).and_then(|p| open(p)) else { return result };
    let mut stmt = match db.prepare(
        "SELECT title, status FROM conversation_summaries \
         WHERE COALESCE(nesting_depth,0)<=0 AND COALESCE(parent_conversation_id,'')='' \
         ORDER BY last_modified_time DESC LIMIT 64"
    ) { Ok(s) => s, Err(_) => return result };
    let rows = match stmt.query_map([], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?))) {
        Ok(r) => r, Err(_) => return result
    };
    for row in rows.flatten() {
        result.recent += 1;
        let status = row.1.unwrap_or_default().to_ascii_uppercase();
        if status.contains("WAITING") || status.contains("PERMISSION") || status.contains("USER_INPUT")
            || status.contains("RUNNING") || status.contains("IN_PROGRESS") || status.contains("BUSY") {
            result.active += 1;
        }
        if result.title.is_empty() { result.title = row.0.unwrap_or_default(); }
    }
    result
}

pub(crate) fn statuses() -> Vec<ReadonlyStatus> {
    let mut out = Vec::new();
    for st in [cursor_status(), hermes_status(), antigravity_status()] {
        if st.recent > 0 { out.push(st); }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_missing_returns_none() {
        assert!(open(Path::new("C:/__definitely_missing__/x.db")).is_none());
    }
}
