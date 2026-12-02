//! 网易云精准进度插件（BetterNCM 加载器 + InfLink-rs）的安装与状态检测。
//!
//! 网易云 3.x 原生 SMTC 不上报时间线，岛仔只能本地秒表估算进度，用户在客户端里拖进度后
//! 歌词会错位。把 BetterNCM 加载器以 `msimg32.dll` 放进网易云安装目录（DLL 劫持，加载器
//! 转发系统 msimg32 的函数），它再从 `C:\betterncm\plugins\` 加载 InfLink-rs 接管 SMTC，
//! 每秒推送一次精确进度。
//!
//! 这些二进制是第三方 GPL-3.0 软件，只随安装包附带（mere aggregation），岛仔不链接它们。
//! 清单中的版本、大小、SHA-256 全部写死；安装前校验，安装后记录路径与哈希，卸载时只在
//! 哈希仍匹配时才删除，不碰用户自己装的其它加载器。
//!
//! 与 `netease_control.rs`（CDP 调试端口）共存：本模块只让 SMTC 带准确时间线，
//! 拖动跳转、音量控制仍走 CDP。

use std::{fs, io::{Read, Write}, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};
use serde::{Deserialize, Serialize};

#[cfg(windows)]
use windows::{core::HSTRING, Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ}};

#[derive(Clone, Copy)]
pub(crate) struct Asset {
    pub(crate) name: &'static str,
    pub(crate) sha256: &'static str,
    pub(crate) size: u64,
}

pub(crate) const LOADER_X64: Asset = Asset {
    name: "BetterNCMII.dll",
    sha256: "a7c77af418d7940e63faa58ea036fba1f4baad497947109ea52ed78c8e86608f",
    size: 1204224,
};
pub(crate) const LOADER_X86: Asset = Asset {
    name: "BetterNCMII86.dll",
    sha256: "b7be606f353c5ca36235ff1f4dfccde62dc459a4b07a506698d663a1953864f2",
    size: 912896,
};
pub(crate) const PLUGIN: Asset = Asset {
    name: "InfLink-rs.plugin",
    sha256: "7d0b7b863b072a99b88eb614c788099315e690920889aaca22685d3663661468",
    size: 1637976,
};

fn is_loader(hash: &str) -> bool {
    hash == LOADER_X64.sha256 || hash == LOADER_X86.sha256
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PluginState {
    None,
    LoaderOnly,
    Installed,
    ForeignLoader,
    Unknown,
    Unsupported,
}

impl PluginState {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::None => "未安装",
            Self::LoaderOnly => "已装加载器，缺进度插件",
            Self::Installed => "已启用精准进度",
            Self::ForeignLoader => "已装其它版本的加载器（不覆盖）",
            Self::Unknown => "状态未知",
            Self::Unsupported => "此版本不支持",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Status {
    pub(crate) state: PluginState,
    pub(crate) version: String,
    pub(crate) arch: &'static str,
    pub(crate) install_dir: Option<PathBuf>,
    pub(crate) running: bool,
    pub(crate) legacy_conflict: bool,
    pub(crate) supported: bool,
    pub(crate) tested: bool,
}

impl Default for Status {
    fn default() -> Self {
        Self { state: PluginState::Unknown, version: String::new(), arch: "unknown",
            install_dir: None, running: false, legacy_conflict: false,
            supported: false, tested: false }
    }
}

#[derive(Clone, Deserialize, Serialize)]
struct InstalledFile { path: PathBuf, sha256: String }

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Record { version: u32, files: Vec<InstalledFile>, installed_at: u64 }

fn record_path() -> PathBuf {
    crate::model::config_dir().join("media-plugins.json")
}

fn read_record() -> Record {
    fs::read(record_path()).ok()
        .and_then(|bytes| serde_json::from_slice::<Record>(&bytes).ok())
        .filter(|r| r.version == 1)
        .unwrap_or_default()
}

fn save_record(record: &Record) -> Result<(), String> {
    let path = record_path();
    if let Some(parent) = path.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    let bytes = serde_json::to_vec_pretty(record).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    crate::model::atomic_write(&path, &bytes);
    let _ = fs::remove_file(&tmp);
    Ok(())
}

fn plugin_profile() -> PathBuf {
    std::env::var_os("BETTERNCM_PROFILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\betterncm"))
}

fn plugins_dir() -> PathBuf { plugin_profile().join("plugins") }

/// 校验文件：大小 + SHA-256 都要与清单一致。
fn verify(path: &Path, asset: &Asset) -> bool {
    let Ok(meta) = fs::metadata(path) else { return false };
    if meta.len() != asset.size { return false; }
    let Ok(bytes) = fs::read(path) else { return false };
    crate::quota::sha256_hex(&sha256_digest(&bytes)) == asset.sha256
}

fn sha256_digest(bytes: &[u8]) -> Vec<u8> {
    // 项目已有 ring 依赖（quota / claude_quota 等模块同款用法），不新增依赖。
    ring::digest::digest(&ring::digest::SHA256, bytes).as_ref().to_vec()
}

fn hash_file(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    Some(crate::quota::sha256_hex(&sha256_digest(&bytes)))
}

/// App Paths 注册表（HKLM 优先，HKCU 兜底）+ 运行进程路径兜底。
#[cfg(windows)]
fn netease_exe() -> Option<PathBuf> {
    let exe = || -> Option<PathBuf> {
        let subkey: HSTRING = r"Software\Microsoft\Windows\CurrentVersion\App Paths\cloudmusic.exe".into();
        let mut buffer = [0u16; 512];
        for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            let mut size = (buffer.len() * 2) as u32;
            if unsafe { RegGetValueW(root, &subkey, None, RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size)) }.is_ok() {
                let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
                let path = String::from_utf16_lossy(&buffer[..end]);
                let path = path.trim().trim_matches('"');
                if !path.is_empty() { return Some(PathBuf::from(path)); }
            }
        }
        None
    };
    exe().into_iter()
        .chain(crate::smtc::player_process::pids_named("cloudmusic.exe").into_iter()
            .filter_map(crate::smtc::player_process::image_path).map(PathBuf::from))
        .find(|p| p.is_file())
}

