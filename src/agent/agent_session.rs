//! AI Agent（Claude Code / Codex）会话状态：通过往各自的配置文件安装 hook 实现。
//!
//! 机制（借鉴 fly-island，自己实现）：
//! - Claude Code：`~/.claude/settings.json` 的 hooks 里注册事件，触发时执行我们的脚本；
//! - Codex：`~/.codex/config.toml` 的 notify 里注册命令；
//! - 脚本把状态写成文件（`agent-status.json` + `*.flag`），岛仔轮询文件即可，
//!   不需要常驻 HTTP 服务（只有审批才需要，见 `agent_approval.rs`）。
//!
//! 本模块只负责「装 hook / 读状态 / 卸 hook」，不弹 UI。

use std::{fs, path::{Path, PathBuf}};
use serde::{Deserialize, Serialize};
use serde_json::json;


pub(crate) const PROVIDERS: [&str; 2] = ["claudeCode", "codex"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Phase { Idle, Running, Completed, Failed }

impl Phase {
    pub(crate) fn label(self) -> &'static str {
        match self { Self::Idle => "空闲", Self::Running => "正在运行", Self::Completed => "刚完成", Self::Failed => "失败" }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AgentStatus {
    pub(crate) provider: &'static str,
    pub(crate) phase: Phase,
    pub(crate) updated_at: i64,
    pub(crate) task_id: String,
    pub(crate) waiting: bool,
}

impl Default for AgentStatus {
    fn default() -> Self {
        Self { provider: "claudeCode", phase: Phase::Idle, updated_at: 0, task_id: String::new(), waiting: false }
    }
}

/// 岛仔存 agent 状态的目录（与审批配置同目录，便于管理）。
pub(crate) fn status_dir() -> PathBuf {
    crate::model::config_dir().join("agent")
}

fn status_file() -> PathBuf { status_dir().join("agent-status.json") }
fn hook_script() -> PathBuf { status_dir().join("daozai-agent-status.ps1") }
fn running_cmd() -> PathBuf { status_dir().join("daozai-agent-notify.cmd") }

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
}

fn claude_settings_path() -> Option<PathBuf> {
    // 支持 Claude Code 的 CLAUDE_CONFIG_DIR 覆盖。
    if let Ok(dir) = std::env::var("CLAUDE_CONFIG_DIR") {
        let dir = PathBuf::from(dir);
        if !dir.as_os_str().is_empty() { return Some(dir.join("settings.json")); }
    }
    home_dir().map(|h| h.join(".claude").join("settings.json"))
}

fn codex_config_path() -> Option<PathBuf> {
    home_dir().map(|h| h.join(".codex").join("config.toml"))
}

fn workbuddy_settings_path() -> Option<PathBuf> {
    home_dir().map(|h| h.join(".workbuddy").join("settings.json"))
}

/// 写文件（UTF-8 无 BOM，原子替换）。
fn write_text(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// 装 hook 时写到状态目录的 PowerShell 脚本：由 AI 工具的 hook 触发，
/// 把 phase / taskId / 等待标记写进 agent-status.json，岛仔轮询它。
fn status_script_body() -> String {
    r#"param(
  [Parameter(Mandatory=$true,Position=0)][ValidateSet("claudeCode","codex")][string]$Provider,
  [Parameter(Mandatory=$true,Position=1)][ValidateSet("idle","running","completed","failed")][string]$Phase,
  [Parameter(Position=2)][string]$TaskId = "",
  [Parameter(Position=3)][string]$StatusPath = ""
)
$ErrorActionPreference = "Stop"
if (-not $StatusPath) { $StatusPath = Join-Path $env:APPDATA "DaozaiCustom\agent\agent-status.json" }
$mutex = New-Object System.Threading.Mutex($false, "Daozai.AgentStatus")
$hasLock = $false
try {
  $hasLock = $mutex.WaitOne([TimeSpan]::FromSeconds(5))
  if (-not $hasLock) { throw "status file lock timeout" }
  $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
  $state = [ordered]@{ codex = [ordered]@{phase="idle";updatedAt=0}; claudeCode = [ordered]@{phase="idle";updatedAt=0}; updatedAt = $now; waiting = @() }
  if (Test-Path -LiteralPath $StatusPath) {
    try {
      $old = Get-Content -LiteralPath $StatusPath -Raw -Encoding UTF8 | ConvertFrom-Json
      if ($old.PSObject.Properties.Name -contains "codex") { $state.codex = $old.codex }
      if ($old.PSObject.Properties.Name -contains "claudeCode") { $state.claudeCode = $old.claudeCode }
      if ($old.PSObject.Properties.Name -contains "waiting") { $state.waiting = @($old.waiting) }
    } catch {}
  }
  $next = [ordered]@{ phase = $Phase; updatedAt = $now }
  if ($TaskId) { $next.taskId = $TaskId }
  $state.$Provider = $next
  $state.updatedAt = $now
  $dir = Split-Path -Parent $StatusPath
  New-Item -ItemType Directory -Force -Path $dir | Out-Null
  $tmp = "$StatusPath.tmp"
  [System.IO.File]::WriteAllText($tmp, ($state | ConvertTo-Json -Depth 6 -Compress), (New-Object System.Text.UTF8Encoding $false))
  Move-Item -LiteralPath $tmp -Destination $StatusPath -Force
} finally {
  if ($hasLock) { $mutex.ReleaseMutex() | Out-Null }
  $mutex.Dispose()
}
# Hook stdout is added to the conversation: print nothing.
exit 0
"#.to_owned()
}

/// 通知型 hook（waiting / PermissionRequest）：只记一条等待标记，不改 phase。
fn notify_script_body() -> String {
    r#"param([Parameter(Mandatory=$true,Position=0)][ValidateSet("claudeCode","codex")][string]$Provider)
$ErrorActionPreference = "SilentlyContinue"
$dir = Join-Path $env:APPDATA "DaozaiCustom\agent"
if ($env:DAOZAI_AGENT_STATUS_DIR) { $dir = $env:DAOZAI_AGENT_STATUS_DIR }
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$body = [Console]::In.ReadToEnd()
$json = $body | ConvertFrom-Json
$session = if ($json.session_id) { [string]$json.session_id } else { "unknown" }
if ($session -notmatch '^[A-Za-z0-9_-]{1,128}$') { exit 0 }
$waitDir = Join-Path $dir "waiting"
New-Item -ItemType Directory -Force -Path $waitDir | Out-Null
$stamp = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
$tmp = Join-Path $waitDir "$Provider-$stamp-$PID.tmp"
[System.IO.File]::WriteAllText($tmp, $body, (New-Object System.Text.UTF8Encoding $false))
Move-Item -LiteralPath $tmp -Destination ($tmp -replace '\.tmp$','.json') -Force
exit 0
"#.to_owned()
}

/// 安装 hook 使用的脚本文件。审批服务的地址/token 写在同目录 agent-approval.json。
pub(crate) fn ensure_scripts() -> Result<(), String> {
    let dir = status_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    write_text(&hook_script(), &status_script_body())?;
    write_text(&running_cmd(), &notify_script_body())?;
    write_text(&approval_script(), &approval_script_body())?;
    Ok(())
}

/// exec-form hook：command 与 args 分开，避免整行塞进 command 后 Claude 解析不到。
fn ps_exec(script: &Path, args: &[&str]) -> (String, Vec<String>) {
    let mut argv = vec!["-NoProfile".to_owned(), "-ExecutionPolicy".to_owned(),
        "Bypass".to_owned(), "-File".to_owned(), script.display().to_string()];
    argv.extend(args.iter().map(|s| (*s).to_owned()));
    ("powershell.exe".to_owned(), argv)
}

fn cmd_exec(script: &Path, args: &[&str]) -> (String, Vec<String>) {
    let mut argv = vec!["/d".to_owned(), "/c".to_owned(), script.display().to_string()];
    argv.extend(args.iter().map(|s| (*s).to_owned()));
    ("cmd.exe".to_owned(), argv)
}

fn command_hook(script: &Path, args: &[&str], timeout: u64) -> serde_json::Value {
    let (command, argv) = if script.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd")) {
        cmd_exec(script, args)
    } else {
        ps_exec(script, args)
    };
    json!({ "hooks": [{ "type": "command", "command": command, "args": argv, "timeout": timeout }], "daoZaiManaged": true })
}

