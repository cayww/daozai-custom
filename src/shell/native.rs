//! Windows 的非激活窗口、形状区域与命中测试。
//!
//! 对齐原版实测（`BUILD-ORDER-v1.md` §1/§5）：
//! - `WS_POPUP` + `WS_EX_TOPMOST|TOOLWINDOW|NOREDIRECTIONBITMAP|NOACTIVATE`；
//! - `SetWindowRgn` 用三种矩形：收起 179×34@(230,0)、展开 512×186@(64,0)、
//!   极简收起 112×14@(264,0)，坐标是 640×190 逻辑点；
//! - 命中区与 region 分开：收起 143×22@(253,5)、展开 416×132@(110,5)，
//!   命中区外 `HTTRANSPARENT`，真实点击落给下层窗口；
//! - 前台窗口切走（`EVENT_SYSTEM_FOREGROUND`，且不是本进程）时通知主线程收起；
//! - 原版没有可用的 Esc 收起入口（§2.5），这里也不注册键盘钩子。

use crate::poll_clock::PollClock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreatePolygonRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn,
    HRGN, RGN_OR, WINDING,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetCapture, ReleaseCapture, RegisterHotKey, UnregisterHotKey,
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT,
    VK_LBUTTON, VK_MENU, VK_MBUTTON, VK_RCONTROL, VK_RMENU, VK_RBUTTON, VK_RSHIFT,
    VK_SHIFT, VK_XBUTTON1, VK_XBUTTON2,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

const SUBCLASS_ID: usize = 0x4E55_5341; // "DAOZAI"
const ISLAND_HOTKEY_IDS: [i32; 2] = [0x4440, 0x4441];
#[allow(dead_code)]
const WS_EX_NOREDIRECTIONBITMAP: isize = 0x0020_0000;

/// 命中区（物理像素，窗口坐标，left/top/right/bottom）。
static HIT: OnceLock<Mutex<Vec<(i32, i32, i32, i32)>>> = OnceLock::new();
/// 前台窗口切到别的进程时置位，由主线程消费。
static FG_CHANGED: AtomicBool = AtomicBool::new(false);
// 前台事件在安装钩子的 UI 线程上派发。
thread_local! {
    static FG_CONTEXT: std::cell::RefCell<Option<eframe::egui::Context>> = const { std::cell::RefCell::new(None) };
    static CLICK_THROUGH_HOLD: std::cell::Cell<ClickThroughHold> = const { std::cell::Cell::new(ClickThroughHold { hwnd: HWND(std::ptr::null_mut()), passive: false, key: None, key_down: false, active: false }) };
    static ISLAND_HOTKEY: std::cell::Cell<Option<(HWND, i32, crate::model::WechatWakeShortcut)>> = const { std::cell::Cell::new(None) };
    static ISLAND_HOTKEY_PRESSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[derive(Clone, Copy, Default)]
struct ClickThroughHold {
    hwnd: HWND,
    passive: bool,
    /// 当前生效的按住键；None 表示未开启鼠标穿透。
    key: Option<crate::model::MousePassthroughKey>,
    key_down: bool,
    active: bool,
}

impl ClickThroughHold {
    fn sync(key_down: bool, button_down: bool) -> bool {
        let mut hold = CLICK_THROUGH_HOLD.get();
        if hold.hwnd.0.is_null() { return false; }
        // 一次鼠标操作从按下到松开都交给同一个窗口。
        let active = if button_down { hold.active } else { key_down };
        let changed = active != hold.active;
        hold.key_down = key_down;
        hold.active = active;
        CLICK_THROUGH_HOLD.set(hold);
        if changed {
            unsafe {
                // 分层显示窗口靠 owner alpha=1 承载画面；穿透时保留它，避免画面消失。
                let mut alpha = 255;
                let keep_layered = GetLayeredWindowAttributes(hold.hwnd, None, Some(&mut alpha), None).is_ok()
                    && alpha == crate::layered::OWNER_ALPHA;
                set_mouse_passthrough_style(hold.hwnd, hold.passive || active, keep_layered);
                if active && GetCapture() == hold.hwnd { let _ = ReleaseCapture(); }
            }
        }
        active
    }
}

fn any_mouse_button_down() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2]
        .iter()
        .any(|key| unsafe { GetAsyncKeyState(key.0 as i32) < 0 })
}

/// 钩子收到按键事件时判断「按住键」是否仍处于按下状态。
/// Alt/Ctrl/Shift 左右键共用同一个虚拟键，钩子回调时异步状态尚未更新，
/// 因此收到一侧松开时还要查另一侧是否仍按着。
fn held_after_key_event(
    key: crate::model::MousePassthroughKey,
    code: u32,
    down: bool,
    is_down: impl Fn(u16) -> bool,
) -> Option<bool> {
    let key = key.virtual_key();
    if code == u32::from(key) { return Some(down); }
    let [left, right] = match key {
        key if key == VK_MENU.0 => [VK_LMENU.0, VK_RMENU.0],
        key if key == VK_CONTROL.0 => [VK_LCONTROL.0, VK_RCONTROL.0],
        key if key == VK_SHIFT.0 => [VK_LSHIFT.0, VK_RSHIFT.0],
        _ => return None,
    };
    if code == u32::from(left) { Some(down || is_down(right)) }
    else if code == u32::from(right) { Some(down || is_down(left)) }
    else { None }
}

/// 全局键盘钩子收到任意按键按下/松开时调用，由当前配置的穿透键过滤。
pub(crate) fn click_through_key_changed(code: u32, down: bool) {
    let Some(key) = CLICK_THROUGH_HOLD.get().key else { return; };
    if let Some(held) = held_after_key_event(key, code, down, |key| unsafe { GetAsyncKeyState(i32::from(key)) < 0 }) {
        update_click_through_key(held);
    }
}

/// 设置里开启/关闭鼠标穿透或更换快捷键时调用。
pub fn set_mouse_passthrough_key(key: Option<crate::model::MousePassthroughKey>) {
    let hold = CLICK_THROUGH_HOLD.get();
    if hold.key == key { return; }
    CLICK_THROUGH_HOLD.set(ClickThroughHold { key, ..hold });
    update_click_through_key(false);
}

fn update_click_through_key(down: bool) {
    let hold = CLICK_THROUGH_HOLD.get();
    if hold.hwnd.0.is_null() || hold.key_down == down { return; }
    ClickThroughHold::sync(down, any_mouse_button_down());
    FG_CONTEXT.with_borrow(|context| {
        if let Some(context) = context {
            context.request_repaint_of(eframe::egui::ViewportId::ROOT);
        }
    });
}

unsafe fn set_mouse_passthrough_style(hwnd: HWND, passive: bool, keep_layered: bool) {
    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    let transparent = WS_EX_TRANSPARENT.0 as isize;
    let layered = WS_EX_LAYERED.0 as isize;
    if passive && (ex & (transparent | layered)) != (transparent | layered) {
        // 跨进程点击穿透需要 WS_EX_LAYERED | WS_EX_TRANSPARENT；单靠 HTTRANSPARENT
        // 只对同线程窗口有效。DComp 窗口加分层位后要显式给 alpha=255 才保持可见。
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | transparent | layered);
        if !keep_layered {
            let _ = SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), 255, LWA_ALPHA);
        }
    } else if !passive && ex & transparent != 0 {
        let remove = if keep_layered { transparent } else { transparent | layered };
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !remove);
    }
}

// `WS_EX_NOREDIRECTIONBITMAP` 只能在 CreateWindowEx 时设置（运行时 SetWindowLongPtrW
// 会回 ERROR_INVALID_PARAMETER），本项目用 GL 合成窗口，加上这一位后画面上什么都
// 看不到，因此不使用；具体见 `apply_style` 注释与交付说明。

fn hit() -> &'static Mutex<Vec<(i32, i32, i32, i32)>> {
    HIT.get_or_init(|| Mutex::new(Vec::new()))
}

fn inside_hit(x: i32, y: i32) -> bool {
    hit()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|&(l, t, r, b)| x >= l && x < r && y >= t && y < b)
}

fn file_drag_region(
    region: (i32, i32, i32, i32),
    zone: Option<(i32, i32, i32, i32)>,
    capture: bool,
) -> (i32, i32, i32, i32) {
    match zone.filter(|_| capture) {
        Some(zone) => (
            region.0.min(zone.0),
            region.1.min(zone.1),
            region.2.max(zone.2),
            region.3.max(zone.3),
        ),
        None => region,
    }
}

#[derive(Default)]
struct DragCapture {
    origin: Option<(i32, i32)>,
    moved: bool,
}

impl DragCapture {
    fn update(
        &mut self,
        down: bool,
        cursor: Option<(i32, i32)>,
        zone: Option<(i32, i32, i32, i32)>,
        threshold: (i32, i32),
    ) -> bool {
        let Some(cursor) = cursor.filter(|_| down && zone.is_some()) else {
            *self = Self::default();
            return false;
        };
        let inside = |(x, y): (i32, i32)| {
            zone.is_some_and(|(l, t, r, b)| x >= l && x < r && y >= t && y < b)
        };
        let origin = *self.origin.get_or_insert(cursor);
        self.moved |=
            (cursor.0 - origin.0).abs() > threshold.0 || (cursor.1 - origin.1).abs() > threshold.1;
        // 只接收从感应区外拖进来的文件：在岛下方的标签栏里按下（含连续点击、拖标签、选文字）
        // 不能扩大窗口区域，否则 HTTRANSPARENT 拦不住跨进程点击，下层窗口会点不动。
        self.moved && !inside(origin) && inside(cursor)
    }
}

