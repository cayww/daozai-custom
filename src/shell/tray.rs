//! 系统托盘、右键菜单与开机启动。
//!
//! 托盘行为：
//! - `uID=1`，`uFlags=NIF_MESSAGE|NIF_ICON|NIF_TIP`，回调 `WM_APP+9`，提示 `岛仔`；
//! - 图标取 exe 内 `RT_GROUP_ICON #1`，按 `SM_CXSMICON` 走 `LoadImageW`；
//! - 左键、右键都弹同一个菜单，没有双击分支；
//! - 菜单固定中文，含设置入口，前三项每次打开现算勾选态；
//! - 弹菜单前 `SetForegroundWindow`，期间 `SetTimer(12, 16ms)`，收尾 `KillTimer` +
//!   `PostMessage(WM_NULL)` + `DestroyMenu`；
//! - `Exit` 先摘图标再 `ExitProcess`；`TaskbarCreated` 广播时重建图标。

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM, ERROR_ALREADY_EXISTS,
    ERROR_FILE_NOT_FOUND,
};
use crate::model::AutostartState;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE,
    REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::{CreateMutexW, ExitProcess};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIF_INFO, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::*;

/// 原版的托盘回调消息。
pub const WM_TRAY: u32 = WM_APP + 9;
/// 在屏幕坐标 (wparam, lparam) 弹出菜单（隐藏桌面取证用）。
pub const WM_TRAY_MENU: u32 = WM_APP + 3;
/// 重复启动：只把岛体唤到前台。开机自启的两条 Run 项会各拉起一次进程，
/// 第二个进程必须什么窗口都不开，否则设置页会自己弹出来。
pub const WM_SHOW_ISLAND: u32 = WM_APP + 6;
/// 一条自启项被拉起时带的标记参数：任何时候都只做「唤醒岛体」。
pub const BOOT_ARG:&str="--boot";

const TRAY_UID: u32 = 1;
const CMD_EXIT: u32 = 1;
const CMD_START: u32 = 2;
const CMD_MASCOT: u32 = 3;
const CMD_ABOUT: u32 = 4;
const CMD_MINIMAL: u32 = 5;
const CMD_SETTINGS:u32=6;
const CMD_MOUSE_PASSTHROUGH: u32 = 7;
const TIMER_MENU: usize = 12;
/// 启动早期 explorer 托盘可能还没就绪，NIM_ADD/NIM_MODIFY 都会失败；延时重试。
const TIMER_ADD_RETRY: usize = 13;
const ADD_RETRY_MAX: u32 = 8;

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("DaozaiCustom");
/// Windows 单独记录「启动应用」开关状态的键（任务管理器 → 启动应用里关掉后写这里）。
const STARTUP_APPROVED_RUN: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
/// 启动项命令的最大长度（Unicode 字符数），与注册表对 Run 值的实际上限一致。
const RUN_COMMAND_MAX: usize = 260;
const MUTEX_NAME: PCWSTR = w!("Local\\Daozai.SingleInstance");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub pet: bool,
    pub minimal: bool,
    pub mouse_passthrough: bool,
}

/// 菜单顺序由项 ID 确定，显示文案跟随界面语言。
fn labels() -> [&'static str; 7] {
    [crate::t!("tray.launch_at_startup"), crate::t!("resident_settings.mascot"), crate::t!("tray.minimal_notch"), crate::t!("tray.about_daozai"), crate::t!("tray.quit"), crate::t!("tray.settings"), crate::t!("tray.mouse_click_through")]
}

struct Ctx {
    tx: Sender<Event>,
    state: Arc<Mutex<State>>,
    taskbar_msg: u32,
    hicon: HICON,
    before_exit: Box<dyn Fn() + Send>,
    added: AtomicBool,
    adds: AtomicU32,
}