/// Claude Code 的全部 hook 条目（状态 + 审批）。
/// 审批用 type:"http" 直接 POST 到我们的服务，不等脚本。
pub(crate) fn claude_hook_entries(port: u16, token: &str) -> Vec<(&'static str, serde_json::Value)> {
    let status = || command_hook(&hook_script(), &["claudeCode", "running"], 2);
    vec![
        ("SessionStart", command_hook(&hook_script(), &["claudeCode", "running"], 10)),
        ("SessionEnd", command_hook(&hook_script(), &["claudeCode", "idle"], 2)),
        ("UserPromptSubmit", status()),
        ("PostToolUse", status()),
        ("Stop", command_hook(&hook_script(), &["claudeCode", "completed"], 2)),
        ("Notification", command_hook(&running_cmd(), &["claudeCode", "notification"], 2)),
        // PreToolUse only waits when the tool is AskUserQuestion; other tools get {} immediately.
        ("PreToolUse", json!({
            "hooks": [{
                "type": "http",
                "url": format!("http://127.0.0.1:{port}/claude/question-request"),
                "headers": {
                    "Authorization": format!("Bearer {token}"),
                    "X-Daozai-Hook": "daozai-agent-question"
                },
                "timeout": 150
            }],
            "daoZaiManaged": true
        })),
        ("PermissionRequest", json!({
            "hooks": [{
                "type": "http",
                "url": format!("http://127.0.0.1:{port}/claude/permission-request"),
                "headers": {
                    "Authorization": format!("Bearer {token}"),
                    "X-Daozai-Hook": "daozai-agent-approval"
                },
                "timeout": 150
            }],
            "daoZaiManaged": true
        })),
    ]
}