/// 拖文件进岛：拖放感应区只在每帧的 `update` 里检查，而岛静止时（没有吉祥物动画、
/// 没有播放音乐，例如侧边停靠）一秒才画一帧，拖到岛上往往来不及扩大接收区域。
/// 这里用一个几乎不占资源的小线程：每 80 ms 看一次鼠标键，只有按住且光标在岛的画布内时
/// 才请求重绘，让感应区及时生效；平时不触发任何绘制。
fn watch_drag(
    hwnd: HWND,
    ctx: eframe::egui::Context,
    passive: Arc<AtomicBool>,
    strip: Arc<Mutex<Option<(i32, i32, i32, i32)>>>,
) {
    let raw = hwnd.0 as isize;
    let mut was_down = false;
    let _ = std::thread::Builder::new()
        .name("daozai-drag-watch".into())
        .spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(80));
            unsafe {
                let hwnd = HWND(raw as *mut _);
                if !IsWindow(hwnd).as_bool() {
                    return;
                }
                let down = GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0
                    || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0;
                // 松开后补一帧，让拖放状态及时复位；否则静止时一秒才画一帧，连续点击会沿用上次的按下位置。
                if was_down && !down {
                    ctx.request_repaint();
                }
                was_down = down;
                // 点穿态：光标不产生 WM_MOUSEMOVE，需主动轮询唤醒；范围严格限制在细条矩形，
                // 不用 GetWindowRgnBox（本地 DComp 下它覆盖整块画布，会持续无谓重绘）。
                let is_passive = passive.load(Ordering::Relaxed);
                let inside_strip = if is_passive {
                    let strip = strip.lock().unwrap_or_else(|e| e.into_inner());
                    let mut cursor = POINT::default();
                    let mut window = RECT::default();
                    match (
                        &*strip,
                        GetCursorPos(&mut cursor),
                        GetWindowRect(hwnd, &mut window),
                    ) {
                        (Some((l, t, r, b)), Ok(()), Ok(())) => {
                            let x = cursor.x - window.left;
                            let y = cursor.y - window.top;
                            x >= *l && x < *r && y >= *t && y < *b
                        }
                        _ => false,
                    }
                } else {
                    false
                };
                if !down && !inside_strip {
                    continue;
                }
                if down {
                    let mut cursor = POINT::default();
                    let mut rect = RECT::default();
                    if GetCursorPos(&mut cursor).is_err() || GetWindowRect(hwnd, &mut rect).is_err()
                    {
                        continue;
                    }
                    if cursor.x < rect.left
                        || cursor.x >= rect.right
                        || cursor.y < rect.top
                        || cursor.y >= rect.bottom
                    {
                        continue;
                    }
                }
                ctx.request_repaint();
            }
        });
}

// 图形上下文和原生样式就绪后重新启用逐像素合成；不能只依赖创建 HWND 时的请求。
fn enable_alpha_composition(hwnd: HWND) -> windows::core::Result<()> {
    use windows::Win32::Graphics::Dwm::{
        DwmEnableBlurBehindWindow, DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND,
    };
    unsafe {
        let region = CreateRectRgn(0, 0, -1, -1);
        if region.0.is_null() {
            return Err(windows::core::Error::from_win32());
        }
        let blur = DWM_BLURBEHIND {
            dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
            fEnable: true.into(),
            hRgnBlur: region,
            ..Default::default()
        };
        let result = DwmEnableBlurBehindWindow(hwnd, &blur);
        let _ = DeleteObject(region);
        result
    }
}

// ---------- 毛玻璃：窗口区域 ----------
//
// 兼容后端（无逐像素透明）按轮廓裁剪窗口区域；毛玻璃的实时模糊见 `composition.rs`。

/// Windows「透明效果」开关；读不到时返回 None。
fn system_transparency() -> Option<bool> {
    use windows::{core::w, Win32::System::Registry::*};
    let mut value = 1u32;
    let mut size = 4u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    }
    .is_ok();
    ok.then_some(value != 0)
}

/// 是否使用合成引擎的实时模糊。系统「透明效果」关闭时宿主背景画刷只会画出一块纯色，
/// 却仍要合成器为这扇窗口持续工作；部分核显旧驱动在这种状态下会整机闪屏卡死，因此直接不用，
/// 由岛体自己画半透明底色。注册表每 2 秒最多读一次；状态变化时写一条诊断。
fn compositor_blur_allowed() -> bool {
    use std::cell::Cell;
    thread_local! { static CACHE: Cell<(Option<std::time::Instant>, Option<bool>)> = const { Cell::new((None, None)) }; }
    CACHE.with(|cache| {
        let (at, last) = cache.get();
        if let (Some(at), Some(last)) = (at, last) {
            if at.elapsed() < Duration::from_secs(2) {
                return last;
            }
        }
        let allowed = system_transparency() != Some(false);
        cache.set((Some(std::time::Instant::now()), Some(allowed)));
        allowed
    })
}

/// 把逻辑坐标的轮廓换算成物理像素，作为去重的键和区域的输入。
fn glass_key(shapes: &[crate::app::GlassShape], ppp: f32) -> Vec<i32> {
    use crate::app::GlassShape;
    let px = |v: f32| (v * ppp).round() as i32;
    let mut key = Vec::new();
    for shape in shapes {
        match shape {
            GlassShape::Outline(_) | GlassShape::Notch { .. } | GlassShape::Docked { .. } => {
                let points = shape.outline();
                key.push(-1);
                key.push(points.len() as i32);
                for p in &points {
                    key.push(px(p.x));
                    key.push(px(p.y));
                }
            }
            GlassShape::Round(r, radius) => {
                key.extend([
                    -2,
                    px(r.left()),
                    px(r.top()),
                    px(r.right()),
                    px(r.bottom()),
                    px(*radius * 2.0),
                ]);
            }
        }
    }
    key
}

/// 按 `glass_key` 的结果合成窗口区域（多块轮廓取并集）。
unsafe fn glass_region(key: &[i32]) -> Option<HRGN> {
    let mut out: Option<HRGN> = None;
    let mut i = 0;
    while i < key.len() {
        let part = match key[i] {
            -1 => {
                let n = key[i + 1] as usize;
                let points: Vec<POINT> = (0..n)
                    .map(|j| POINT {
                        x: key[i + 2 + j * 2],
                        y: key[i + 3 + j * 2],
                    })
                    .collect();
                i += 2 + n * 2;
                if points.len() < 3 {
                    continue;
                }
                CreatePolygonRgn(&points, WINDING)
            }
            _ => {
                let (l, t, r, b, d) = (key[i + 1], key[i + 2], key[i + 3], key[i + 4], key[i + 5]);
                i += 6;
                CreateRoundRectRgn(l, t, r + 1, b + 1, d, d)
            }
        };
        if part.0.is_null() {
            continue;
        }
        match out {
            None => out = Some(part),
            Some(all) => {
                let _ = CombineRgn(all, all, part, RGN_OR);
                let _ = DeleteObject(part);
            }
        }
    }
    out
}

/// 命中区外 `HTTRANSPARENT`（鼠标投给下层窗口），命中区内 `HTCLIENT`。
unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_HOTKEY
        && ISLAND_HOTKEY.get().is_some_and(|(owner, id, _)| owner == hwnd && wp.0 == id as usize)
    {
        ISLAND_HOTKEY_PRESSED.set(!ISLAND_HOTKEY_PRESSED.get());
        FG_CONTEXT.with_borrow(|context| {
            if let Some(context) = context { context.request_repaint_of(eframe::egui::ViewportId::ROOT); }
        });
        return LRESULT(0);
    }
    if matches!(
        msg,
        WM_DWMCOMPOSITIONCHANGED | WM_DISPLAYCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED
    ) || (msg == WM_SHOWWINDOW && wp.0 != 0)
    {
        // 隐藏创建到首次显示、隐藏后恢复时也要恢复透明；等框架处理完窗口状态再应用。
        let result = DefSubclassProc(hwnd, msg, wp, lp);
        let _ = enable_alpha_composition(hwnd);
        return result;
    }
    // 保留框架的焦点通知；lParam=-1 禁止系统在激活时重画透明窗口的顶边。
    if msg == WM_NCACTIVATE {
        return DefSubclassProc(hwnd, msg, wp, LPARAM(-1));
    }
    if msg == WM_NCPAINT {
        return LRESULT(0);
    }
    if msg == WM_MOUSEACTIVATE
        && GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_NOACTIVATE.0 as isize != 0
    {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if msg == WM_NCHITTEST {
        let x = (lp.0 & 0xffff) as u16 as i16 as i32;
        let y = ((lp.0 >> 16) & 0xffff) as u16 as i16 as i32;
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_ok() {
            let px = x - rect.left;
            let py = y - rect.top;
            return if inside_hit(px, py) {
                LRESULT(HTCLIENT as isize)
            } else {
                LRESULT(HTTRANSPARENT as isize)
            };
        }
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

unsafe extern "system" fn on_foreground(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if event != EVENT_SYSTEM_FOREGROUND || hwnd.0.is_null() {
        return;
    }
    let mut pid = 0u32;
    let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    // 自己（含托盘窗口）拿到前台不算「切走」
    if pid != 0 && pid != GetCurrentProcessId() {
        FG_CHANGED.store(true, Ordering::Relaxed);
        FG_CONTEXT.with_borrow(|context| {
            if let Some(ctx) = context {
                ctx.request_repaint_of(eframe::egui::ViewportId::ROOT);
            }
        });
    }
}

/// winit 会在显示/改属性时重写窗口样式，所以每帧按需兜一次底。
unsafe fn apply_style(hwnd: HWND, editing: bool, raise: bool) {
    let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
    let want = (style | WS_POPUP.0 as isize)
        & !((WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0)
            as isize);
    let mut frame_changed = false;
    if want != style {
        SetWindowLongPtrW(hwnd, GWL_STYLE, want);
        frame_changed = true;
    }
    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    // 冻结单要求 0x08200088（含 WS_EX_NOREDIRECTIONBITMAP）。该位只能在
    // CreateWindowEx 时设置，运行时 SetWindowLongPtrW 会回 ERROR_INVALID_PARAMETER；
    // 而给 GL/窗口渲染的 HWND 加上它之后画面完全不被合成（实测可见像素为 0）。
    // 因此这里只保留可用的 TOPMOST|TOOLWINDOW|NOACTIVATE，去掉会露在任务栏的
    // APPWINDOW；ACCEPTFILES（winit 默认）也去掉，拖放走的是 OLE RegisterDragDrop，
    // 不依赖 WM_DROPFILES，这样 ex style 就是 0x08000088。
    // 置顶由 SetWindowPos 管理，避免样式标记与实际窗口层级脱节。
    let mut want_ex = (ex | WS_EX_TOOLWINDOW.0 as isize)
        & !(WS_EX_APPWINDOW.0 as isize)
        & !(WS_EX_ACCEPTFILES.0 as isize);
    if editing {
        want_ex &= !(WS_EX_NOACTIVATE.0 as isize);
    } else {
        want_ex |= WS_EX_NOACTIVATE.0 as isize;
    }
    if want_ex != ex {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, want_ex);
    }
    let topmost = ex & WS_EX_TOPMOST.0 as isize != 0;
    if frame_changed || !topmost || raise {
        // 只有真的 SetWindowPos(HWND_TOPMOST) 才会让 TOPMOST 位生效
        // 每次展开重新抬高实际层级；标记存在时仍可能被别的窗口盖住。
        let mut flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // 输入状态只切换激活权限，避免重画无边框窗口的非客户区。
        if frame_changed {
            flags |= SWP_FRAMECHANGED;
        }
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags);
    }
}