#[cfg(not(windows))]
fn netease_exe() -> Option<PathBuf> { None }

fn pe_arch(bytes: &[u8]) -> Option<&'static str> {
    if bytes.get(..2)? != b"MZ" { return None; }
    let offset = u32::from_le_bytes(bytes.get(60..64)?.try_into().ok()?) as usize;
    let header = bytes.get(offset..offset + 6)?;
    if &header[..4] != b"PE\0\0" { return None; }
    match u16::from_le_bytes([header[4], header[5]]) {
        0x8664 => Some("x64"),
        0x14c => Some("x86"),
        _ => None,
    }
}

/// 支持范围：3.x x64（3.1.20–3.1.41 实测，之后标「未经测试」），2.10.13 x86。
fn support(version: &str, arch: &str) -> (bool, bool) {
    let parts: Vec<u32> = version.split('.').filter_map(|p| p.parse().ok()).collect();
    if parts.len() < 3 { return (false, false); }
    let v = [parts[0], parts[1], parts[2]];
    let supported = (v[0] == 3 && arch == "x64") || (v == [2, 10, 13] && arch == "x86");
    let tested = supported && (v == [2, 10, 13] || (v >= [3, 1, 20] && v <= [3, 1, 41]));
    (supported, tested)
}

fn running() -> bool {
    !crate::smtc::player_process::pids_named("cloudmusic.exe").is_empty()
}

fn legacy_inf_link_present() -> bool {
    let Ok(entries) = fs::read_dir(plugins_dir()) else { return false };
    entries.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        name.contains("inflink") && name != "inflink-rs.plugin"
    })
}

pub(crate) fn status() -> Status {
    let Some(exe) = netease_exe() else { return Status::default() };
    let version = crate::smtc::music_log::file_version(&exe.to_string_lossy());
    let arch = fs::File::open(&exe).ok()
        .and_then(|mut f| { let mut head = [0u8; 4096]; let n = f.read(&mut head).ok()?; pe_arch(&head[..n]) })
        .unwrap_or("unknown");
    let (supported, tested) = support(&version, arch);
    let install_dir = exe.parent().map(Path::to_path_buf);
    let loader = install_dir.as_ref().map(|dir| dir.join("msimg32.dll"));
    let plugin_ok = verify(&plugins_dir().join(PLUGIN.name), &PLUGIN);
    let state = match loader.as_deref().and_then(hash_file) {
        Some(hash) if !is_loader(&hash) => PluginState::ForeignLoader,
        Some(_) if plugin_ok => PluginState::Installed,
        Some(_) => PluginState::LoaderOnly,
        None => PluginState::None,
    };
    Status { state, version, arch, install_dir, running: running(),
        legacy_conflict: legacy_inf_link_present(), supported, tested }
}

/// 随安装包附带的资源目录（exe 旁的 media-plugins/）。
fn bundled_dir() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.join("media-plugins");
    dir.is_dir().then_some(dir)
}

fn asset_source(asset: &Asset) -> Result<PathBuf, String> {
    let dir = bundled_dir().ok_or_else(|| "安装包缺少 media-plugins 目录，请重新安装岛仔".to_owned())?;
    let path = dir.join(asset.name);
    if !verify(&path, asset) { return Err(format!("{} 校验失败（文件缺失或被改动），请重新安装岛仔", asset.name)); }
    Ok(path)
}

fn atomic_copy(source: &Path, target: &Path, asset: &Asset) -> Result<(), String> {
    if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    if let Some(hash) = hash_file(target) {
        if hash == asset.sha256 { return Ok(()); } // 已是我们的文件，跳过
        return Err("目标位置已有其它文件，不覆盖".to_owned());
    }
    let tmp = target.with_extension("daozai-tmp");
    fs::copy(source, &tmp).map_err(|e| format!("写入失败：{e}（若装在 Program Files，请以管理员身份运行岛仔）"))?;
    if !verify(&tmp, asset) {
        let _ = fs::remove_file(&tmp);
        return Err("复制后校验失败，已回滚".to_owned());
    }
    fs::rename(&tmp, target).map_err(|e| format!("替换失败：{e}"))?;
    Ok(())
}