/// 往 Claude Code settings.json 写 hooks（只写我们自己的，保留用户原有）。
pub(crate) fn install_claude_hooks(port: u16, token: &str) -> Result<(), String> {
    ensure_scripts()?;
    let path = claude_settings_path().ok_or_else(|| "找不到用户目录".to_owned())?;
    let mut root: serde_json::Value = match fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => serde_json::from_str(&text).map_err(|e| format!("Claude 配置解析失败：{e}"))?,
        _ => serde_json::json!({}),
    };
    let Some(obj) = root.as_object_mut() else { return Err("Claude 配置格式异常".to_owned()); };
    let hooks = obj.entry("hooks").or_insert_with(|| serde_json::json!({}));
    let Some(hooks) = hooks.as_object_mut() else { return Err("Claude hooks 格式异常".to_owned()); };
    for (event, new_entry) in claude_hook_entries(port, token) {
        let entry = hooks.entry(event).or_insert_with(|| serde_json::json!([]));
        let arr = match entry {
            serde_json::Value::Array(a) => a,
            _ => { *entry = serde_json::json!([]); entry.as_array_mut().unwrap() }
        };
        // 幂等：先删我们旧的同一事件条目，再写新的（端口/token 变了也能更新）。
        arr.retain(|e| e["daoZaiManaged"].as_bool() != Some(true));
        arr.push(new_entry);
    }
    write_text(&path, &serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?)
}

