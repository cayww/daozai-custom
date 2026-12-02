//! Cursor / Hermes / Antigravity 的只读会话状态。
//! 用 Windows 内置的 winsqlite3.dll（项目里 bodian.rs / doubao_login.rs 已在用）只读打开
//! 它们自己的 SQLite 库，不写、不阻塞对方。只有状态，没有审批。

use std::{ffi::CStr, path::{Path, PathBuf}, ptr};
use crate::agent_readonly::{ReadonlyAgent, ReadonlyStatus};

#[link(name = "winsqlite3")]
unsafe extern "system" {
    fn sqlite3_open_v2(name: *const i8, db: *mut *mut Db, flags: i32, vfs: *const i8) -> i32;
    fn sqlite3_close(db: *mut Db) -> i32;
    fn sqlite3_busy_timeout(db: *mut Db, ms: i32) -> i32;
    fn sqlite3_prepare_v2(db: *mut Db, sql: *const i8, len: i32, stmt: *mut *mut Stmt, tail: *mut *const i8) -> i32;
    fn sqlite3_step(stmt: *mut Stmt) -> i32;
    fn sqlite3_column_text(stmt: *mut Stmt, col: i32) -> *const u8;
    fn sqlite3_finalize(stmt: *mut Stmt) -> i32;
}

#[allow(non_camel_case_types)] enum Db {}
#[allow(non_camel_case_types)] enum Stmt {}

struct Database(*mut Db);
impl Drop for Database { fn drop(&mut self) { unsafe { sqlite3_close(self.0); } } }
struct Statement(*mut Stmt);
impl Drop for Statement { fn drop(&mut self) { unsafe { sqlite3_finalize(self.0); } } }

fn open(path: &Path) -> Option<Database> {
    if !path.is_file() { return None; }
    let cpath = std::ffi::CString::new(path.to_string_lossy().as_bytes()).ok()?;
    let mut db = ptr::null_mut();
    let rc = unsafe { sqlite3_open_v2(cpath.as_ptr(), &mut db, 1 /* READONLY */, ptr::null()) };
    if rc != 0 || db.is_null() { return None; }
    unsafe { sqlite3_busy_timeout(db, 200); }
    Some(Database(db))
}

fn query(db: &Database, sql: &str, cols: usize) -> Vec<Vec<String>> {
    let Ok(csql) = std::ffi::CString::new(sql) else { return Vec::new() };
    let mut stmt = ptr::null_mut();
    let rc = unsafe { sqlite3_prepare_v2(db.0, csql.as_ptr(), -1, &mut stmt, ptr::null_mut()) };
    if rc != 0 || stmt.is_null() { return Vec::new(); }
    let statement = Statement(stmt);
    let mut rows = Vec::new();
    loop {
        let step = unsafe { sqlite3_step(statement.0) };
        if step != 100 /* SQLITE_ROW */ { break; }
        let mut row = Vec::with_capacity(cols);
        for col in 0..cols {
            let ptr = unsafe { sqlite3_column_text(statement.0, col as i32) };
            let value = if ptr.is_null() { String::new() }
                else { unsafe { CStr::from_ptr(ptr as *const i8) }.to_string_lossy().into_owned() };
            row.push(value);
        }
        rows.push(row);
    }
    rows
}

fn scalar(db: &Database, sql: &str) -> Option<String> {
    query(db, sql, 1).into_iter().next().and_then(|r| r.into_iter().next()).filter(|s| !s.is_empty())
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
}