/// 这些渲染路径交给系统的画面可能没有可用的透明通道，透明画布会显示成黑框（#72：AMD RX 6750 GRE 等）。
/// 但同为 AMD，也有不少机器逐像素透明完全正常（#152 RX 5600、#114 AMD 核显）。所以这里只决定
/// 「不直接信任系统合成」：画面改由分层窗口逐像素显示（见 `present_frame`），两类机器都不会有黑框，
/// 边缘也保持抗锯齿；不再像 v0.6.63–0.6.64 那样直接用二值的窗口区域硬裁剪（圆角、肩部全是台阶）。
// 旧 wgpu 后端枚举：D3D11/DComp 栈不再需要轮廓裁剪，仅为历史回归测试保留。
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Backend {
    Dx12,
    Vulkan,
}

#[cfg(test)]
fn surface_needs_outline_clip(backend: Option<Backend>, vendor: &str, renderer: &str) -> bool {
    if matches!(backend, Some(Backend::Dx12 | Backend::Vulkan)) {
        return true;
    }
    if renderer.to_ascii_lowercase().contains("radeon") {
        return true;
    }
    [vendor, renderer].into_iter().any(|name| {
        let name = name.to_ascii_lowercase();
        name.contains("advanced micro devices")
            || name
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|word| matches!(word, "amd" | "ati"))
    })
}