/// WorkBuddy / CodeBuddy：Claude Code 风格的 PermissionRequest，但只支持允许/拒绝。
pub(crate) fn install_workbuddy_hooks(port: u16, token: &str) -> Result<(), String> {
    let path = workbuddy_settings_path().ok_or_else(|| "找不到 WorkBuddy 配置目录".to_owned())?;
    let mut root: serde_json::Value = match fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => serde_json::from_str(&text).map_err(|e| format!("WorkBuddy 配置解析失败：{e}"))?,
        _ => serde_json::json!({}),
    };
    let Some(obj) = root.as_object_mut() else { return Err("WorkBuddy 配置格式异常".to_owned()); };
    let hooks = obj.entry("hooks").or_insert_with(|| serde_json::json!({}));
    let Some(hooks) = hooks.as_object_mut() else { return Err("WorkBuddy hooks 格式异常".to_owned()); };
    let entry = hooks.entry("PermissionRequest").or_insert_with(|| serde_json::json!([]));
    let arr = match entry {
        serde_json::Value::Array(a) => a,
        _ => { *entry = serde_json::json!([]); entry.as_array_mut().unwrap() }
    };
    arr.retain(|e| e["daoZaiManaged"].as_bool() != Some(true));
    arr.push(json!({
        "hooks": [{
            "type": "http",
            "url": format!("http://127.0.0.1:{port}/workbuddy/permission-request"),
            "headers": {
                "Authorization": format!("Bearer {token}"),
                "X-Daozai-Hook": "daozai-workbuddy-approval"
            },
            "timeout": 150
        }],
        "daoZaiManaged": true
    }));
    write_text(&path, &serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?)
}

pub(crate) fn uninstall_workbuddy_hooks() -> Result<usize, String> {
    let path = workbuddy_settings_path().ok_or_else(|| "找不到 WorkBuddy 配置目录".to_owned())?;
    let text = match fs::read_to_string(&path) { Ok(t) => t, Err(_) => return Ok(0) };
    let mut root: serde_json::Value = match serde_json::from_str(&text) { Ok(v) => v, Err(_) => return Ok(0) };
    let mut removed = 0;
    if let Some(hooks) = root.get_mut("hooks").and_then(|h| h.as_object_mut()) {
        for value in hooks.values_mut() {
            if let Some(arr) = value.as_array_mut() {
                let before = arr.len();
                arr.retain(|e| e["daoZaiManaged"].as_bool() != Some(true));
                removed += before - arr.len();
            }
        }
    }
    if removed > 0 { write_text(&path, &serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?)?; }
    Ok(removed)
}

/// 卸载：只删带 daoZaiManaged 标记的条目，保留用户自己的 hook。
pub(crate) fn uninstall_claude_hooks() -> Result<usize, String> {
    let path = claude_settings_path().ok_or_else(|| "找不到用户目录".to_owned())?;
    let text = match fs::read_to_string(&path) { Ok(t) => t, Err(_) => return Ok(0) };
    let mut root: serde_json::Value = match serde_json::from_str(&text) { Ok(v) => v, Err(_) => return Ok(0) };
    let mut removed = 0;
    if let Some(hooks) = root.get_mut("hooks").and_then(|h| h.as_object_mut()) {
        for (_event, value) in hooks.iter_mut() {
            if let Some(arr) = value.as_array_mut() {
                let before = arr.len();
                arr.retain(|e| e["daoZaiManaged"].as_bool() != Some(true));
                removed += before - arr.len();
            }
        }
    }
    if removed > 0 { write_text(&path, &serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?)?; }
    Ok(removed)
}

const CODEX_BLOCK_BEGIN: &str = "# BEGIN Daozai Agent Hooks";
const CODEX_BLOCK_END: &str = "# END Daozai Agent Hooks";

fn approval_script() -> PathBuf { status_dir().join("daozai-agent-approval.ps1") }