fn cursor_status() -> ReadonlyStatus {
    let empty = || ReadonlyStatus { agent: ReadonlyAgent::Cursor, active: 0, recent: 0, title: String::new() };
    let Some(home) = home_dir() else { return empty() };
    let candidates = [
        home.join("AppData/Roaming/Cursor/User/globalStorage/state.vscdb"),
        home.join(".cursor/globalStorage/state.vscdb"),
    ];
    let Some(db) = candidates.iter().find(|p| p.is_file()).and_then(|p| open(p)) else { return empty() };
    let rows = query(&db,
        "SELECT composerId, COALESCE(recency, lastUpdatedAt, createdAt) AS changed, value FROM composerHeaders \
         WHERE COALESCE(isArchived,0)=0 AND COALESCE(isSubagent,0)=0 ORDER BY changed DESC LIMIT 64", 3);
    let mut active = 0;
    let mut title = String::new();
    for row in &rows {
        let id = row[0].replace('\'', "''");
        let status = scalar(&db, &format!(
            "SELECT json_extract(CAST(value AS TEXT),'$.status') FROM cursorDiskKV WHERE key='composerData:{id}'"));
        if status.as_deref() == Some("generating") { active += 1; }
        if title.is_empty() {
            title = serde_json::from_str::<serde_json::Value>(&row[2]).ok()
                .and_then(|v| v["name"].as_str().map(str::to_owned)).unwrap_or_default();
        }
    }
    ReadonlyStatus { agent: ReadonlyAgent::Cursor, active, recent: rows.len(), title }
}

fn hermes_status() -> ReadonlyStatus {
    let empty = || ReadonlyStatus { agent: ReadonlyAgent::Hermes, active: 0, recent: 0, title: String::new() };
    let Some(home) = home_dir() else { return empty() };
    let candidates = [home.join("AppData/Local/hermes/state.db"), home.join(".hermes/state.db")];
    let Some(db) = candidates.iter().find(|p| p.is_file()).and_then(|p| open(p)) else { return empty() };
    let rows = query(&db,
        "SELECT id, COALESCE(title, display_name) FROM sessions \
         WHERE parent_session_id IS NULL AND COALESCE(archived,0)=0 AND COALESCE(hidden,0)=0 \
         ORDER BY COALESCE(last_activity_at, started_at) DESC LIMIT 64", 2);
    let mut active = 0;
    let mut title = String::new();
    for row in &rows {
        let id = row[0].replace('\'', "''");
        let newest = query(&db, &format!(
            "SELECT role, COALESCE(tool_calls,'') NOT IN ('','[]','null') FROM messages \
             WHERE session_id='{id}' ORDER BY id DESC LIMIT 1"), 2);
        let working = newest.first().is_some_and(|m| match m[0].as_str() {
            "assistant" => m[1] == "1", "user" | "tool" => true, _ => false,
        });
        if working { active += 1; }
        if title.is_empty() { title = row.get(1).cloned().unwrap_or_default(); }
    }
    ReadonlyStatus { agent: ReadonlyAgent::Hermes, active, recent: rows.len(), title }
}

fn antigravity_status() -> ReadonlyStatus {
    let empty = || ReadonlyStatus { agent: ReadonlyAgent::Antigravity, active: 0, recent: 0, title: String::new() };
    let Some(home) = home_dir() else { return empty() };
    let candidates = [
        home.join(".gemini/antigravity/conversation_summaries.db"),
        home.join(".gemini/antigravity-cli/conversation_summaries.db"),
        home.join(".gemini/antigravity-ide/conversation_summaries.db"),
    ];
    let Some(db) = candidates.iter().find(|p| p.is_file()).and_then(|p| open(p)) else { return empty() };
    let rows = query(&db,
        "SELECT title, status FROM conversation_summaries \
         WHERE COALESCE(nesting_depth,0)<=0 AND COALESCE(parent_conversation_id,'')='' \
         ORDER BY last_modified_time DESC LIMIT 64", 2);
    let mut active = 0;
    let mut title = String::new();
    for row in &rows {
        let status = row.get(1).map(|s| s.to_ascii_uppercase()).unwrap_or_default();
        if status.contains("WAITING") || status.contains("PERMISSION") || status.contains("USER_INPUT")
            || status.contains("RUNNING") || status.contains("IN_PROGRESS") || status.contains("BUSY") {
            active += 1;
        }
        if title.is_empty() { title = row.first().cloned().unwrap_or_default(); }
    }
    ReadonlyStatus { agent: ReadonlyAgent::Antigravity, active, recent: rows.len(), title }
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
    #[test]
    fn open_missing_returns_none() {
        assert!(super::open(std::path::Path::new("C:/__missing__/x.db")).is_none());
    }
}