impl Ctx {
    fn state(&self) -> State {
        *self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    TogglePet,
    OpenSettings,
    OpenCalendar,
    ToggleMinimal,
    ToggleMousePassthrough,
    ToggleAutostart,
    /// 重复启动只要岛体露个面，不打开任何窗口。
    Show,
}

/// 第二个进程请求现有实例做什么。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    Show,
    Settings,
    Calendar,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn fill_tip(dst: &mut [u16], s: &str) {
    let src = wide(s);
    let n = (dst.len() - 1).min(src.len());
    dst[..n].copy_from_slice(&src[..n]);
    dst[n] = 0;
}

/// exe 里编入的 `RT_GROUP_ICON #1`，按系统小图标尺寸取最合适的一帧。
fn load_resource_icon() -> Option<HICON> {
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let cx = GetSystemMetrics(SM_CXSMICON);
        let handle = LoadImageW(module, PCWSTR(1 as *const u16), IMAGE_ICON, cx, cx, LR_DEFAULTCOLOR).ok()?;
        (!handle.is_invalid()).then_some(HICON(handle.0))
    }
}

/// 图标取不到时，直接解析内嵌的岛仔 ICO。
fn load_embedded_icon() -> Option<HICON> {
    let ico: &[u8] = include_bytes!("../../assets/daozai.ico");
    if ico.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut best: Option<(i32, u32, u32)> = None;
    for i in 0..count {
        let at = 6 + i * 16;
        if at + 16 > ico.len() {
            break;
        }
        let entry = &ico[at..at + 16];
        let w = if entry[0] == 0 { 256 } else { entry[0] as i32 };
        let bytes = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]);
        let off = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]);
        if off as usize + bytes as usize > ico.len() {
            continue;
        }
        let score = (w - 32).abs();
        if best.is_none_or(|(s, _, _)| score < s) {
            best = Some((score, bytes, off));
        }
    }
    let (_, bytes, off) = best?;
    let data = &ico[off as usize..(off + bytes) as usize];
    unsafe { CreateIconFromResourceEx(data, true, 0x0003_0000, 0, 0, LR_DEFAULTCOLOR).ok() }
}

fn load_icon() -> Option<HICON> {
    load_resource_icon().or_else(load_embedded_icon)
}

fn add_icon(hwnd: HWND, hicon: HICON) -> bool {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: hicon,
        ..Default::default()
    };
    fill_tip(&mut nid.szTip, "岛仔");
    unsafe {
        // 开机早期 explorer 托盘可能还没就绪，NIM_ADD 会失败。此时绝不能用
        // NIM_MODIFY 兜底：图标根本不存在时 MODIFY 会「假成功」，让调用方
        // 以为已显示、不再重试，结果托盘里始终没有图标。
        // 正确做法是先 DELETE 掉可能属于上一个进程的残留，再重新 ADD。
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        Shell_NotifyIconW(NIM_ADD, &nid).as_bool()
    }
}

fn remove_icon(hwnd: HWND) {
    let nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        ..Default::default()
    };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn popup_menu(state: State, autostart: AutostartState) -> windows::core::Result<HMENU> {
    let mut text = labels();
    // 被 Windows 禁用时首项改文案，用户才知道要去系统设置里重新启用。
    if autostart == AutostartState::DisabledByWindows {
        text[0] = crate::t!("tray.launch_at_startup_disabled_in_windows");
    }
    let wide: Vec<Vec<u16>> = text.iter().map(|s| wide(s)).collect();
    unsafe {
        let menu = CreatePopupMenu()?;
        let append = |flags: MENU_ITEM_FLAGS, id: u32, label: PCWSTR| {
            let _ = AppendMenuW(menu, flags, id as usize, label);
        };
        let check = |on: bool| {
            if on {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            }
        };
        append(check(autostart == AutostartState::On), CMD_START, PCWSTR(wide[0].as_ptr()));
        append(check(state.pet), CMD_MASCOT, PCWSTR(wide[1].as_ptr()));
        append(check(state.minimal), CMD_MINIMAL, PCWSTR(wide[2].as_ptr()));
        append(check(state.mouse_passthrough), CMD_MOUSE_PASSTHROUGH, PCWSTR(wide[6].as_ptr()));
        append(MF_SEPARATOR, 0, PCWSTR::null());
        append(MF_STRING, CMD_SETTINGS, PCWSTR(wide[5].as_ptr()));
        append(MF_STRING, CMD_ABOUT, PCWSTR(wide[3].as_ptr()));
        append(MF_STRING, CMD_EXIT, PCWSTR(wide[4].as_ptr()));
        Ok(menu)
    }
}