/// Codex 没有 HTTP hook：这个脚本读 hook 的 stdin JSON，POST 到岛仔审批服务，
/// 把服务返回的决定原样输出给 Codex。岛仔没开/没运行时什么都不输出，Codex 照常自己问。
fn approval_script_body() -> String {
    r#"param([string]$Mode = "permission")
$ErrorActionPreference = "SilentlyContinue"
try {
  $utf8 = New-Object System.Text.UTF8Encoding($false)
  $body = (New-Object System.IO.StreamReader([Console]::OpenStandardInput(), $utf8)).ReadToEnd()
  $config = Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path $PSScriptRoot 'agent-approval.json') | ConvertFrom-Json
  $port = [int]$config.port
  $probe = New-Object System.Net.Sockets.TcpClient
  $connected = $probe.ConnectAsync('127.0.0.1', $port).Wait(300)
  $probe.Close()
  if (-not $connected) { exit 0 }
  [System.Net.ServicePointManager]::Expect100Continue = $false
  $request = [System.Net.HttpWebRequest]::Create("http://127.0.0.1:$port/codex/permission-request")
  $request.Method = 'POST'; $request.Proxy = $null; $request.ContentType = 'application/json'
  $request.Headers.Add('Authorization', "Bearer $($config.token)")
  $request.Timeout = 140000; $request.ReadWriteTimeout = 140000
  $bytes = $utf8.GetBytes($body); $request.ContentLength = $bytes.Length
  $stream = $request.GetRequestStream(); $stream.Write($bytes, 0, $bytes.Length); $stream.Close()
  $response = $request.GetResponse()
  $answer = (New-Object System.IO.StreamReader($response.GetResponseStream(), $utf8)).ReadToEnd().Trim()
  $response.Close()
  if ($answer -and $answer -ne '{}') {
    $out = [Console]::OpenStandardOutput(); $data = $utf8.GetBytes($answer)
    $out.Write($data, 0, $data.Length); $out.Flush()
  }
} catch {}
exit 0
"#.to_owned()
}