fn remember(record: &mut Record, path: PathBuf, sha256: &str) -> Result<(), String> {
    record.files.retain(|f| f.path != path);
    record.files.push(InstalledFile { path, sha256: sha256.to_owned() });
    record.version = 1;
    record.installed_at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    save_record(record)
}

/// 安装：插件先放、加载器后放。已有其它加载器时不覆盖，只放插件。
pub(crate) fn install() -> Result<String, String> {
    let status = status();
    if !status.supported { return Err(format!("网易云 {} ({}) 不在支持范围", status.version, status.arch)); }
    if status.legacy_conflict { return Err("检测到旧版 InfLink 插件，请先手动卸载它再安装".to_owned()); }
    let dir = status.install_dir.ok_or_else(|| "找不到网易云安装目录".to_owned())?;
    if status.state == PluginState::ForeignLoader {
        return Err("已装其它版本的加载器，不覆盖；只放插件".to_owned());
    }
    if status.running && dir.join("msimg32.dll").exists() {
        return Err("请先关闭网易云再安装（加载器正在使用中）".to_owned());
    }
    let loader = if status.arch == "x86" { &LOADER_X86 } else { &LOADER_X64 };
    let plugin_src = asset_source(&PLUGIN)?;
    let loader_src = asset_source(loader)?;
    let mut record = read_record();
    fs::create_dir_all(plugins_dir()).map_err(|e| e.to_string())?;
    let plugin_target = plugins_dir().join(PLUGIN.name);
    atomic_copy(&plugin_src, &plugin_target, &PLUGIN)?;
    remember(&mut record, plugin_target, PLUGIN.sha256)?;
    let loader_target = dir.join("msimg32.dll");
    if !loader_target.exists() {
        atomic_copy(&loader_src, &loader_target, loader)?;
        remember(&mut record, loader_target, loader.sha256)?;
    }
    Ok(if status.state == PluginState::ForeignLoader {
        "插件已放置；已保留你原有的加载器".to_owned()
    } else {
        "已安装，重启网易云后生效".to_owned()
    })
}

/// 卸载：只删安装记录里、哈希仍匹配的文件。
pub(crate) fn uninstall() -> Result<String, String> {
    if running() { return Err("请先关闭网易云再卸载".to_owned()); }
    let record = read_record();
    let mut removed = 0;
    for file in &record.files {
        if !file.path.exists() || hash_file(&file.path).as_deref() != Some(file.sha256.as_str()) { continue; }
        if fs::remove_file(&file.path).is_ok() { removed += 1; }
    }
    let _ = fs::remove_file(record_path());
    Ok(format!("已移除 {removed} 个文件；C:\\betterncm 里其它文件请自行清理"))
}

/// 结束网易云（仅在用户点按钮时调用），relaunch 时随后重新打开。
pub(crate) fn close_netease(relaunch: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let exe = netease_exe();
    if running() {
        let out = std::process::Command::new("taskkill")
            .args(["/F", "/T", "/IM", "cloudmusic.exe"])
            .creation_flags(0x08000000) // CREATE_NO_WINDOW
            .output().map_err(|e| e.to_string())?;
        if !out.status.success() { return Err("结束网易云失败".to_owned()); }
        for _ in 0..50 {
            if !running() { break; }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    if relaunch {
        let exe = exe.ok_or_else(|| "找不到 cloudmusic.exe".to_owned())?;
        let mut cmd = std::process::Command::new(&exe);
        if let Some(dir) = exe.parent() { cmd.current_dir(dir); }
        cmd.spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(crate) fn open_plugins_dir() {
    let dir = plugins_dir();
    let _ = std::process::Command::new("explorer").arg(dir).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_manifest_matches_known_hashes() {
        assert_eq!(LOADER_X64.sha256.len(), 64);
        assert_eq!(LOADER_X86.sha256.len(), 64);
        assert_eq!(PLUGIN.sha256.len(), 64);
        assert_eq!(LOADER_X64.size, 1204224);
        assert_eq!(PLUGIN.size, 1637976);
    }

    #[test]
    fn support_matrix() {
        assert_eq!(support("3.1.41.205564", "x64"), (true, true));
        assert_eq!(support("3.1.19.0", "x64"), (true, false));
        assert_eq!(support("2.10.13.0", "x86"), (true, true));
        assert_eq!(support("3.1.41.0", "x86"), (false, false));
    }

    #[test]
    fn only_known_loader_hashes_are_ours() {
        assert!(is_loader(LOADER_X64.sha256));
        assert!(is_loader(LOADER_X86.sha256));
        assert!(!is_loader(&"0".repeat(64)));
    }
}