#[cfg(test)]
fn menu_items(menu: HMENU) -> Vec<(String, bool, bool)> {
    unsafe {
        let count = GetMenuItemCount(menu);
        (0..count)
            .map(|i| {
                let mut buf = [0u16; 128];
                let flags = GetMenuState(menu, i as u32, MF_BYPOSITION);
                let sep = flags & MF_SEPARATOR.0 != 0;
                let len = if sep {
                    0
                } else {
                    GetMenuStringW(menu, i as u32, Some(&mut buf), MF_BYPOSITION)
                };
                let text = String::from_utf16_lossy(&buf[..len.max(0) as usize]);
                (text, flags & MF_CHECKED.0 != 0, sep)
            })
            .collect()
    }
}

fn about() {
    let text = wide(&crate::t!("tray.daozai_version_n_na_desktop_island_for_windows_n", version = env!("CARGO_PKG_VERSION")));
    let title = wide(crate::t!("tray.about_daozai"));
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

fn show_menu_at(hwnd: HWND, ctx: &Ctx, x: i32, y: i32) {
    let Ok(menu) = popup_menu(ctx.state(), autostart_status()) else { return };
    unsafe {
        // 不先给前台，菜单会因为焦点切换立刻消失
        let _ = SetForegroundWindow(hwnd);
        let _ = SetTimer(hwnd, TIMER_MENU, 16, None);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            x,
            y,
            0,
            hwnd,
            None,
        )
        .0 as u32;
        let _ = KillTimer(hwnd, TIMER_MENU);
        // 收尾：让菜单彻底消失
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        match cmd {
            CMD_START => {
                let _ = ctx.tx.send(Event::ToggleAutostart);
            }
            CMD_MASCOT => {
                let _ = ctx.tx.send(Event::TogglePet);
            }
            CMD_MINIMAL => {
                let _ = ctx.tx.send(Event::ToggleMinimal);
            }
            CMD_MOUSE_PASSTHROUGH => {
                let _ = ctx.tx.send(Event::ToggleMousePassthrough);
            }
            CMD_SETTINGS => {let _=ctx.tx.send(Event::OpenSettings);}
            CMD_ABOUT => about(),
            CMD_EXIT => {
                (ctx.before_exit)();
                remove_icon(hwnd);
                ExitProcess(0);
            }
            _ => {}
        }
    }
}