fn toml_string(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Codex 的 config.toml：用 BEGIN/END 块管理我们的 hooks，卸载精确删块。
pub(crate) fn install_codex_hooks() -> Result<(), String> {
    ensure_scripts()?;
    write_text(&approval_script(), &approval_script_body())?;
    let path = codex_config_path().ok_or_else(|| "找不到用户目录".to_owned())?;
    let existing = fs::read_to_string(&path).unwrap_or_default();
    let cleaned = remove_codex_block(&existing);
    let submit = ps_exec(&hook_script(), &["codex", "running"]);
    let stop = ps_exec(&hook_script(), &["codex", "completed"]);
    let notify = cmd_exec(&running_cmd(), &["codex", "notification"]);
    let approve = ps_exec(&approval_script(), &[]);
    let cmd = |c: &(String, Vec<String>)| -> String {
        let mut s = c.0.clone();
        for a in &c.1 { s.push(' '); s.push_str(a); }
        toml_string(&s)
    };
    let block = format!(
        r#"{begin}

[[hooks.UserPromptSubmit]]
[[hooks.UserPromptSubmit.hooks]]
type = "command"
command = {submit}
command_windows = {submit}
timeout = 2

[[hooks.Stop]]
[[hooks.Stop.hooks]]
type = "command"
command = {stop}
command_windows = {stop}
timeout = 5

[[hooks.Notification]]
[[hooks.Notification.hooks]]
type = "command"
command = {notify}
command_windows = {notify}
timeout = 2

[[hooks.PermissionRequest]]
[[hooks.PermissionRequest.hooks]]
type = "command"
command = {notify}
command_windows = {notify}
timeout = 2
[[hooks.PermissionRequest.hooks]]
type = "command"
command = {approve}
command_windows = {approve}
timeout = 150

{end}"#,
        begin = CODEX_BLOCK_BEGIN, end = CODEX_BLOCK_END,
        submit = cmd(&submit), stop = cmd(&stop), notify = cmd(&notify), approve = cmd(&approve),
    );
    let mut next = cleaned.trim_end().to_owned();
    if !next.is_empty() { next.push_str("\n\n"); }
    next.push_str(&block);
    next.push('\n');
    write_text(&path, &next)
}

fn remove_codex_block(text: &str) -> String {
    let mut remaining = text;
    let mut out = String::new();
    while let Some(start) = remaining.find(CODEX_BLOCK_BEGIN) {
        out.push_str(&remaining[..start]);
        let after = &remaining[start..];
        let Some(end) = after.find(CODEX_BLOCK_END) else { break; };
        remaining = &after[end + CODEX_BLOCK_END.len()..];
        while remaining.starts_with("\r\n") || remaining.starts_with('\n') {
            remaining = remaining.trim_start_matches("\r\n").trim_start_matches('\n');
        }
    }
    out.push_str(remaining);
    out
}

pub(crate) fn uninstall_codex_hooks() -> Result<usize, String> {
    let path = codex_config_path().ok_or_else(|| "找不到用户目录".to_owned())?;
    let text = match fs::read_to_string(&path) { Ok(t) => t, Err(_) => return Ok(0) };
    let cleaned = remove_codex_block(&text);
    if cleaned == text { return Ok(0); }
    write_text(&path, &cleaned)?;
    Ok(1)
}

/// 读当前状态：agent-status.json 里两个 provider 的 phase，加 waiting 目录判断。
pub(crate) fn read_statuses() -> Vec<AgentStatus> {
    let mut out = Vec::new();
    let Ok(text) = fs::read_to_string(status_file()) else {
        return PROVIDERS.iter().map(|p| AgentStatus { provider: p, ..Default::default() }).collect();
    };
    let value: serde_json::Value = match serde_json::from_str(&text) { Ok(v) => v, Err(_) => return out };
    for provider in PROVIDERS {
        let Some(entry) = value.get(provider) else { continue; };
        let phase = match entry["phase"].as_str().unwrap_or("") {
            "running" => Phase::Running,
            "completed" => Phase::Completed,
            "failed" => Phase::Failed,
            _ => Phase::Idle,
        };
        let waiting = fs::read_dir(status_dir().join("waiting")).ok()
            .map(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().starts_with(provider)))
            .unwrap_or(false);
        out.push(AgentStatus {
            provider,
            phase,
            updated_at: entry["updatedAt"].as_i64().unwrap_or(0),
            task_id: entry["taskId"].as_str().unwrap_or("").to_owned(),
            waiting,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_labels() {
        assert_eq!(Phase::Running.label(), "正在运行");
        assert_eq!(Phase::Idle.label(), "空闲");
    }

    #[test]
    fn script_contains_required_parts() {
        let s = status_script_body();
        assert!(s.contains("claudeCode"));
        assert!(s.contains("agent-status.json"));
        assert!(s.contains("exit 0"));
    }

    #[test]
    fn hook_entries_cover_key_events() {
        let entries = claude_hook_entries(47830, "test-token");
        let names: Vec<_> = entries.iter().map(|(n, _)| *n).collect();
        assert!(names.contains(&"PermissionRequest"));
        assert!(names.contains(&"SessionStart"));
        assert!(names.contains(&"Stop"));
        let approval = entries.iter().find(|(n, _)| *n == "PermissionRequest").unwrap().1.clone();
        assert_eq!(approval["hooks"][0]["type"], "http");
        assert!(approval["hooks"][0]["url"].as_str().unwrap().contains("47830"));
    }

    #[test]
    fn codex_block_roundtrip() {
        let text = "model = \"x\"\n\n# BEGIN Daozai Agent Hooks\n[[hooks.Stop]]\nx=1\n# END Daozai Agent Hooks\n\ntail = 1\n";
        let cleaned = remove_codex_block(text);
        assert!(cleaned.contains("model = \"x\""));
        assert!(cleaned.contains("tail = 1"));
        assert!(!cleaned.contains("Daozai Agent Hooks"));
    }
}