/// 只识别同屏顶部的宽条窗口，普通弹窗、全屏窗口和其他屏幕不触发抬高。
/// `target` 存在时只判断通知矩形是否被遮挡，没有遮挡就不要越过任务栏争抢置顶。
unsafe fn top_bar_above(hwnd: HWND, bounds: crate::display_layout::Bounds, target: Option<RECT>) -> bool {
    use windows::Win32::Graphics::Gdi::{GetWindowRgnBox, NULLREGION};
    use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;

    let mut island = RECT::default();
    if !IsWindowVisible(hwnd).as_bool() || GetWindowRect(hwnd, &mut island).is_err() {
        return false;
    }
    if let Some(target) = target {
        if GetWindowRgnBox(hwnd, &mut RECT::default()) == NULLREGION {
            return false;
        }
        island.left = island.left.max(target.left);
        island.top = island.top.max(target.top);
        island.right = island.right.min(target.right);
        island.bottom = island.bottom.min(target.bottom);
        if island.left >= island.right || island.top >= island.bottom {
            return false;
        }
    }
    let mut current = hwnd;
    let click_through = (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as isize;
    while let Ok(previous) = GetWindow(current, GW_HWNDPREV) {
        current = previous;
        let style = GetWindowLongPtrW(current, GWL_EXSTYLE);
        if style & WS_EX_TOPMOST.0 as isize == 0
            || style & click_through == click_through
            || !IsWindowVisible(current).as_bool()
            || !IsWindowEnabled(current).as_bool()
        {
            continue;
        }
        let mut bar = RECT::default();
        if GetWindowRect(current, &mut bar).is_ok()
            && bar.top <= bounds.top
            && bar.bottom > bounds.top
            && bar.bottom - bar.top <= (bounds.bottom - bounds.top) / 8
            && bar.right - bar.left >= (bounds.right - bounds.left) / 2
            && bar.left < island.right
            && bar.right > island.left
            && bar.top < island.bottom
            && bar.bottom > island.top
        {
            return true;
        }
    }
    false
}

/// 兼容后端的分层窗口状态：先按轮廓裁剪，读回到带透明的画面后再切到分层窗口。
#[derive(Default)]
enum Layering {
    /// 不需要（透明合成正常）或还没收到第一帧。
    #[default]
    Pending,
    Active(crate::layered::Layered),
    /// 读不到 alpha 或系统拒绝：一直用轮廓裁剪。
    Unavailable,
}

pub struct Window {
    hwnd: HWND,
    layering: Layering,
    region: (i32, i32, i32, i32),
    expanded: bool,
    hook: HWINEVENTHOOK,
    browser_state: (Option<bool>, PollClock),
    drag_capture: DragCapture,
    /// 当前生效的贴合轮廓（物理像素键）、毛玻璃的合成模糊层与其状态。
    glass: Option<Vec<i32>>,
    backdrop: Option<crate::composition::Backdrop>,
    blur: bool,
    blur_unavailable: bool,
    opaque_surface: bool,
    /// 读回画面没有透明通道时，用来补算边缘 alpha 的岛体轮廓（物理像素）。
    outline: ShapeAlpha,
    /// 极简细条点穿态（普通 bool 标志，不写任何 WS_EX_TRANSPARENT/LAYERED 样式位）。
    passive: Arc<AtomicBool>,
    /// 点穿态细条的精确物理矩形，供 watch_drag 在该范围内唤醒悬停。
    strip: Arc<Mutex<Option<(i32, i32, i32, i32)>>>,
}

/// 按岛体轮廓补出来的 alpha：轮廓每帧随 `update` 更新，蒙版只在轮廓或画面尺寸变化时重算。
#[derive(Default)]
struct ShapeAlpha {
    /// 读回的画面确实没有透明通道，正在用轮廓补 alpha。
    active: bool,
    key: Vec<i32>,
    polygons: Vec<Vec<(f32, f32)>>,
    mask: Option<([usize; 2], Vec<i32>, Vec<u8>)>,
    frame: Vec<u8>,
}

impl ShapeAlpha {
    fn set_shapes(&mut self, shapes: &[crate::app::GlassShape], ppp: f32) {
        let key = glass_key(shapes, ppp);
        if key == self.key {
            return;
        }
        self.polygons = shapes
            .iter()
            .map(|shape| {
                shape
                    .outline()
                    .iter()
                    .map(|p| (p.x * ppp, p.y * ppp))
                    .collect()
            })
            .collect();
        self.key = key;
    }

    /// 把读回的画面套上轮廓 alpha，返回交给分层窗口的画面。
    fn apply(&mut self, size: [usize; 2], rgba: &[u8]) -> &[u8] {
        if !self
            .mask
            .as_ref()
            .is_some_and(|(s, k, _)| *s == size && *k == self.key)
        {
            self.mask = Some((
                size,
                self.key.clone(),
                crate::layered::coverage_mask(size, &self.polygons),
            ));
        }
        let (_, _, mask) = self.mask.as_ref().unwrap();
        crate::layered::apply_mask(rgba, mask, &mut self.frame);
        &self.frame
    }
}

impl Window {
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// 注册 / 改绑全局呼出键；返回 false 表示被其他程序占用。
    pub fn set_island_hotkey(&self, key: Option<&str>) -> bool {
        use crate::model::KeyCombination;
        let shortcut = match key {
            Some(key) => match KeyCombination::parse_island(key) {
                Some(shortcut) => Some(shortcut),
                None => return false,
            },
            None => None,
        };
        set_island_hotkey(self.hwnd, shortcut)
    }

    /// 外壳每帧取走一次热键状态。
    pub fn take_island_hotkey(&self) -> bool {
        ISLAND_HOTKEY_PRESSED.replace(false)
    }

    fn canvas_rect(&self) -> Option<RECT> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut r).ok()?; }
        Some(r)
    }

    /// 顶栏遮挡通知或整岛时，恢复输入窗口及分层画面的层级，保留前台焦点。
    /// `notice` 是通知矩形（画布逻辑坐标）与 DPI 倍率，只在通知确实被遮挡时抬高。
    pub fn keep_above_top_bar(
        &mut self,
        bounds: crate::display_layout::Bounds,
        notice: Option<(eframe::egui::Rect, f32)>,
    ) {
        let target = if let Some((rect, ppp)) = notice {
            let Some(canvas) = self.canvas_rect() else { return; };
            let x = |v: f32| canvas.left + (v * ppp).round() as i32;
            let y = |v: f32| canvas.top + (v * ppp).round() as i32;
            Some(RECT {
                left: x(rect.left()),
                top: y(rect.top()),
                right: x(rect.right()),
                bottom: y(rect.bottom()),
            })
        } else { None };
        let raised = unsafe {
            top_bar_above(self.hwnd, bounds, target)
                && SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                ).is_ok()
        };
        if raised {
            if let Layering::Active(layered) = &mut self.layering {
                layered.sync(self.hwnd, true);
            }
        }
    }

    /// eframe examples 兼容入口：从 CreationContext 提取 HWND 与 Context。
    #[cfg(windows)]
    pub fn from_cc(cc: &eframe::CreationContext<'_>) -> Option<Self> {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let RawWindowHandle::Win32(handle) = cc.window_handle().ok()?.as_raw() else {
            return None;
        };
        Self::new(
            windows::Win32::Foundation::HWND(handle.hwnd.get() as _),
            cc.egui_ctx.clone(),
        )
    }

    /// D3D11 栈直接传 HWND + egui Context（不再经由 eframe CreationContext）。
    pub fn new(hwnd: windows::Win32::Foundation::HWND, egui_ctx: egui::Context) -> Option<Self> {
        let hook = unsafe {
            apply_style(hwnd, false, false);
            let _ = enable_alpha_composition(hwnd);
            let _ = SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, 0);
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(on_foreground),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if !hook.is_invalid() {
            FG_CONTEXT.set(Some(egui_ctx.clone()));
        }
        CLICK_THROUGH_HOLD.set(ClickThroughHold { hwnd, ..Default::default() });
        let settings = crate::model::Settings::load();
        if settings.island_hotkey_enabled {
            let _ = set_island_hotkey(hwnd, crate::model::KeyCombination::parse_island(&settings.island_hotkey));
        }
        // 区域用哨兵值：首帧（包括启动即隐藏的空区域）也必须真正调用 SetWindowRgn，
        // 否则整块透明画布会挡住下层程序的点击。
        // D3D11+DComp 有逐像素 alpha，不需要旧 wgpu 时代的轮廓裁剪兜底。
        let opaque_surface = false;
        let passive = Arc::new(AtomicBool::new(false));
        let strip = Arc::new(Mutex::new(None));
        watch_drag(hwnd, egui_ctx.clone(), passive.clone(), strip.clone());
        Some(Self {
            hwnd,
            layering: Layering::Pending,
            region: (i32::MIN, 0, 0, 0),
            expanded: false,
            hook,
            browser_state: (None, PollClock::default()),
            drag_capture: DragCapture::default(),
            glass: None,
            backdrop: None,
            blur: false,
            blur_unavailable: false,
            opaque_surface,
            outline: ShapeAlpha::default(),
            passive,
            strip,
        })
    }

    /// 使用目标屏幕的物理坐标定位，并在缩放、岛体大小、水平位置或屏幕连接变化后重新校正。
    /// `scale` 是主窗口的实际像素比（系统 DPI × 岛体大小），画布按它同步调整物理尺寸。
    /// `shift` 是 OLED 像素偏移的位移（物理像素），按展开面板的屏幕余量收窄后叠加在不贴边的一轴上。
    pub fn place_on_display(
        &self,
        scale: f32,
        bounds: crate::display_layout::Bounds,
        offset: f32,
        dock: crate::model::Dock,
        shift: (i32, i32),
    ) -> bool {
        unsafe {
            // 顶部：水平居中 + 水平偏移；左右：贴边 + 竖直偏移，画布换成竖向的大小。
            let origin = if dock.is_side() {
                crate::display_layout::side_origin(
                    bounds,
                    dock,
                    (crate::side_dock::SIDE_W, crate::side_dock::SIDE_H),
                    crate::side_dock::SIDE_HALF_EXTENT,
                    scale,
                    offset,
                )
            } else {
                // 用 horizontal_origin（按 dock 选顶/底边）；island_origin_offset 只认顶边，
                // 底部停靠会被放到屏幕上方。
                crate::display_layout::horizontal_origin(
                    bounds,
                    dock,
                    scale,
                    offset,
                )
            };
            let Some((x, y)) = origin else {
                return false;
            };
            // OLED 像素偏移：只沿不贴边的一轴让开，并按展开面板的余量收窄——位置拉满或屏幕太窄时少挪、不挪，
            // 贴边的一侧也保持严丝合缝，刘海不会和屏幕边缘裂开。
            let (back, forth) = crate::display_layout::shift_slack(
                bounds,
                scale,
                if dock.is_side() {
                    crate::side_dock::SIDE_HALF_EXTENT
                } else {
                    crate::display_layout::ISLAND_HALF_EXTENT
                },
                offset,
                dock,
            );
            let (dx, dy) = (shift.0.clamp(-back, forth), shift.1.clamp(-back, forth));
            let (x, y) = if dock.is_side() {
                (x, y + dy)
            } else {
                (x + dx, y)
            };
            let (canvas_w, canvas_h) = if dock.is_side() {
                (crate::side_dock::SIDE_W, crate::side_dock::SIDE_H)
            } else {
                (crate::app::CANVAS_W, crate::app::WIN_H)
            };
            let (w, h) = (
                (canvas_w * scale).round() as i32,
                (canvas_h * scale).round() as i32,
            );
            let mut current = RECT::default();
            if GetWindowRect(self.hwnd, &mut current).is_err() {
                return false;
            }
            let moved = (current.left, current.top) != (x, y);
            let resized = (current.right - current.left, current.bottom - current.top) != (w, h);
            if moved || resized {
                let flags = SWP_NOACTIVATE
                    | SWP_NOZORDER
                    | if resized {
                        SET_WINDOW_POS_FLAGS(0)
                    } else {
                        SWP_NOSIZE
                    };
                if SetWindowPos(self.hwnd, None, x, y, w, h, flags).is_err() {
                    return false;
                }
            }
            true
        }
    }

    /// 系统背景模糊是否正在生效（毛玻璃皮肤据此选择着色深浅）。
    pub fn blur_active(&self) -> bool {
        self.blur
    }
    pub fn opaque_surface(&self) -> bool {
        self.opaque_surface
    }

    /// 是否需要每帧读回画面交给分层窗口（兼容后端，且分层窗口仍可用）。
    /// 本项目恢复合并前行为：兼容后端直接由 owner 窗口按轮廓裁剪显示，
    /// 不使用上游的分层读回窗口。它在 D3D12 下会把 GPU 整块矩形画面搬到上层，
    /// 导致棋盘诊断里出现直角矩形 + 外层圆角轮廓（用户实测）。
    pub fn wants_frames(&self) -> bool {
        let _ = &self.layering;
        false
    }

    /// 交一帧读回的画面（RGBA，已预乘）。返回画面是否变化。
    /// 首帧看读回的画面有没有真正的透明像素：有就原样交给分层窗口；没有（部分 AMD 显卡的 OpenGL）
    /// 就按岛体轮廓补算边缘 alpha——普通模式也不再退回逐像素「有或没有」的轮廓裁剪。
    pub fn present_frame(&mut self, size: [usize; 2], rgba: &[u8]) -> bool {
        if !self.wants_frames() {
            return false;
        }
        if matches!(self.layering, Layering::Pending) {
            // D3D11+DComp 的交换链有逐像素预乘 alpha；没有旧 wgpu/WGSL 的 alpha=1 约束。
            let real = crate::layered::has_real_alpha(size, rgba);
            // 还没收到过岛体轮廓时无从补 alpha，先保持轮廓裁剪，等下一帧。
            if !real && self.outline.polygons.is_empty() {
                return false;
            }
            match crate::layered::Layered::new() {
                Ok(layered) => {
                    self.outline.active = !real;
                    self.layering = Layering::Active(layered);
                }
                Err(_) => {
                    self.layering = Layering::Unavailable;
                    return false;
                }
            }
        }
        let Layering::Active(layered) = &mut self.layering else {
            return false;
        };
        let frame = if self.outline.active {
            self.outline.apply(size, rgba)
        } else {
            rgba
        };
        match layered.present(self.hwnd, size, frame) {
            // 切到分层窗口后，下一次 update 换回矩形区域（岛仔窗口本身已几乎不可见，只负责命中）。
            Ok(changed) => changed,
            Err(_) => {
                layered.detach(self.hwnd);
                self.layering = Layering::Unavailable;
                self.glass = None;
                self.region = (i32::MIN, 0, 0, 0);
                false
            }
        }
    }

    pub fn logical_origin(&self, scale: f32) -> Option<eframe::egui::Pos2> {
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut r).ok()?;
        }
        Some(eframe::egui::pos2(
            r.left as f32 / scale,
            r.top as f32 / scale,
        ))
    }

    /// 窗口左上角的屏幕物理坐标（GetWindowRect 原值，不除 ppp）。
    /// 跨屏背景采样要用它直接加物理偏移，避免依赖 egui 的 ppp（跨屏后可能滞后）。
    pub fn physical_origin(&self) -> Option<(i32, i32)> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut r).ok()?; }
        Some((r.left, r.top))
    }

    /// 极简细条点穿且鼠标键按下时返回 true，main.rs 据此过滤光标避免岛抢回悬停。
    /// 读普通 passive 标志，不依赖 WS_EX_TRANSPARENT 样式位。
    /// 开启穿透时立刻放下指针捕获与滚动状态，避免旧命中残留。
    pub fn release_pointer_input(&mut self) {
        unsafe {
            if windows::Win32::UI::Input::KeyboardAndMouse::GetCapture() == self.hwnd {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
            }
        }
    }

    pub fn holding_through_strip(&self) -> bool {
        let hold = CLICK_THROUGH_HOLD.get();
        if hold.hwnd == self.hwnd && hold.active && !hold.passive { return false; }
        use windows::Win32::UI::Input::KeyboardAndMouse::VK_MBUTTON;
        self.passive.load(Ordering::Relaxed)
            && unsafe {
                [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
                    .iter()
                    .any(|key| GetAsyncKeyState(key.0 as i32) < 0)
            }
    }
    pub fn take_foreground_change(&mut self) -> bool {
        let changed = FG_CHANGED.swap(false, Ordering::Relaxed);
        if changed {
            self.browser_state.1 = PollClock::default();
        }
        changed
    }

    pub fn browser_at_top(&mut self, settings: &crate::model::Settings) -> Option<bool> {
        if self.browser_state.1.ready(Duration::from_millis(100)) {
            self.browser_state = (
                crate::system::browser_at_top(windows::Win32::Foundation::RECT::default(), settings),
                PollClock::now(),
            );
        }
        self.browser_state.0
    }

    /// 区域参数均为窗口内的逻辑坐标 (x, y, 宽, 高)。
    pub fn update(
        &mut self,
        region: (f32, f32, f32, f32),
        hit_rect: (f32, f32, f32, f32),
        notice_hit: Option<(f32, f32, f32, f32)>,
        strip_rect: Option<(f32, f32, f32, f32)>,
        file_drop_zone: Option<(f32, f32, f32, f32)>,
        glass: Option<&[crate::app::GlassShape]>,
        ppp: f32,
        editing: bool,
        expanded: bool,
    ) {
        let px = |v: f32| (v * ppp).round() as i32;
        let r = (
            px(region.0),
            px(region.1),
            px(region.0 + region.2),
            px(region.1 + region.3),
        );
        // 按住配置的穿透键临时穿透：只改点击目标，不改 D3D11 自绘栈的逐像素渲染。
        let hold = CLICK_THROUGH_HOLD.get();
        let temporary_passthrough = hold.hwnd == self.hwnd && (hold.key_down || hold.active)
            && ClickThroughHold::sync(hold.key_down && hold.key.is_some_and(|key| unsafe {
                GetAsyncKeyState(i32::from(key.virtual_key())) < 0
            }), any_mouse_button_down());
        // 仅在拖动进入感应区后扩大 OLE 接收区域，避免普通点击改变透明窗口裁剪。
        let button_down = unsafe {
            GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 || GetAsyncKeyState(VK_RBUTTON.0 as i32) < 0
        };
        let zone = file_drop_zone
            .filter(|_| !temporary_passthrough)
            .map(|(x, y, w, h)| (px(x), px(y), px(x + w), px(y + h)));
        let mut cursor = POINT::default();
        let mut window = RECT::default();
        let cursor = unsafe {
            (GetCursorPos(&mut cursor).is_ok() && GetWindowRect(self.hwnd, &mut window).is_ok())
                .then_some((cursor.x - window.left, cursor.y - window.top))
        };
        let threshold = unsafe {
            (
                (GetSystemMetrics(SM_CXDRAG) / 2).max(1),
                (GetSystemMetrics(SM_CYDRAG) / 2).max(1),
            )
        };
        let capture = self
            .drag_capture
            .update(button_down, cursor, zone, threshold);
        let r = file_drag_region(r, zone, capture);
        let h = (
            px(hit_rect.0),
            px(hit_rect.1),
            px(hit_rect.0 + hit_rect.2),
            px(hit_rect.1 + hit_rect.3),
        );
        let mut hits = vec![h];
        if let Some((x, y, w, h)) = notice_hit {
            hits.push((px(x), px(y), px(x + w), px(y + h)));
        }
        *hit().lock().unwrap_or_else(|e| e.into_inner()) = hits;
        // 点穿态：有可见区域、命中区为空、无通知命中、非拖放捕获。
        // 只写普通标志，绝不翻转 WS_EX_TRANSPARENT/WS_EX_LAYERED（那是 DComp 渲染核心）。
        let is_passive = (r.2 > r.0 && r.3 > r.1) && h.2 == h.0 && notice_hit.is_none() && !capture;
        self.passive.store(is_passive, Ordering::Relaxed);
        *self.strip.lock().unwrap_or_else(|e| e.into_inner()) =
            strip_rect.map(|(x, y, w, h)| (px(x), px(y), px(x + w), px(y + h)));
        // 毛玻璃：合成引擎的模糊块贴合岛体轮廓。兼容后端（D3D12/Vulkan/AMD）即使叠了分层显示窗口，
        // 岛仔窗口自身也必须按轮廓裁剪：D3D12 翻转模型交换链不遵守 owner 的 1/255 alpha，
        // 矩形窗口区域会把透明画布的黑底露成四角黑块（用户实测：关掉 D3D12 立即消失）。
        let _ = capture;
        // 兼容后端（D3D12/Vulkan/AMD）不启用独立模糊底板：合并前这条路径一直是关掉的。
        // 上游分层窗口虽然让系统模糊能透出来，但底板按 blur_pieces 比岛体大一圈，
        // 用户实测会在胶囊外多出一层更大的圆角矩形（不是液态玻璃的白边）；
        // 液态玻璃自己采样壁纸，不需要这层，关掉也省一次合成器重建。
        match glass.filter(|g| {
            !g.is_empty()
                && !self.blur_unavailable
                && !self.opaque_surface
                && compositor_blur_allowed()
        }) {
            Some(shapes) => {
                if self.backdrop.is_none() {
                    match crate::composition::Backdrop::new() {
                        Ok(backdrop) => self.backdrop = Some(backdrop),
                        Err(_) => self.blur_unavailable = true,
                    }
                }
                if let Some(backdrop) = &mut self.backdrop {
                    match backdrop.show(self.hwnd, &crate::app::blur_pieces(shapes, ppp)) {
                        Ok(()) => self.blur = true,
                        Err(_) => {
                            backdrop.hide();
                            self.blur = false;
                            self.blur_unavailable = true;
                        }
                    }
                }
            }
            None => {
                if let Some(backdrop) = &mut self.backdrop {
                    backdrop.hide();
                }
                self.blur = false;
            }
        }
        // 记下岛体轮廓：读回画面没有透明通道时，分层窗口按它补算边缘 alpha。
        if self.opaque_surface {
            if let Some(shapes) = glass.filter(|g| !g.is_empty()) {
                self.outline.set_shapes(shapes, ppp);
            }
        }
        // 不可靠的透明合成路径始终按真实轮廓裁剪，避免圆角外侧和透明画布留下黑底。
        // 上游的「分层窗口 + owner alpha=1/255」在 D3D12 交换链上挡不住黑底：一旦这里退回矩形，
        // 收起/展开态的圆角外就是两块黑角，展开过程中还会露出整块黑底（用户截图实证）。
        // 上层另有一张带真实 alpha 的显示窗口负责抗锯齿，硬裁只作用于 owner 的交换链，不会吃掉柔边。
        // DirectComposition 已经有逐像素 alpha，不能再套 SetWindowRgn 硬裁：
        // 窗口区域是二值裁剪，会把非液态皮肤的圆角和文字边缘切出锯齿。
        // D3D11+DComp 走逐像素 alpha；旧 wgpu 时代的 SetWindowRgn 二值硬裁已整体停用。
        let outline_clip = false;
        match glass.filter(|_| outline_clip) {
            Some(shapes) => {
                let key = glass_key(shapes, ppp);
                if self.glass.as_ref() != Some(&key) {
                    unsafe {
                        if let Some(rgn) = glass_region(&key) {
                            if SetWindowRgn(self.hwnd, rgn, true) != 0 {
                                self.glass = Some(key);
                                // 回到矩形区域时必须重新设置。
                                self.region = (i32::MIN, 0, 0, 0);
                                // 区域变化后立刻让 DWM 重新合成，避免旧像素残留成「白色的岛」。
                                let _ = windows::Win32::Graphics::Dwm::DwmFlush();
                            } else {
                                let _ = DeleteObject(rgn);
                            }
                        }
                    }
                }
            }
            None if self.region != r || self.glass.is_some() => unsafe {
                let rgn = CreateRectRgn(r.0, r.1, r.2, r.3);
                if SetWindowRgn(self.hwnd, rgn, true) != 0 {
                    self.region = r;
                    self.glass = None;
                    let _ = windows::Win32::Graphics::Dwm::DwmFlush();
                } else {
                    let _ = DeleteObject(rgn);
                }
            },
            None => {}
        }
        let raise = expanded && !self.expanded;
        unsafe { apply_style(self.hwnd, editing, raise) };
        let hold = CLICK_THROUGH_HOLD.get();
        let keep_layered = matches!(self.layering, Layering::Active(_));
        if hold.hwnd == self.hwnd {
            CLICK_THROUGH_HOLD.set(ClickThroughHold { passive: is_passive, ..hold });
            if hold.active && self.blur {
                if let Some(backdrop) = &mut self.backdrop { backdrop.hide(); }
                self.blur = false;
            }
        }
        unsafe { set_mouse_passthrough_style(self.hwnd, is_passive || hold.hwnd == self.hwnd && hold.active, keep_layered); }
        if let Layering::Active(layered) = &mut self.layering {
            layered.sync(self.hwnd, raise);
        }
        self.expanded = expanded;
    }
}