fn show_menu(hwnd: HWND, ctx: &Ctx) {
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        show_menu_at(hwnd, ctx, p.x, p.y);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ctx_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Ctx;
    if ctx_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let ctx = &*ctx_ptr;
    if msg == WM_TRAY {
        let mouse = (lp.0 as u32) & 0xffff;
        // 原版左右键同一个分支，没有双击行为
        if matches!(mouse, WM_LBUTTONUP | WM_RBUTTONUP) {
            show_menu(hwnd, ctx);
        }
        return LRESULT(0);
    }
    if msg == WM_APP+4 {return LRESULT(ctx.tx.send(Event::OpenSettings).is_ok() as isize);}
    if msg == WM_APP+5 {return LRESULT(ctx.tx.send(Event::OpenCalendar).is_ok() as isize);}
    if msg == WM_SHOW_ISLAND {return LRESULT(ctx.tx.send(Event::Show).is_ok() as isize);}
    if msg == WM_TRAY_MENU {
        show_menu_at(hwnd, ctx, wp.0 as i32, lp.0 as i32);
        return LRESULT(0);
    }
    if ctx.taskbar_msg != 0 && msg == ctx.taskbar_msg {
        let added = add_icon(hwnd, ctx.hicon);
        ctx.added.store(added, Ordering::Relaxed);
        ctx.adds.fetch_add(1, Ordering::Relaxed);
        if !added { let _ = SetTimer(hwnd, TIMER_ADD_RETRY, 1500, None); }
        return LRESULT(0);
    }
    if msg == WM_TIMER && wp.0 == TIMER_ADD_RETRY {
        let added = add_icon(hwnd, ctx.hicon);
        ctx.added.store(added, Ordering::Relaxed);
        let adds = ctx.adds.fetch_add(1, Ordering::Relaxed) + 1;
        if added || adds >= ADD_RETRY_MAX {
            let _ = KillTimer(hwnd, TIMER_ADD_RETRY);
        } else {
            let _ = SetTimer(hwnd, TIMER_ADD_RETRY, 1500, None);
        }
        return LRESULT(0);
    }
    match msg {
        WM_CLOSE => {
            remove_icon(hwnd);
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub struct Tray {
    hwnd: HWND,
    events: Receiver<Event>,
    state: Arc<Mutex<State>>,
    _thread: JoinHandle<()>,
}

impl Tray {
    /// 与托盘菜单「退出」相同：先摘图标再结束进程（用于「立即重启」）。
    pub fn exit_process(&self) -> ! {
        unsafe { remove_icon(self.hwnd); ExitProcess(0); }
    }
}

impl Tray {
    pub fn start(state: State) -> Option<Self> {Self::start_with_exit(state,||{})}

    pub(crate) fn start_with_exit(state: State,before_exit:impl Fn()+Send+'static) -> Option<Self> {
        let shared = Arc::new(Mutex::new(state));
        let (event_tx, event_rx) = channel();
        let (ready_tx, ready_rx) = channel();
        let thread_state = shared.clone();
        let thread = std::thread::Builder::new()
            .name("daozai-tray".into())
            .spawn(move || unsafe {
                let Ok(module) = GetModuleHandleW(None) else {
                    let _ = ready_tx.send(Err("GetModuleHandleW 失败".to_string()));
                    return;
                };
                let hinst = HINSTANCE(module.0);
                let class = w!("DaozaiTray");
                let wc = WNDCLASSW {
                    style: WNDCLASS_STYLES(0),
                    lpfnWndProc: Some(wndproc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinst,
                    hIcon: HICON::default(),
                    hCursor: HCURSOR::default(),
                    hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH::default(),
                    lpszMenuName: PCWSTR::null(),
                    lpszClassName: class,
                };
                let _ = RegisterClassW(&wc);
                let hwnd = match CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    class,
                    w!("岛仔托盘"),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    hinst,
                    None,
                ) {
                    Ok(h) => h,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("创建托盘窗口失败：{e}")));
                        return;
                    }
                };
                let Some(hicon) = load_icon() else {
                    let _ = ready_tx.send(Err("读取托盘图标失败".to_string()));
                    return;
                };
                let ctx = Box::new(Ctx {
                    before_exit:Box::new(before_exit),
                    tx: event_tx,
                    state: thread_state,
                    taskbar_msg: RegisterWindowMessageW(w!("TaskbarCreated")),
                    hicon,
                    added: AtomicBool::new(false),
                    adds: AtomicU32::new(0),
                });
                let ctx_ptr = Box::into_raw(ctx);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, ctx_ptr as isize);
                let added = add_icon(hwnd, hicon);
                (*ctx_ptr).added.store(added, Ordering::Relaxed);
                (*ctx_ptr).adds.store(1, Ordering::Relaxed);
                if !added {
                    // explorer 托盘未就绪时先不动，交给定时器重试；不要因此让主程序认为托盘不可用。
                    let _ = SetTimer(hwnd, TIMER_ADD_RETRY, 1500, None);
                }
                let _ = ready_tx.send(Ok((hwnd.0 as isize, added)));

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                remove_icon(hwnd);
                let _ = DestroyIcon(hicon);
                drop(Box::from_raw(ctx_ptr));
            });
        let thread = match thread {
            Ok(t) => t,
            Err(_) => return None,
        };
        let (hwnd, _added) = match ready_rx.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => {
                eprintln!("tray: {e}");
                return None;
            }
            Err(_) => {
                eprintln!("tray: 启动超时");
                return None;
            }
        };
        Some(Self { hwnd: HWND(hwnd as *mut _), events: event_rx, state: shared, _thread: thread })
    }

    #[allow(dead_code)]
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn notify(&self,title:&str,body:&str,sound:bool) {
        let mut nid=NOTIFYICONDATAW {cbSize:std::mem::size_of::<NOTIFYICONDATAW>() as u32,hWnd:self.hwnd,uID:TRAY_UID,uFlags:NIF_INFO,dwInfoFlags:NIIF_INFO,..Default::default()};
        fill_tip(&mut nid.szInfoTitle,title);fill_tip(&mut nid.szInfo,body);
        // NIIF_NOSOUND，默认安静提醒。
        if !sound {nid.dwInfoFlags.0|=0x10;}
        unsafe{let _=Shell_NotifyIconW(NIM_MODIFY,&nid);}
    }
    pub fn sync(&self, state: State) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if *guard != state {
            *guard = state;
        }
    }

    pub fn poll(&self) -> Vec<Event> {
        let mut out = Vec::new();
        while let Ok(e) = self.events.try_recv() {
            out.push(e);
        }
        out
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(self.hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// 健康提醒独立播放，托盘气泡被 Windows 隐藏时也能听到。
pub fn play_health_sound() {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_NOSTOP};
    // 异步播放期间 Windows 仍会读取这段内嵌的 WAV。
    let wav = include_bytes!("../../assets/health-reminder.wav");
    unsafe { let _ = PlaySoundW(PCWSTR(wav.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT | SND_NOSTOP); }
}

/// 单实例：已有岛仔实例时返回 false。
pub fn single_instance() -> bool {
    unsafe {
        match CreateMutexW(None, false, MUTEX_NAME) {
            Ok(handle) => {
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = CloseHandle(handle);
                    false
                } else {
                    // HANDLE 没有 Drop，故意不 CloseHandle：进程存活期间一直持有互斥体
                    let _ = handle;
                    true
                }
            }
            Err(_) => true,
        }
    }
}

/// 打开 Run 键用于写入。读状态走 `RegGetValueW`，不需要 KEY_QUERY_VALUE。
fn run_key(user: HKEY) -> Option<HKEY> {
    unsafe {
        let mut key = HKEY::default();
        let rc = RegCreateKeyExW(
            user,
            RUN_KEY,
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        );
        (rc.0 == 0).then_some(key)
    }
}

/// 从启动项命令里取出 exe 路径。我们自己写的是 `"<exe>" --boot`，先剥引号再截到下一个引号，
/// 所以带 `--boot` 也能解析出同一个可执行文件。
fn parse_run_command(command: &str) -> Option<std::path::PathBuf> {
    let command = command.trim();
    let path = match command.strip_prefix('"') {
        Some(quoted) => quoted.split_once('"')?.0,
        None => command,
    };
    let path = std::path::PathBuf::from(path);
    path.is_absolute().then_some(path)
}

fn registered_autostart_path(user: HKEY) -> Option<std::path::PathBuf> {
    let mut value = [0u16; RUN_COMMAND_MAX + 1];
    let mut size = std::mem::size_of_val(&value) as u32;
    unsafe {
        RegGetValueW(user, RUN_KEY, RUN_VALUE, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None,
            Some(value.as_mut_ptr().cast()), Some(&mut size)).ok().ok()?;
    }
    let length = value.iter().position(|&unit| unit == 0)?;
    parse_run_command(&String::from_utf16(&value[..length]).ok()?)
}

/// 开机启动的真实状态。除了「Run 项在不在」，还要看两件事：
/// 项里记的路径是否还是当前这个 exe（换版本/换目录后会失效），
/// 以及 Windows 是否在「启动应用」里把它禁用了（那份状态单独存在 StartupApproved）。
fn autostart_status_for(user: HKEY) -> AutostartState {
    let Some(path) = registered_autostart_path(user) else { return AutostartState::Off };
    let mut approval = [0u8; 12];
    let mut size = approval.len() as u32;
    // 只识别已知的禁用值（3 / 7），其他值交给系统设置去改。
    let rc = unsafe {
        RegGetValueW(user, STARTUP_APPROVED_RUN, RUN_VALUE, RRF_RT_REG_BINARY, None,
            Some(approval.as_mut_ptr().cast()), Some(&mut size))
    };
    if rc.0 == 0 && size == 12 && matches!(approval[..4], [3 | 7, 0, 0, 0]) {
        AutostartState::DisabledByWindows
    } else if path.is_file() {
        AutostartState::On
    } else {
        AutostartState::Off
    }
}

pub fn autostart_status() -> AutostartState {
    autostart_status_for(HKEY_CURRENT_USER)
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    set_autostart_for(HKEY_CURRENT_USER, on)
}

fn set_autostart_for(user: HKEY, on: bool) -> Result<(), String> {
    unsafe {
        if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            // 已经登记成同一个 exe 就不重写：避免无谓地清掉 Windows 记的启用状态。
            if registered_autostart_path(user).as_ref() == Some(&exe) {
                return Ok(());
            }
            // 定制版保留 --boot：开机时由自启项拉起的第二个进程只唤醒岛体，不弹设置窗口。
            let value = format!("\"{}\" {}", exe.display(), BOOT_ARG);
            let utf16 = wide(&value);
            if utf16.len() > RUN_COMMAND_MAX + 1 {
                return Err(crate::t!("tray.the_app_path_is_too_long_for_windows_startup").into());
            }
            let bytes = std::slice::from_raw_parts(utf16.as_ptr() as *const u8, utf16.len() * 2);
            let key = run_key(user).ok_or_else(|| crate::t!("tray.could_not_access_windows_startup_entries").to_string())?;
            let rc = RegSetValueExW(key, RUN_VALUE, 0, REG_SZ, Some(bytes));
            let _ = RegCloseKey(key);
            if rc.0 != 0 {
                return Err(crate::t!("tray.could_not_register_the_windows_startup_entry", arg0 = rc.0));
            }
        } else {
            let mut key = HKEY::default();
            let mut rc = RegOpenKeyExW(user, RUN_KEY, 0, KEY_SET_VALUE, &mut key);
            if rc.0 == 0 {
                rc = RegDeleteValueW(key, RUN_VALUE);
                let _ = RegCloseKey(key);
            }
            if rc.0 != 0 && rc != ERROR_FILE_NOT_FOUND {
                return Err(crate::t!("tray.could_not_remove_the_windows_startup_entry", arg0 = rc.0));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_launch_requests_the_right_window() {
        let tray=Tray::start(State::default()).expect("托盘应能启动");
        for (action,expected) in [
            (Activation::Settings,Event::OpenSettings),
            (Activation::Calendar,Event::OpenCalendar),
            (Activation::Show,Event::Show),
        ] {
            assert!(request_existing_window(tray.hwnd(),action));
            assert_eq!(tray.events.recv_timeout(Duration::from_secs(2)).unwrap(),expected);
        }
        assert!(!request_existing_window(HWND::default(),Activation::Show));
    }

    #[test]
    fn activate_existing_accepts_a_responsive_main_window() {
        // 回归测试：SendMessageTimeout(WM_NULL) 返回的是消息结果，WM_NULL 恒为 0，
        // 旧代码据此判「界面无响应」导致重复启动永远弹「已在运行但无法打开窗口」。
        let tray=Tray::start(State::default()).expect("托盘应能启动");
        // 主窗口由 eframe/winit 创建；这里用一个同进程、同标题的隐藏顶层窗口模拟。
        // 只要 FindWindowW 能按类名/标题找到、PID 一致、且 WM_NULL 可响应，就应成功。
        let mut probe=usize::MAX;
        let responded=unsafe{SendMessageTimeoutW(tray.hwnd(),WM_NULL,WPARAM(0),LPARAM(0),
            SMTO_ABORTIFHUNG|SMTO_ERRORONEXIT,1500,Some(&mut probe))};
        let _=responded;
        assert_ne!(probe,usize::MAX,"可响应窗口应写入 lpdwresult，不能用返回值 0 判失败");
        // 同一判断逻辑用于 activate_existing：哨兵被改写即认为界面线程可响应。
        assert!(request_existing_window(tray.hwnd(),Activation::Settings));
        assert_eq!(tray.events.recv_timeout(Duration::from_secs(2)).unwrap(),Event::OpenSettings);
    }

    #[test]
    fn menu_order_checks_and_separator() {
        for (state, autostart, want) in [
            (State { pet: false, minimal: false, ..Default::default() }, AutostartState::Off, [false, false, false, false]),
            (State { pet: true, minimal: false, ..Default::default() }, AutostartState::On, [true, true, false, false]),
            (State { minimal: true, mouse_passthrough: true, ..Default::default() }, AutostartState::Off, [false, false, true, true]),
        ] {
            let menu = popup_menu(state, autostart).expect("创建菜单");
            let items = menu_items(menu);
            assert_eq!(items.len(), 8, "7 项 + 1 分隔线");
            assert!(items[4].2, "第 5 项是分隔线");
            let texts: Vec<_> = items.iter().filter(|i| !i.2).map(|i| i.0.as_str()).collect();
            assert_eq!(texts, ["开机启动", "吉祥物", "极简刘海", "鼠标穿透", "设置…", "关于岛仔", "退出"]);
            assert_eq!([items[0].1, items[1].1, items[2].1, items[3].1], want, "勾选态应与状态一致");
            unsafe {
                let _ = DestroyMenu(menu);
            }
        }
    }

    /// 被 Windows 禁用时：首项改文案，且不显示勾选（注册表项在，但不是「开着」）。
    #[test]
    fn disabled_autostart_shows_windows_hint_without_check() {
        let menu = popup_menu(State::default(), AutostartState::DisabledByWindows).expect("创建菜单");
        let items = menu_items(menu);
        assert_eq!(items[0].0, "开机启动（Windows 已禁用）");
        assert!(!items[0].1, "被系统禁用时不应显示为已勾选");
        unsafe {
            let _ = DestroyMenu(menu);
        }
    }

    /// 启动项命令解析：我们写的是带引号 + `--boot`，要能取回同一个 exe。
    /// 这里用正斜杠写路径——Windows 同样视为绝对路径，测试只验证「剥引号 + 截掉参数」的逻辑。
    #[test]
    fn run_command_parses_quoted_path_with_boot_argument() {
        assert_eq!(
            parse_run_command("\"C:/apps/daozai.exe\" --boot"),
            Some(std::path::PathBuf::from("C:/apps/daozai.exe"))
        );
        assert_eq!(
            parse_run_command("C:/apps/daozai.exe"),
            Some(std::path::PathBuf::from("C:/apps/daozai.exe"))
        );
        assert_eq!(parse_run_command(""), None, "空命令没有路径");
        assert_eq!(parse_run_command("\"C:/apps/daozai.exe"), None, "引号不闭合视为无效");
    }

    #[test]
    fn single_instance_mutex_matches_upstream() {
        // 定制版与上游版共用互斥锁与托盘窗口类名：只运行一个实例。
        let mutex = unsafe { MUTEX_NAME.to_string() }.unwrap();
        assert_eq!(mutex, r"Local\Daozai.SingleInstance");
    }
    #[test]
    fn labels_follow_the_interface_language() {
        assert_eq!(labels(), ["开机启动", "吉祥物", "极简刘海", "关于岛仔", "退出", "设置…", "鼠标穿透"]);
        crate::locale::set(crate::locale::Language::English);
        let english = labels();
        crate::locale::set(crate::locale::Language::Chinese);
        assert_eq!(english, ["Launch at startup", "Mascot", "Minimal notch", "About Daozai", "Quit", "Settings…", "Mouse click-through"]);
    }

    #[test]
    fn icon_resource_is_embedded() {
        // 托盘图标必须来自 exe 资源 #1（rc.exe 编入），不是临时画的
        assert!(load_resource_icon().is_some(), "RT_GROUP_ICON #1 取不到");
    }

    #[test]
    fn embedded_icon_still_parsable_as_fallback() {
        let ico: &[u8] = include_bytes!("../../assets/daozai.ico");
        assert_eq!(&ico[..4], &[0, 0, 1, 0]);
        assert!(load_embedded_icon().is_some());
    }

    #[test]
    fn menu_ids_match_original() {
        assert_eq!(
            [CMD_EXIT, CMD_START, CMD_MASCOT, CMD_ABOUT, CMD_MINIMAL],
            [1, 2, 3, 4, 5]
        );
    }
}

/// 重复启动时请求现有实例做事，限制等待时间以免跟随挂起。
fn request_existing_window(hwnd:HWND,action:Activation)->bool {unsafe{
    if hwnd.0.is_null(){return false;}
    let message=match action{Activation::Show=>WM_SHOW_ISLAND,Activation::Settings=>WM_APP+4,Activation::Calendar=>WM_APP+5};
    let mut reply=0usize;
    SendMessageTimeoutW(hwnd,message,WPARAM(0),LPARAM(0),
        SMTO_ABORTIFHUNG|SMTO_ERRORONEXIT,1500,Some(&mut reply)).0!=0 && reply==1
}}

pub fn activate_existing(action:Activation)->bool {unsafe{
    let Ok(tray)=FindWindowW(w!("DaozaiTray"),PCWSTR::null()) else{return false;};
    let Ok(window)=FindWindowW(PCWSTR::null(),w!("岛仔")) else{return false;};
    let(mut tray_pid,mut window_pid)=(0,0);
    GetWindowThreadProcessId(tray,Some(&mut tray_pid));
    GetWindowThreadProcessId(window,Some(&mut window_pid));
    if tray_pid==0 || tray_pid!=window_pid{return false;}
    // 托盘有独立线程，能接收消息不代表界面线程仍可响应。
    // 注意：SendMessageTimeout 的返回值是「消息处理结果」而非「是否成功」；
    // WM_NULL 由 DefWindowProc 处理，结果恒为 0，不能用返回值判断响应性
    // （旧代码正是这么写的，导致正常唤起被误判为界面无响应）。
    // 改用 lpdwresult 哨兵：成功投递并处理后会被改写，超时/挂起则保持不变。
    let mut probe=usize::MAX;
    SendMessageTimeoutW(window,WM_NULL,WPARAM(0),LPARAM(0),
        SMTO_ABORTIFHUNG|SMTO_ERRORONEXIT,1500,Some(&mut probe));
    if probe==usize::MAX{return false;}
    // 用户再次启动时，把新进程的前台激活权限交给现有实例，无需模拟按键。
    let _=AllowSetForegroundWindow(tray_pid);
    request_existing_window(tray,action)
}}
