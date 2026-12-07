//! 状态总线用的应用图标解析。
//!
//! 优先用内置品牌图标（Claude / Codex / 浏览器 / MAA）；没有内置图标时，
//! 从本机正在运行的进程或常见安装目录找 exe，并把系统图标缓存成 PNG。
//! 这些 PNG 只落在用户数据目录，不随发行包分发。

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// 返回可直接交给图标缓存的 PNG 路径。
pub(crate) fn resolve(app: &str) -> Option<PathBuf> {
    let app = app.trim();
    if app.is_empty() { return None; }
    let exe = find_exe(app)?;
    let mut out = crate::model::config_dir().join("icons");
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    exe.to_ascii_lowercase().hash(&mut hasher);
    out.push(format!("app-{:016x}.png", hasher.finish()));
    crate::render::icons::ensure_exe_icon_png(Path::new(&exe), &out)?;
    Some(out)
}

fn exe_names(app: &str) -> Vec<String> {
    let lower = app.to_ascii_lowercase();
    let mut names: Vec<String> = Vec::new();
    let push = |names: &mut Vec<String>, name: &str| {
        let name = name.to_ascii_lowercase();
        if !names.contains(&name) { names.push(name); }
    };
    if lower.ends_with(".exe") { push(&mut names, &lower); }
    if lower.contains("claude") { push(&mut names, "claude.exe"); push(&mut names, "claude code.exe"); }
    if lower.contains("codex") { push(&mut names, "codex.exe"); }
    if lower.contains("chrome") { push(&mut names, "chrome.exe"); }
    if lower.contains("edge") { push(&mut names, "msedge.exe"); }
    if lower.contains("firefox") { push(&mut names, "firefox.exe"); }
    if lower.contains("maa") { push(&mut names, "maa.exe"); }
    if lower.contains("code") { push(&mut names, "code.exe"); }
    names
}

#[cfg(windows)]
fn find_exe(app: &str) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let names = exe_names(app);
    if names.is_empty() { return None; }
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.ok()?;
    let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while ok {
        let name = String::from_utf16_lossy(&entry.szExeFile)
            .trim_end_matches('\0')
            .to_ascii_lowercase();
        if names.iter().any(|candidate| name == *candidate) {
            let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, entry.th32ProcessID) };
            if let Ok(process) = process {
                let mut buffer = vec![0u16; 32768];
                let mut length = buffer.len() as u32;
                let result = unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length) };
                unsafe { CloseHandle(process).ok(); }
                if result.is_ok() {
                    let path = String::from_utf16_lossy(&buffer[..length as usize]);
                    if Path::new(&path).is_file() {
                        unsafe { CloseHandle(snapshot).ok(); }
                        return Some(path);
                    }
                }
            }
        }
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        ok = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    unsafe { CloseHandle(snapshot).ok(); }
    find_installed(&names)
}

#[cfg(not(windows))]
fn find_exe(_app: &str) -> Option<String> { None }

#[cfg(windows)]
fn find_installed(names: &[String]) -> Option<String> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(root) = std::env::var_os(key) { roots.push(PathBuf::from(root)); }
    }
    let relatives = [
        "Google/Chrome/Application/chrome.exe",
        "Microsoft/Edge/Application/msedge.exe",
        "Mozilla Firefox/firefox.exe",
        "Programs/Microsoft VS Code/Code.exe",
        "Programs/MAA/MAA.exe",
        "MAA/MAA.exe",
    ];
    for root in roots {
        for rel in relatives {
            let candidate = root.join(rel);
            if !candidate.is_file() { continue; }
            let file = candidate.file_name().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
            if names.contains(&file) { return Some(candidate.display().to_string()); }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::exe_names;

    #[test]
    fn known_apps_map_to_exe_names() {
        assert!(exe_names("Google Chrome").iter().any(|n| n == "chrome.exe"));
        assert!(exe_names("Microsoft Edge").iter().any(|n| n == "msedge.exe"));
        assert!(exe_names("Claude Code").iter().any(|n| n == "claude.exe"));
        assert!(exe_names("maa").iter().any(|n| n == "maa.exe"));
    }
}