fn set_island_hotkey(hwnd: HWND, shortcut: Option<crate::model::WechatWakeShortcut>) -> bool {
    use crate::model::KeyCombination;
    let previous = ISLAND_HOTKEY.get().filter(|(owner, _, _)| *owner == hwnd);
    if previous.map(|(_, _, key)| key) == shortcut { return true; }
    let next = shortcut.map(|shortcut| {
        let [first, second] = ISLAND_HOTKEY_IDS;
        let id = if previous.is_some_and(|(_, id, _)| id == first) { second } else { first };
        (hwnd, id, shortcut)
    });
    if let Some((_, id, key)) = next {
        let modifiers = HOT_KEY_MODIFIERS(u32::from(key.modifiers)) | MOD_NOREPEAT;
        if unsafe { RegisterHotKey(hwnd, id, modifiers, u32::from(key.key)) }.is_err() { return false; }
    }
    if let Some((_, id, _)) = previous {
        if unsafe { UnregisterHotKey(hwnd, id) }.is_err() {
            if let Some((_, id, _)) = next { let _ = unsafe { UnregisterHotKey(hwnd, id) }; }
            return false;
        }
    }
    ISLAND_HOTKEY.set(next);
    ISLAND_HOTKEY_PRESSED.set(false);
    true
}

impl Drop for Window {
    fn drop(&mut self) {
        set_island_hotkey(self.hwnd, None);
        unsafe {
            let _ = RemoveWindowSubclass(self.hwnd, Some(subclass), SUBCLASS_ID);
            if !self.hook.is_invalid() {
                let _ = UnhookWinEvent(self.hook);
                FG_CONTEXT.set(None);
            }
            if CLICK_THROUGH_HOLD.get().hwnd == self.hwnd {
                CLICK_THROUGH_HOLD.set(ClickThroughHold::default());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    static NATIVE_STATE_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn mouse_passthrough_style_adds_layered_transparent_and_restores() {
        let _windows = crate::test_locks::native_windows();
        let _guard = NATIVE_STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                windows::core::w!("BUTTON"), windows::core::w!(""), WS_POPUP | WS_VISIBLE,
                80, 80, 80, 32, None, None, None, None,
            ).unwrap();
            set_mouse_passthrough_style(hwnd, true, false);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            assert_ne!(ex & WS_EX_TRANSPARENT.0 as isize, 0, "穿透需要 WS_EX_TRANSPARENT");
            assert_ne!(ex & WS_EX_LAYERED.0 as isize, 0, "跨进程穿透需要 WS_EX_LAYERED");
            set_mouse_passthrough_style(hwnd, false, false);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            assert_eq!(ex & WS_EX_TRANSPARENT.0 as isize, 0, "松开后恢复透明位");
            assert_eq!(ex & WS_EX_LAYERED.0 as isize, 0, "非分层显示恢复时移除分层位");

            // 分层显示（owner alpha=1）时穿透必须保留分层位与 alpha，否则画面消失。
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
            SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), crate::layered::OWNER_ALPHA, LWA_ALPHA).unwrap();
            set_mouse_passthrough_style(hwnd, true, true);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            assert_ne!(ex & WS_EX_TRANSPARENT.0 as isize, 0);
            assert_ne!(ex & WS_EX_LAYERED.0 as isize, 0);
            set_mouse_passthrough_style(hwnd, false, true);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            assert_eq!(ex & WS_EX_TRANSPARENT.0 as isize, 0);
            assert_ne!(ex & WS_EX_LAYERED.0 as isize, 0, "分层显示的分层位要保留");
            let _ = DestroyWindow(hwnd);
        }
    }

    #[test]
    fn hold_click_through_uses_configured_key_and_keeps_other_alt_key_held() {
        let key = crate::model::MousePassthroughKey::default();
        let left = VK_LMENU.0;
        let right = VK_RMENU.0;
        assert_eq!(held_after_key_event(key, left.into(), true, |_| false), Some(true));
        assert_eq!(held_after_key_event(key, right.into(), false, |key| key == left), Some(true));
        assert_eq!(held_after_key_event(key, left.into(), false, |key| key == left), Some(false));
        assert_eq!(held_after_key_event(key, u32::from(b'A'), true, |_| true), None);
    }

    #[test]
    fn dcomp_keeps_rect_window_region_even_with_legacy_opaque_flag() {let _windows=crate::test_locks::native_windows();
        let _guard = NATIVE_STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use windows::Win32::Graphics::Gdi::{GetWindowRgn, PtInRegion};
        for (backend, vendor, renderer) in [
            (Some(Backend::Dx12), "", ""),
            (Some(Backend::Vulkan), "", ""),
            (None, "ATI Technologies Inc.", "AMD Radeon RX 6750 GRE 12GB"),
            (None, "Advanced Micro Devices, Inc.", "Radeon RX 7900 XT"),
        ] {
            for blur_unavailable in [true, false] {
                for ppp in [1.0, 1.25, 1.5, 2.0] {
                    unsafe {
                        let px = |v: f32| (v * ppp).round() as i32;
                        let hwnd = CreateWindowExW(
                            WS_EX_TOOLWINDOW,
                            windows::core::w!("STATIC"),
                            windows::core::w!(""),
                            WS_POPUP,
                            -10000,
                            -10000,
                            px(400.0),
                            px(200.0),
                            None,
                            None,
                            None,
                            None,
                        )
                        .unwrap();
                        let saved = hit().lock().unwrap_or_else(|e| e.into_inner()).clone();
                        {
                            let mut native = Window {
                                hwnd,
                                layering: Layering::Pending,
                                region: (0, 0, 0, 0),
                                expanded: false,
                                hook: HWINEVENTHOOK::default(),
                                browser_state: (None, PollClock::now()),
                                drag_capture: DragCapture::default(),
                                glass: None,
                                backdrop: None,
                                blur: false,
                                blur_unavailable,
                                opaque_surface: surface_needs_outline_clip(
                                    backend, vendor, renderer,
                                ),
                                outline: ShapeAlpha::default(),
                                passive: Arc::new(AtomicBool::new(false)),
                                strip: Arc::new(Mutex::new(None)),
                            };
                            let shapes = [crate::app::GlassShape::Round(
                                eframe::egui::Rect::from_min_max(
                                    eframe::egui::pos2(80.0, 60.0),
                                    eframe::egui::pos2(320.0, 160.0),
                                ),
                                25.0,
                            )];
                            native.update(
                                (0.0, 0.0, 400.0, 200.0),
                                (80.0, 60.0, 240.0, 100.0),
                                None,
                                None,
                                None,
                                Some(&shapes),
                                ppp,
                                false,
                                false,
                            );
                            let region = CreateRectRgn(0, 0, 0, 0);
                            GetWindowRgn(hwnd, region);
                            assert!(PtInRegion(region, px(200.0), px(100.0)).as_bool());
                            assert!(
                                PtInRegion(region, px(10.0), px(10.0)).as_bool(),
                                "DComp 路径不再二值硬裁：{backend:?} / {vendor} / {renderer}"
                            );
                            assert!(
                                PtInRegion(region, px(81.0), px(61.0)).as_bool(),
                                "圆角柔边由交换链 alpha 负责"
                            );
                            assert!(!native.blur);
                            assert!(
                                native.backdrop.is_none(),
                                "轮廓兼容模式不能再启用独立模糊底板"
                            );
                            native.update(
                                (0.0, 0.0, 0.0, 0.0),
                                (0.0, 0.0, 0.0, 0.0),
                                None,
                                None,
                                None,
                                None,
                                ppp,
                                false,
                                false,
                            );
                            GetWindowRgn(hwnd, region);
                            assert!(
                                !PtInRegion(region, px(200.0), px(100.0)).as_bool(),
                                "隐藏时不能留下上一帧轮廓"
                            );
                            let _ = DeleteObject(region);
                        }
                        *hit().lock().unwrap_or_else(|e| e.into_inner()) = saved;
                        let _ = DestroyWindow(hwnd);
                    }
                }
            }
        }
    }

    /// D3D11+DComp 不走分层读回窗口；owner 用矩形窗口区域 + 逐像素 alpha。
    #[test]
    fn dcomp_ignores_legacy_outline_clip_without_layered_window() {let _windows=crate::test_locks::native_windows();
        use crate::app::GlassShape;
        use eframe::egui::{pos2, Rect};
        use windows::Win32::Graphics::Gdi::{
            CreateRectRgn, DeleteObject, GetWindowRgn, PtInRegion,
        };
        unsafe {
            let (w, h) = (400usize, 200usize);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                windows::core::w!("BUTTON"),
                windows::core::w!(""),
                WS_POPUP | WS_VISIBLE,
                -10000,
                -10000,
                w as i32,
                h as i32,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let saved = hit().lock().unwrap_or_else(|e| e.into_inner()).clone();
            {
                let mut native = Window {
                    hwnd,
                    layering: Layering::Pending,
                    region: (0, 0, 0, 0),
                    expanded: false,
                    hook: HWINEVENTHOOK::default(),
                    browser_state: (None, PollClock::now()),
                    drag_capture: DragCapture::default(),
                    glass: None,
                    backdrop: None,
                    blur: false,
                    blur_unavailable: false,
                    opaque_surface: true,
                    outline: ShapeAlpha::default(),
                    passive: Arc::new(AtomicBool::new(false)),
                    strip: Arc::new(Mutex::new(None)),
                };
                let island = crate::shape::outline(
                    Rect::from_min_max(pos2(80.0, 0.0), pos2(320.0, 60.0)),
                    12.0,
                    10.0,
                    20.0,
                );
                let shapes = [GlassShape::Outline(island)];
                let opaque = [0u8, 0, 0, 255].repeat(w * h);
                native.update(
                    (0.0, 0.0, w as f32, h as f32),
                    (80.0, 0.0, 240.0, 60.0),
                    None,
                    None,
                    None,
                    Some(&shapes),
                    1.0,
                    false,
                    false,
                );
                assert!(!native.wants_frames(), "D3D11+DComp 下不走分层读回");
                assert!(!native.present_frame([w, h], &opaque), "分层读回已停用");
                assert!(matches!(native.layering, Layering::Pending));
                let region = CreateRectRgn(0, 0, 0, 0);
                if GetWindowRgn(hwnd, region).0 != 0 {
                    assert!(
                        PtInRegion(region, 10, 150).as_bool(),
                        "DComp 逐像素 alpha 下窗口区域保持矩形"
                    );
                    assert!(PtInRegion(region, 200, 30).as_bool(), "岛体内部仍可命中");
                }
                let _ = DeleteObject(region);
                assert!(
                    !native.blur && native.backdrop.is_none(),
                    "兼容后端不能启用独立模糊底板：它比岛体大一圈，会在胶囊外多出一层"
                );
            }
            *hit().lock().unwrap_or_else(|e| e.into_inner()) = saved;
            let _ = DestroyWindow(hwnd);
        }
    }

    #[test]
    fn outline_clip_preserves_other_opengl_drivers_and_recognizes_amd_variants() {
        for (vendor, renderer) in [
            ("NVIDIA Corporation", "NVIDIA GeForce RTX 4060"),
            ("Intel", "Intel(R) UHD Graphics"),
            ("Mesa", "llvmpipe (LLVM 20.1.1, 256 bits)"),
            ("Microsoft Corporation", "GDI Generic"),
        ] {
            assert!(
                !surface_needs_outline_clip(None, vendor, renderer),
                "正常驱动不能被错误识别为 AMD：{vendor}"
            );
        }
        for (vendor, renderer) in [
            ("AMD", "Radeon RX 6750 GRE"),
            ("ati technologies inc.", "Radeon"),
            ("Mesa", "AMD Radeon RX 6800 (radeonsi)"),
            ("Mesa", "Radeon RX 6750 GRE (radeonsi)"),
        ] {
            assert!(
                surface_needs_outline_clip(None, vendor, renderer),
                "需要识别 AMD 厂商与渲染器：{vendor} / {renderer}"
            );
        }
    }

    #[test]
    fn glass_region_follows_the_island_outline_instead_of_its_bounding_box() {
        use crate::app::GlassShape;
        use eframe::egui::{pos2, Rect};
        use windows::Win32::Graphics::Gdi::PtInRegion;
        let outline = crate::shape::outline(
            Rect::from_min_max(pos2(100.0, 0.0), pos2(300.0, 60.0)),
            5.0,
            8.0,
            20.0,
        );
        let shapes = [
            GlassShape::Outline(outline),
            GlassShape::Round(
                Rect::from_min_max(pos2(320.0, 0.0), pos2(360.0, 30.0)),
                10.0,
            ),
        ];
        let key = glass_key(&shapes, 1.5);
        assert_eq!(
            key,
            glass_key(&shapes, 1.5),
            "同一帧轮廓的键必须稳定，避免每帧重设区域"
        );
        assert_ne!(key, glass_key(&shapes, 1.25));
        unsafe {
            let rgn = glass_region(&key).expect("轮廓应能生成区域");
            assert!(PtInRegion(rgn, 300, 45).as_bool(), "岛体中央在区域内");
            assert!(
                !PtInRegion(rgn, 152, 88).as_bool(),
                "底部圆角外侧不能出现模糊"
            );
            assert!(
                PtInRegion(rgn, 510, 20).as_bool(),
                "通知详情等圆角块也在区域内"
            );
            assert!(!PtInRegion(rgn, 470, 20).as_bool(), "两块之间保持透明");
            let _ = DeleteObject(rgn);
        }
    }

    #[test]
    fn drag_capture_ignores_clicks_and_pointer_jitter() {
        let mut capture = DragCapture::default();
        let zone = Some((110, 0, 530, 120));
        assert!(
            !capture.update(true, Some((300, 60)), zone, (4, 4)),
            "感应区内按下不能直接扩大窗口"
        );
        assert!(
            !capture.update(true, Some((302, 61)), zone, (4, 4)),
            "点击时的小幅抖动不算拖动"
        );
        assert!(!capture.update(false, Some((302, 61)), zone, (4, 4)));
    }

    #[test]
    fn drag_capture_ignores_repeated_clicks_below_the_island_without_an_observed_release() {
        // 极简模式一秒才画一帧：两次点击之间可能没有一帧看到松开。
        let mut capture = DragCapture::default();
        let zone = Some((110, 0, 530, 120));
        assert!(!capture.update(true, Some((200, 60)), zone, (4, 4)));
        assert!(
            !capture.update(true, Some((380, 60)), zone, (4, 4)),
            "在岛下方连续点击不同标签不能被当成拖文件"
        );
        assert!(
            !capture.update(true, Some((300, 30)), zone, (4, 4)),
            "在感应区内拖动标签或选文字也不能扩大窗口"
        );
    }

    #[test]
    fn drag_capture_requires_movement_and_entry_and_resets_after_release() {
        let mut capture = DragCapture::default();
        let zone = Some((110, 0, 530, 120));
        assert!(!capture.update(true, Some((700, 400)), zone, (4, 4)));
        assert!(
            !capture.update(true, Some((650, 300)), zone, (4, 4)),
            "远处拖动不能改变岛的区域"
        );
        assert!(
            capture.update(true, Some((300, 60)), zone, (4, 4)),
            "拖到感应区后允许接收文件"
        );
        assert!(
            !capture.update(true, Some((700, 400)), zone, (4, 4)),
            "离开感应区应恢复区域"
        );
        assert!(capture.update(true, Some((300, 60)), zone, (4, 4)));
        assert!(!capture.update(false, Some((300, 60)), zone, (4, 4)));
        assert!(
            !capture.update(true, Some((300, 60)), zone, (4, 4)),
            "下一次点击不能沿用上次拖动状态"
        );
        assert!(!capture.update(true, None, zone, (4, 4)));
        assert!(!capture.update(true, Some((300, 60)), None, (4, 4)));
    }

    #[test]
    fn top_bar_mode_restores_z_order_without_raising_over_unrelated_windows() {let _windows=crate::test_locks::native_windows();
        let _guard = NATIVE_STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        struct TestWindow(HWND);
        impl Drop for TestWindow {
            fn drop(&mut self) {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        unsafe fn above(first: HWND, second: HWND) -> bool {
            let mut current = first;
            while let Ok(next) = GetWindow(current, GW_HWNDNEXT) {
                if next == second {
                    return true;
                }
                current = next;
            }
            false
        }
        unsafe {
            let bounds = crate::display_layout::Bounds {
                left: -10480,
                top: -10000,
                right: -8560,
                bottom: -8920,
            };
            let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            let create = || {
                TestWindow(
                    CreateWindowExW(
                        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                        windows::core::w!("STATIC"),
                        windows::core::w!(""),
                        WS_POPUP | WS_VISIBLE,
                        -10000,
                        -10000,
                        416,
                        140,
                        None,
                        None,
                        None,
                        None,
                    )
                    .unwrap(),
                )
            };
            for layered in [false, true] {
                let island = create();
                let cover = create();
                let mut native = Window {
                    hwnd: island.0,
                    layering: Layering::Pending,
                    region: (0, 0, 0, 0),
                    expanded: false,
                    hook: HWINEVENTHOOK::default(),
                    browser_state: (None, PollClock::now()),
                    drag_capture: DragCapture::default(),
                    glass: None,
                    backdrop: None,
                    blur: false,
                    blur_unavailable: false,
                    opaque_surface: false,
                    outline: ShapeAlpha::default(),
                    passive: Arc::new(AtomicBool::new(false)),
                    strip: Arc::new(Mutex::new(None)),
                };
                if layered {
                    let mut display = crate::layered::Layered::new().unwrap();
                    display
                        .present(island.0, [416, 140], &vec![0; 416 * 140 * 4])
                        .unwrap();
                    native.layering = Layering::Active(display);
                }
                let display = match &native.layering {
                    Layering::Active(layered) => layered.display(),
                    _ => island.0,
                };
                let foreground = GetForegroundWindow();
                SetWindowPos(
                    cover.0,
                    HWND_TOPMOST,
                    bounds.left,
                    bounds.top,
                    1920,
                    32,
                    flags,
                )
                .unwrap();
                assert!(
                    top_bar_above(display, bounds, None),
                    "复现顶栏遮挡，兼容渲染={layered}"
                );
                native.keep_above_top_bar(bounds, None);
                assert!(
                    !top_bar_above(display, bounds, None),
                    "收起时也应恢复实际层级，兼容渲染={layered}"
                );
                assert_eq!(GetForegroundWindow(), foreground, "置顶不能抢走输入焦点");
                for (x, y, w, h) in [
                    (-10000, -10000, 400, 140),
                    (-10480, -10000, 1920, 300),
                    (-10480, -10000, 1920, 1080),
                    (-10480, -9600, 1920, 32),
                    (-12400, -10000, 1920, 32),
                ] {
                    SetWindowPos(cover.0, HWND_TOPMOST, x, y, w, h, flags).unwrap();
                    assert!(
                        !top_bar_above(display, bounds, None),
                        "普通弹窗、全屏窗口和其他屏幕不触发顶栏适配"
                    );
                    native.keep_above_top_bar(bounds, None);
                    assert!(above(cover.0, display), "不应越过无关弹窗争抢置顶");
                }
                SetWindowPos(
                    cover.0,
                    HWND_TOPMOST,
                    bounds.left,
                    bounds.top,
                    1920,
                    32,
                    flags,
                )
                .unwrap();
                let _ = ShowWindow(cover.0, SW_HIDE);
                assert!(!top_bar_above(display, bounds, None), "隐藏的顶栏不触发抬高");
            }
        }
    }

    #[test]
    fn expanding_raises_the_island_without_activating_it() {let _windows=crate::test_locks::native_windows();
        let _guard = NATIVE_STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        struct TestWindow(HWND);
        impl Drop for TestWindow {
            fn drop(&mut self) {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        unsafe fn above(first: HWND, second: HWND) -> bool {
            let mut current = first;
            while let Ok(next) = GetWindow(current, GW_HWNDNEXT) {
                if next == second {
                    return true;
                }
                current = next;
            }
            false
        }
        unsafe {
            // 窗口在屏幕外可见，才能验证实际桌面层级；不激活，也不遮挡用户桌面。
            let create = || {
                TestWindow(
                    CreateWindowExW(
                        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                        windows::core::w!("STATIC"),
                        windows::core::w!(""),
                        WS_POPUP | WS_VISIBLE,
                        -10000,
                        -10000,
                        416,
                        140,
                        None,
                        None,
                        None,
                        None,
                    )
                    .unwrap(),
                )
            };
            let island = create();
            let cover = create();
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            apply_style(island.0, false, false);
            SetWindowPos(cover.0, HWND_TOPMOST, 0, 0, 0, 0, flags).unwrap();
            assert!(above(cover.0, island.0), "先复现其他窗口盖住岛体");
            let foreground = GetForegroundWindow();
            let saved = hit().lock().unwrap_or_else(|e| e.into_inner()).clone();
            let mut native = Window {
                hwnd: island.0,
                layering: Layering::Pending,
                region: (0, 0, 0, 0),
                expanded: false,
                hook: HWINEVENTHOOK::default(),
                browser_state: (None, PollClock::now()),
                drag_capture: DragCapture::default(),
                glass: None,
                backdrop: None,
                blur: false,
                blur_unavailable: false,
                opaque_surface: false,
                outline: ShapeAlpha::default(),
                passive: Arc::new(AtomicBool::new(false)),
                strip: Arc::new(Mutex::new(None)),
            };
            let update = |native: &mut Window, expanded| {
                native.update(
                    (0.0, 0.0, 416.0, 140.0),
                    (0.0, 0.0, 416.0, 140.0),
                    None,
                    None,
                    None,
                    None,
                    1.0,
                    false,
                    expanded,
                )
            };
            update(&mut native, true);
            assert!(
                above(island.0, cover.0),
                "展开时必须重新抬高实际窗口层级，不能只检查置顶标记"
            );
            assert_eq!(
                GetForegroundWindow(),
                foreground,
                "悬停展开不能抢走当前应用的输入焦点"
            );
            SetWindowPos(cover.0, HWND_TOPMOST, 0, 0, 0, 0, flags).unwrap();
            update(&mut native, true);
            assert!(above(cover.0, island.0), "展开后不能每帧与其他弹窗争抢层级");
            update(&mut native, false);
            assert!(above(cover.0, island.0), "收起时不抬高层级");
            // 模拟只剩置顶标记、实际顺序落在普通窗口后面的情况。
            SetWindowPos(island.0, HWND_NOTOPMOST, 0, 0, 0, 0, flags).unwrap();
            SetWindowPos(cover.0, HWND_NOTOPMOST, 0, 0, 0, 0, flags).unwrap();
            SetWindowLongPtrW(
                island.0,
                GWL_EXSTYLE,
                GetWindowLongPtrW(island.0, GWL_EXSTYLE) | WS_EX_TOPMOST.0 as isize,
            );
            assert!(above(cover.0, island.0));
            update(&mut native, true);
            assert!(above(island.0, cover.0), "再次展开也必须恢复实际置顶顺序");
            assert_eq!(GetForegroundWindow(), foreground);
            *hit().lock().unwrap_or_else(|e| e.into_inner()) = saved;
        }
    }

    #[test]
    fn file_drag_expands_region_only_when_capture_is_active() {
        let island = (230, 0, 410, 42);
        let zone = (110, 0, 530, 120);
        assert_eq!(
            file_drag_region(island, Some(zone), false),
            island,
            "普通悬停不扩大原生区域"
        );
        assert_eq!(
            file_drag_region(island, Some(zone), true),
            zone,
            "拖入感应区应覆盖岛下方"
        );
        assert_eq!(
            file_drag_region(island, None, true),
            island,
            "关闭置物架或隐藏岛时不接收外围拖放"
        );
        let expanded = (64, 0, 576, 220);
        assert_eq!(
            file_drag_region(expanded, Some(zone), true),
            expanded,
            "展开后的文件区不应被感应区裁掉"
        );
    }

    #[test]
    fn file_capture_below_the_island_still_returns_click_through() {let _windows=crate::test_locks::native_windows();
        let _guard = NATIVE_STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let saved = std::mem::replace(
                &mut *hit().lock().unwrap_or_else(|e| e.into_inner()),
                vec![(230, 0, 410, 42)],
            );
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE,
                windows::core::w!("STATIC"),
                windows::core::w!(""),
                WS_POPUP,
                0,
                0,
                640,
                270,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, 0).unwrap();
            let region = file_drag_region((230, 0, 410, 42), Some((110, 0, 530, 120)), true);
            let rgn = CreateRectRgn(region.0, region.1, region.2, region.3);
            assert_ne!(SetWindowRgn(hwnd, rgn, false), 0);
            let mut rect = RECT::default();
            GetWindowRect(hwnd, &mut rect).unwrap();
            let point = |x: i32, y: i32| {
                LPARAM((((rect.top + y) as u32) << 16 | ((rect.left + x) as u16 as u32)) as isize)
            };
            assert_eq!(
                SendMessageW(hwnd, WM_NCHITTEST, WPARAM(0), point(500, 80)).0,
                HTTRANSPARENT as isize,
                "感应区中的普通点击仍须穿透"
            );
            assert_eq!(
                SendMessageW(hwnd, WM_NCHITTEST, WPARAM(0), point(320, 15)).0,
                HTCLIENT as isize,
                "岛体本身仍可交互"
            );
            let _ = DestroyWindow(hwnd);
            *hit().lock().unwrap_or_else(|e| e.into_inner()) = saved;
        }
    }

    #[test]
    fn right_notice_keeps_empty_space_below_the_main_bar_click_through() {
        let _guard = NATIVE_STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let saved = std::mem::replace(
            &mut *hit().lock().unwrap_or_else(|e| e.into_inner()),
            vec![(100, 0, 400, 30), (372, 0, 760, 96)],
        );
        assert!(inside_hit(600, 70));
        assert!(inside_hit(200, 15));
        assert!(!inside_hit(200, 70));
        *hit().lock().unwrap_or_else(|e| e.into_inner()) = saved;
    }

    #[test]
    fn activation_keeps_focus_messages_but_suppresses_nonclient_paint() {let _windows=crate::test_locks::native_windows();
        #[derive(Default)]
        struct Capture {
            activation: Vec<(usize, isize)>,
            paint: u32,
        }
        unsafe extern "system" fn observe(
            hwnd: HWND,
            msg: u32,
            wp: WPARAM,
            lp: LPARAM,
            _id: usize,
            data: usize,
        ) -> LRESULT {
            let capture = &mut *(data as *mut Capture);
            if msg == WM_NCACTIVATE {
                capture.activation.push((wp.0, lp.0));
            }
            if msg == WM_NCPAINT {
                capture.paint += 1;
                return LRESULT(0);
            }
            DefSubclassProc(hwnd, msg, wp, lp)
        }
        unsafe {
            let mut capture = Capture::default();
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE,
                windows::core::w!("STATIC"),
                windows::core::w!(""),
                WS_POPUP,
                0,
                0,
                100,
                50,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            SetWindowSubclass(
                hwnd,
                Some(observe),
                SUBCLASS_ID + 2,
                &mut capture as *mut Capture as usize,
            )
            .unwrap();
            SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, 0).unwrap();
            for active in [1, 0] {
                let result = SendMessageW(hwnd, WM_NCACTIVATE, WPARAM(active), LPARAM(0));
                if active == 0 {
                    assert_ne!(result.0, 0, "仍须允许切换到其他窗口");
                }
            }
            SendMessageW(hwnd, WM_NCPAINT, WPARAM(1), LPARAM(0));
            let _ = DestroyWindow(hwnd);
            assert_eq!(
                capture.activation,
                [(1, -1), (0, -1)],
                "仍需通知窗口框架焦点变化，同时阻止系统重画顶边"
            );
            assert_eq!(capture.paint, 0, "透明岛体不能交给系统绘制非客户区");
        }
    }

    #[test]
    fn editing_mode_does_not_recalculate_the_native_window_frame() {let _windows=crate::test_locks::native_windows();
        unsafe extern "system" fn count_frame(
            hwnd: HWND,
            msg: u32,
            wp: WPARAM,
            lp: LPARAM,
            _id: usize,
            data: usize,
        ) -> LRESULT {
            if msg == WM_NCCALCSIZE {
                *(data as *mut u32) += 1;
            }
            DefSubclassProc(hwnd, msg, wp, lp)
        }
        struct TestWindow(HWND);
        impl Drop for TestWindow {
            fn drop(&mut self) {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        unsafe {
            let mut count = 0u32;
            // 与实际岛体一样，从已置顶窗口验证输入状态切换。
            let window = TestWindow(
                CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                    windows::core::w!("STATIC"),
                    windows::core::w!(""),
                    WS_POPUP,
                    0,
                    0,
                    100,
                    50,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap(),
            );
            SetWindowSubclass(
                window.0,
                Some(count_frame),
                SUBCLASS_ID + 1,
                &mut count as *mut u32 as usize,
            )
            .unwrap();
            apply_style(window.0, false, false);
            count = 0;
            for editing in [true, false, true, false] {
                apply_style(window.0, editing, false);
            }
            apply_style(window.0, false, true);
            assert_eq!(
                count, 0,
                "添加和退出输入时不应触发原生边框重算，避免顶端白条闪现"
            );
            assert_ne!(
                GetWindowLongPtrW(window.0, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize,
                0,
                "仍应保持岛体置顶"
            );
        }
    }

    #[test]
    fn mouse_click_keeps_overlay_inactive_except_when_editing() {let _windows=crate::test_locks::native_windows();
        struct TestWindow(HWND);
        impl Drop for TestWindow {
            fn drop(&mut self) {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        unsafe {
            let window = TestWindow(
                CreateWindowExW(
                    WS_EX_NOACTIVATE,
                    windows::core::w!("STATIC"),
                    windows::core::w!(""),
                    WS_POPUP,
                    0,
                    0,
                    100,
                    50,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap(),
            );
            SetWindowSubclass(window.0, Some(subclass), SUBCLASS_ID, 0).unwrap();
            let click = LPARAM(((WM_LBUTTONDOWN << 16) | HTCLIENT) as isize);
            assert_eq!(
                SendMessageW(window.0, WM_MOUSEACTIVATE, WPARAM(0), click).0,
                MA_NOACTIVATE as isize
            );
            let style = GetWindowLongPtrW(window.0, GWL_EXSTYLE);
            SetWindowLongPtrW(
                window.0,
                GWL_EXSTYLE,
                style & !(WS_EX_NOACTIVATE.0 as isize),
            );
            assert_eq!(
                SendMessageW(window.0, WM_MOUSEACTIVATE, WPARAM(0), click).0,
                MA_ACTIVATE as isize
            );
        }
    }
}
