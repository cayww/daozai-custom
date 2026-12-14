#![cfg_attr(windows, windows_subsystem = "windows")]
//! Windows 外壳：无边框透明窗口 + 托盘 + 系统数据，界面全部交给 `daozai::app::App`。

use eframe::egui::{self, Color32, Pos2};
use daozai::app::{self, App, Cmd, Env, Options};
use daozai::smtc;
#[cfg(windows)]
use daozai::messenger::{self,OpenError,TaskbarEvent};
use daozai::poll_clock::PollClock;
use std::time::{Duration, Instant};

#[path="features/diagnostics.rs"]
mod diagnostics;
#[cfg(windows)]
#[path="shell/winit_runner.rs"]
mod winit_runner;

struct Shell {
    app: App,
    #[cfg(windows)]
    mcp: daozai::mcp::Host,
    t0: Instant,
    /// 岛所在屏幕的交互动效帧间隔（跟随显示器刷新率）。
    interaction_interval: Duration,
    #[cfg(windows)]
    frame_at: Instant,
    /// 兼容渲染上一次请求读回画面的时刻（无输入的持续动画按约 30 帧/秒读回）。
    #[cfg(windows)]
    readback_at: Option<Instant>,
    /// egui 0.37 截图改为一次性回调：跨帧接住兼容渲染的读回结果。
    #[cfg(windows)]
    compat_shot: std::sync::Arc<std::sync::Mutex<Option<std::sync::Arc<egui::ColorImage>>>>,
    media: smtc::Shared,
    seek_rx: Option<(&'static str,std::sync::mpsc::Receiver<bool>)>,
    media_control:Option<smtc::ControlWorker>,
    music_volume_rx:Option<(String,std::sync::mpsc::Receiver<bool>)>,
    _resource_monitor:Option<daozai::resources::Monitor>,
    resource_at:PollClock,
    guard_notified:bool,
    media_enabled: smtc::Poller,
    /// 刚点过播放控制或音量时，短时间内按最快频率采样，让按钮状态及时回显。
    media_fast_until: Option<Instant>,
    placed: bool,
    /// 上次定位使用的屏幕范围；屏幕或停靠变化（含跨屏拖动）时立即重新定位。
    placed_bounds: Option<daozai::display_layout::Bounds>,
    placement_at: PollClock,
    placement_scale: f32,
    /// 上次定位时的目标屏幕、水平位置与 OLED 像素偏移；变化后立即重新定位，不等下一次轮询。
    placement_key: (String, i32, daozai::model::Dock, bool, (i32, i32)),
    /// OLED 像素偏移当前实际使用的位移；展开、拖拽、隐藏时保持不变。
    #[cfg(windows)]
    oled_shift: (i32, i32),
    win_x: f32,
    sys: (Option<u8>, bool, PollClock),
    #[cfg(windows)]
    system_state: daozai::system::Snapshot,
    #[cfg(windows)]
    system_ready: bool,
    #[cfg(windows)]
    system_rx: std::sync::mpsc::Receiver<daozai::system::Observation>,
    fullscreen: Option<daozai::display_layout::Bounds>,
    input_state:daozai::input::Monitor,
    // RAII 句柄：不能删。Shortcuts 的 Drop 负责卸载 WH_KEYBOARD_LL 钩子，
    // 钩子维护 SWITCH_AT，供采样线程判断切换窗口。字段本身不再被读取，
    // 但句柄必须活到 Shell 结束，否则钩子泄漏。
    #[cfg(windows)]
    #[allow(dead_code)]
    input_keys:Option<daozai::input::Shortcuts>,
    #[cfg(windows)]
    incoming: Option<daozai::system::Notifications>,
    #[cfg(windows)]
    messengers:messenger::Runtime,
    #[cfg(windows)]
    unread_at:PollClock,
    #[cfg(windows)]
    opening_messenger:Option<(app::Unread,Instant)>,
    /// 后台线程正在唤起消息客户端。
    #[cfg(windows)]
    tray_opening:Option<(app::Unread,std::sync::mpsc::Receiver<Result<messenger::Target,OpenError>>)>,
    #[cfg(windows)]
    hidden: bool,
    /// 毛玻璃皮肤的背景亮度采样（仅毛玻璃皮肤运行）。
    #[cfg(windows)]
    backdrop: Option<daozai::backdrop::Sampler>,
    #[cfg(windows)]
    native: Option<daozai::native::Window>,
    #[cfg(windows)]
    tray: Option<daozai::tray::Tray>,
    #[cfg(windows)]
    autostart: daozai::model::AutostartState,
    /// v0.5.4：蓝牙音频设备（后台线程推送）与音量回声的静默窗口。
    #[cfg(windows)]
    bt_rx: Option<daozai::bt::Service>,
    /// 2.4G 接收器插件数据源（兼容包启用时由后台线程推送）。
    #[cfg(windows)]
    receiver_rx: Option<daozai::bt::Service>,
    #[cfg(windows)]
    receivers: Vec<daozai::bt::Device>,
    bt: Vec<daozai::bt::Device>,
    bt_ready: bool,
    volume_quiet: PollClock,
    /// v0.5.5：邮件收信服务（工作线程），以及上次同步给它的账号/开关快照。
    /// 邮箱模块开启时才存在；关闭后收信与整理线程随之退出。
    mail: Option<daozai::mail::Service>,
    mail_sig: Option<(bool, u32, Vec<daozai::mail::Account>)>,
    /// v0.5.6：日程（CalDAV）服务与上次下发的配置。
    /// 日程模块开启时才存在。
    cal: Option<daozai::calendar::Service>,
    cal_sig: Option<(Vec<daozai::calendar::Config>, bool)>,
    /// 待办同步独立服务：与日程互不阻塞，按专用/复用账号与自动同步开关配置。
    task_cal: Option<daozai::calendar::Service>,
    task_cal_sig: Option<(Vec<daozai::calendar::Config>, bool, bool)>,
    /// 置物架模块开启且记录剪贴板时才监听系统剪贴板。
    clipboard_watch: Option<daozai::clipboard::Watcher>,
    quota: daozai::quota::Service,
    quota_sig: Option<(bool,Vec<daozai::quota::Account>)>,
    quota_at: PollClock,
}

const MODULE_OFF:&str="该功能已在「页面管理」中关闭";

impl Shell {
    /// 按模块开关启停后台服务：关闭的模块不保留任何线程，重新开启时从头对齐配置。
    fn reconcile_modules(&mut self,ctx:&egui::Context){
        let mail_on=self.app.module_on(app::MAIL_PAGE);
        if mail_on!=self.mail.is_some() {self.mail=mail_on.then(daozai::mail::Service::start);self.mail_sig=None;}
        let cal_on=self.app.module_on(app::CALENDAR_PAGE);
        if cal_on!=self.cal.is_some() {self.cal=cal_on.then(daozai::calendar::Service::start);self.cal_sig=None;}
        let tasks_on = self.app.task_calendar_active();
        if tasks_on != self.task_cal.is_some() {
            self.task_cal = tasks_on.then(daozai::calendar::Service::start);
            self.task_cal_sig = None;
        }
        let clipboard_on=self.app.clipboard_active();
        if clipboard_on!=self.clipboard_watch.is_some() {
            self.clipboard_watch=if clipboard_on {let ctx=ctx.clone();daozai::clipboard::watch(self.app.clipboard.clone(),move||ctx.request_repaint())}else{None};
        }
    }

    #[cfg(windows)]
    fn confirm_messenger_open(&mut self,unread:app::Unread)->bool{
        let foreground=self.messengers.foreground(&[unread.source]);
        if !self.app.confirm_messenger_open(unread,foreground){
            let seen=foreground.map(|(source,pid)|format!("{} 账号 {pid}",source.name())).unwrap_or_else(messenger::windows::describe_foreground);
            messenger::windows::trace(format!("唤起 {} 账号 {}：未到前台（前台是 {seen}）",unread.source.name(),unread.pid));
            return false;
        }
        messenger::windows::trace(format!("唤起 {} 账号 {}：已在前台",unread.source.name(),unread.pid));
        self.messengers.viewed_client(unread.source,unread.pid);
        true
    }

    #[cfg(windows)]
    fn clear_exited_messengers(&mut self,ctx:&egui::Context){
        for unread in self.messengers.exited(&self.app.pending_messengers){
            messenger::windows::trace(format!("清除已退出的{}提醒 账号 {}",unread.source.name(),unread.pid));
            if self.tray_opening.as_ref().is_some_and(|(target,_)|*target==unread) || self.opening_messenger.is_some_and(|(target,_)|target==unread){
                self.app.messenger_unavailable(format!("{} 账号已退出",unread.source.name()));
            }
            self.app.discard_unread(unread);
            ctx.request_repaint();
        }
        self.unread_at=PollClock::now();
    }

    /// D3D11 自绘栈构造：直接接收 egui Context 与窗口 HWND（不经 eframe CreationContext）。
    fn new(egui_ctx: egui::Context, hwnd: windows::Win32::Foundation::HWND, opts: Options) -> Self {
        diagnostics::startup("加载本地配置");
        let mut app = App::new(&egui_ctx, opts);
        // D3D11 自绘栈无 wgpu 渲染状态兼容模式；保留字段仅为设置页「需重启」提示。
        // 定制版 D3D11 自绘栈无 wgpu 兼容模式：与设置值同步，
        // 避免「兼容性渲染」开关永远提示需重启（它本就不控制任何渲染路径）。
        app.render_compat_running=app.settings.render_compat;
        #[cfg(feature="record")] let quota_demo=std::env::var("DAOZAI_QUOTA_DEMO").is_ok();
        #[cfg(not(feature="record"))] let quota_demo=false;
        diagnostics::startup("初始化额度配置");
        if !quota_demo{app.quota_initialize();}
        diagnostics::startup("启动剪贴板记录");
        if std::env::args().any(|arg|arg=="--settings"){app.open_settings();}
        // 直达 MAA 设置分组（SETTINGS_GROUPS 里 "MAA" 是第 9 项）。
        if std::env::args().any(|arg|arg=="--maa"){app.open_settings_group(8);}
        if std::env::args().any(|arg|arg=="--calendar"){app.open_calendar(None);}
        #[cfg(feature="record")]
        if std::env::var("DAOZAI_MAIL_DEMO").is_ok(){app.mail_demo();}
        #[cfg(feature="record")]
        if std::env::var("DAOZAI_CAL_DEMO").is_ok(){app.calendar_demo();}
        #[cfg(feature="record")]
        if let Ok(mode)=std::env::var("DAOZAI_QUOTA_DEMO"){app.quota_demo(&mode);}
        diagnostics::startup("初始化媒体和托盘");
        let media = smtc::shared();
        let media_enabled=smtc::spawn_poller(media.clone(),egui_ctx.clone());
        media_enabled.store(app.settings.visible_pages[0],std::sync::atomic::Ordering::Relaxed);
        #[cfg(windows)]
        let autostart = daozai::tray::autostart_status();
        #[cfg(windows)]
        let tray = app.start_tray(daozai::tray::State {
            pet: app.settings.pet,
            minimal: app.settings.minimal,
            mouse_passthrough: app.mouse_passthrough(),
        });
        diagnostics::startup("初始化通知监听");
        // [daozai-custom] 对齐上游 v0.6.74：本机通知来源的桥要在这里启动，
        // 否则设置页「本机通知来源」永远显示「本机接入尚未启动」。
        #[cfg(windows)]
        app.start_plugin_notices(&egui_ctx);
        #[cfg(windows)]
        let incoming=if app.settings.read_notifications {match daozai::system::connect_with_settings(egui_ctx.clone(),&app.settings){Ok(rx)=>Some(rx),Err(e)=>{app.listener_status=format!("Windows 无法读取通知：{}",e.code());None}}}else{None};
        // 音频、网络与输入法查询由后台完成，避免首帧等待系统服务。
        diagnostics::startup("创建后台采样与窗口");
        let initial_input=None;
        #[cfg(windows)] let system_state=daozai::system::Snapshot::default();
        #[cfg(windows)] let system_rx=daozai::system::observe(egui_ctx.clone(),system_state.clone(),initial_input);
        // 岛体大小只作用于主窗口，在首帧之前生效，避免启动时先按 100% 闪一下。
        // 实现见 winit_runner::scale_root_input：只换算主 viewport 输入，
        // 不能用 Context::set_zoom_factor（那是全局缩放，会把设置页一起放大）。
        Self {
            app,
            #[cfg(windows)]
            mcp: Default::default(),
            t0: Instant::now(),
            interaction_interval: daozai::display_layout::DEFAULT_INTERACTION_INTERVAL,
            #[cfg(windows)]
            frame_at: Instant::now(),
            #[cfg(windows)]
            readback_at: None,
            #[cfg(windows)]
            compat_shot: std::sync::Arc::new(std::sync::Mutex::new(None)),
            media,
            seek_rx: None,
            media_control:None,
            music_volume_rx:None,
            _resource_monitor:daozai::resources::Monitor::start(daozai::model::config_dir().join("diagnostics")),
            resource_at:PollClock::default(),
            guard_notified:false,
            media_enabled,
            media_fast_until: None,
            placed: false,
            placed_bounds: None,
            placement_at: PollClock::default(),
            placement_scale: 0.0,
            placement_key: (String::new(), 0, daozai::model::Dock::Top, true, (0, 0)),
            #[cfg(windows)]
            oled_shift: (0, 0),
            win_x: 0.0,
            sys: (None, false, PollClock::default()),
            #[cfg(windows)]
            system_state,
            #[cfg(windows)] system_ready:false,
            #[cfg(windows)] system_rx,
            fullscreen:None,
            input_state:daozai::input::Monitor::new(initial_input),
            #[cfg(windows)] input_keys:daozai::input::Shortcuts::start(),
            #[cfg(windows)] incoming,
            #[cfg(windows)] messengers:Default::default(),
            #[cfg(windows)] unread_at:PollClock::default(),
            #[cfg(windows)] opening_messenger:None,
            #[cfg(windows)] tray_opening:None,
            #[cfg(windows)] hidden:false,
            #[cfg(windows)] backdrop:None,
            #[cfg(windows)]
            native: daozai::native::Window::new(hwnd, egui_ctx.clone()),
            #[cfg(windows)]
            tray,
            #[cfg(windows)]
            autostart,
            #[cfg(windows)]
            bt_rx: None,
            #[cfg(windows)]
            receiver_rx: None,
            #[cfg(windows)]
            receivers: Vec::new(),
            bt: Vec::new(),
            bt_ready: false,
            volume_quiet: PollClock::default(),
            mail: None,
            mail_sig: None,
            cal: None,
            cal_sig: None,
            task_cal: None,
            task_cal_sig: None,
            clipboard_watch: None,
            quota: daozai::quota::Service::start(), quota_sig: None, quota_at: PollClock::default(),
        }
    }

    #[cfg(windows)]
    fn poll_tray(&mut self, ctx: &egui::Context) {
        use daozai::tray::{self, Event};
        let events = self.tray.as_ref().map(|t| t.poll()).unwrap_or_default();
        for e in events {
            match e {
                Event::OpenSettings=>self.app.open_settings(),
                Event::OpenCalendar=>self.app.open_calendar(None),
                // 重复启动只要岛体露面：开机时两条自启项会各拉起一次进程，
                // 第二个进程如果顺手开设置窗口，用户开机就会看到一个莫名其妙的设置页。
                Event::Show=>ctx.send_viewport_cmd(egui::ViewportCommand::Focus),
                Event::TogglePet => {
                    self.app.set_pet(!self.app.settings.pet);
                    self.app.say(if self.app.settings.pet { "吉祥物已打开" } else { "吉祥物已关闭" });
                }
                Event::ToggleMinimal => {
                    self.app.set_minimal(!self.app.settings.minimal);
                    self.app.say(if self.app.settings.minimal { "极简刘海已打开" } else { "极简刘海已关闭" });
                }
                Event::ToggleMousePassthrough => self.app.toggle_mouse_passthrough(),
                Event::ToggleAutostart => {
                    // 现读一次，避免用户中途在系统设置里改过、菜单缓存过期。
                    let want = daozai::tray::autostart_status() != daozai::model::AutostartState::On;
                    self.apply_autostart(want);
                }
            }
        }
        if let Some(t) = &self.tray {
            t.sync(tray::State {
                pet: self.app.settings.pet,
                minimal: self.app.settings.minimal,
                mouse_passthrough: self.app.mouse_passthrough(),
            });
        }
    }

    /// 切换开机启动并给出可执行的结果提示。
    /// 「设为开启但被 Windows 禁用」是最容易困惑的一种：注册表项写成功了，
    /// 但系统「启动应用」里是关的，所以要把用户送去系统设置，而不是只说「已设为开机启动」。
    #[cfg(windows)]
    fn apply_autostart(&mut self, on: bool) {
        use daozai::model::AutostartState;
        let result = daozai::tray::set_autostart(on);
        let status = daozai::tray::autostart_status();
        self.autostart = status;
        if let Err(error) = result {
            self.app.say(error);
            return;
        }
        let message = match (on, status) {
            (true, AutostartState::DisabledByWindows) => {
                if open_path(std::path::Path::new("ms-settings:startupapps")).is_ok() {
                    "请在 Windows「启动应用」中启用岛仔"
                } else {
                    "请在任务管理器的「启动应用」中启用岛仔"
                }
            }
            (true, AutostartState::On) => "已设为开机启动",
            (false, AutostartState::Off) => "已取消开机启动",
            _ => "无法确认开机启动状态",
        };
        self.app.say(message);
    }

    fn env(&mut self, ctx: &egui::Context) -> Env {
        if let Some((source,rx))=&self.music_volume_rx {
            if let Ok(success)=rx.try_recv() {
                if !success && self.media.lock().is_ok_and(|media|media.source==*source) {
                    self.app.say(daozai::t!("main.music_app_volume_is_unavailable_right_now_tr"));
                }
                self.music_volume_rx=None;
            }
        }
        let (clock, today, date) = local_now();
        // 电量变化很慢，每 5 秒读一次就够
        if self.sys.2.ready(Duration::from_secs(5)) {
            let (b, c) = read_power();
            if self.app.settings.show_battery && self.sys.0.is_some() && self.sys.1!=c && self.app.settings.system_hud {self.app.alert(if c {"电源已连接"}else{"已切换电池供电"},b.map(|v|format!("当前电量 {v}%")).unwrap_or_else(||"桌面电源状态已更新".into()),5,false);}
            if self.app.settings.show_battery && b.is_some_and(|v|v<=20) && !c && self.sys.0.is_some_and(|v|v>20) {self.app.alert("电量偏低",format!("剩余 {}% · 请连接电源",b.unwrap()),5,true);}
            self.sys = (b, c, PollClock::now());
        }
        let ppp = ctx.pixels_per_point();
        let origin = ctx.input(|i| i.viewport().outer_rect).map(|r| r.min).unwrap_or(Pos2::new(self.win_x, 0.0));
        #[cfg(windows)]
        let origin=self.native.as_ref().and_then(|w|w.logical_origin(ppp)).unwrap_or(origin);
        let mut cursor = cursor_logical(ppp).map(|(x, y)| Pos2::new(x - origin.x, y - origin.y));
        // 按住鼠标点穿到下层后，光标仍在细条上，过滤掉避免岛被重新判定为悬停而抢回展开。
        #[cfg(windows)]
        if cursor.is_some() && self.native.as_ref().is_some_and(|w|w.holding_through_strip()) { cursor=None; }
        // 所在屏幕换算到窗口逻辑坐标，供通知详情等浮层避开屏幕边缘。
        #[cfg(windows)]
        let screen=daozai::display_layout::selected(&self.app.displays,&self.app.settings.display_id).map(|d|{
            // 与岛体摆放用同一范围：避开顶栏后，拖动换边和浮层都以顶栏下沿为顶边。
            let b=daozai::display_layout::placement_bounds(d,self.app.settings.avoids_top_bar());
            egui::Rect::from_min_max(Pos2::new(b.left as f32/ppp-origin.x,b.top as f32/ppp-origin.y),Pos2::new(b.right as f32/ppp-origin.x,b.bottom as f32/ppp-origin.y))
        });
        #[cfg(not(windows))]
        let screen=None;
        #[cfg(windows)]
        let (backdrop,glass_blur)=(self.backdrop.as_ref().and_then(|b|b.color()),self.native.as_ref().is_some_and(|w|w.blur_active()));
        #[cfg(not(windows))]
        let (backdrop,glass_blur)=(None,false);
        Env {
            t: self.t0.elapsed().as_secs_f64(),
            interaction_interval: self.interaction_interval,
            clock,
            today,
            date,
            battery: self.sys.0,
            charging: self.sys.1,
            network: Some(self.system_state.network),
            cursor,
            desktop_cursor: {
                #[cfg(windows)] {cursor_physical()}
                #[cfg(not(windows))] {None}
            },
            cancel_position_drag: {
                #[cfg(windows)] {self.app.dragging_position() && unsafe {
                    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState,VK_ESCAPE};
                    GetAsyncKeyState(VK_ESCAPE.0 as i32) < 0
                }}
                #[cfg(not(windows))] {false}
            },
            primary_down: {
                #[cfg(windows)] if self.app.dragging_position() {Some(unsafe {
                    use windows::Win32::UI::{Input::KeyboardAndMouse::{GetAsyncKeyState,VK_LBUTTON,VK_RBUTTON},WindowsAndMessaging::{GetSystemMetrics,SM_SWAPBUTTON}};
                    let key=if GetSystemMetrics(SM_SWAPBUTTON)!=0 {VK_RBUTTON}else{VK_LBUTTON};
                    GetAsyncKeyState(key.0 as i32)<0
                })}else{None}
                #[cfg(not(windows))] {None}
            },
            idle_seconds: {
                #[cfg(windows)] {Some(daozai::system::idle_seconds())}
                #[cfg(not(windows))] {None}
            },
            screen_locked: {
                #[cfg(windows)] {daozai::system::screen_locked()}
                #[cfg(not(windows))] {false}
            },
            recording: false,
            island_hotkey_pressed: {
                #[cfg(windows)] {self.native.as_ref().is_some_and(|window| window.take_island_hotkey())}
                #[cfg(not(windows))] {false}
            },
            fullscreen_hidden: {
                #[cfg(windows)] {self.hidden}
                #[cfg(not(windows))] {false}
            },
            browser_at_top: {
                #[cfg(windows)] {if self.app.settings.browser_minimal {self.native.as_mut().and_then(|native|native.browser_at_top(&self.app.settings))}else{None}}
                #[cfg(not(windows))] {None}
            },
            media: self.media.lock().map(|m| m.clone()).unwrap_or_default(),
            volume: self.system_state.volume,
            bt: self.bt.clone(),

            receivers: self.receivers.clone(),
            bt_ready: self.bt_ready,
            screen,
            window_origin:[origin.x,origin.y],
            backdrop,
            glass_blur,
            opaque_surface: {
                #[cfg(windows)] {self.native.as_ref().is_some_and(|w|w.opaque_surface())}
                #[cfg(not(windows))] {false}
            },
        }
    }
}

impl Shell {
    /// 岛仔 UI 绘制主体（eframe 与新 winit 自绘循环共用）。
    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        // [daozai-custom] 对齐上游 v0.6.74：每帧收取本机接入端发来的事件（状态/审批/提问）。
        #[cfg(windows)]
        self.app.poll_plugin_notices();
        let update_start=Instant::now();
        let frame_start=Instant::now();
        // DAOZAI_FRAME_TRACE：把前置段再细分，定位动画帧到底耗在哪一段。
        let mut marks:Vec<(&str,Duration)>=Vec::with_capacity(10);
        macro_rules! mark {($name:expr)=>{marks.push(($name,frame_start.elapsed()));}}
        mark!("帧间隔等待");
        // 内存剖析运行：DAOZAI_MEMPROF_EXIT=<秒> 到点后优雅退出（走 Drop 写 dhat 报告）。
        #[cfg(feature = "memprof")]
        if let Some(secs)=std::env::var("DAOZAI_MEMPROF_EXIT").ok().and_then(|v|v.parse::<u64>().ok()) {
            use std::sync::atomic::{AtomicBool,Ordering};
            static CLOSED:AtomicBool=AtomicBool::new(false);
            static START:std::sync::OnceLock<std::time::Instant>=std::sync::OnceLock::new();
            let start=START.get_or_init(std::time::Instant::now);
            if start.elapsed().as_secs()>=secs && !CLOSED.swap(true,Ordering::Relaxed) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if self.resource_at.ready(Duration::from_secs(30)){
            let (count,bytes)={let textures=ctx.tex_manager();let textures=textures.read();(textures.num_allocated(),textures.allocated().map(|(_,info)|info.bytes_used()).sum())};
            daozai::resources::TEXTURES.store(count,std::sync::atomic::Ordering::Relaxed);
            daozai::resources::TEXTURE_BYTES.store(bytes,std::sync::atomic::Ordering::Relaxed);
            daozai::resources::GALLEYS.store(ctx.fonts(|fonts|fonts.num_galleys_in_cache()),std::sync::atomic::Ordering::Relaxed);
            self.resource_at=PollClock::now();
        }
        let guarded=daozai::resources::GUARD.tripped();
        if guarded && !self.guard_notified {
            // 资源保护熔断：停止音乐会话轮询（含封面、网易云日志）与歌词查询，保住用户电脑，重启后恢复。
            self.guard_notified=true;self.app.opts.fetch_lyrics=false;
            self.app.alert("岛仔已暂停音乐功能","检测到资源占用异常，已暂停读取音乐信息和歌词。重启岛仔即可恢复；诊断记录在数据目录的 diagnostics 文件夹。",0,false);
        }
        self.media_enabled.store(self.app.settings.visible_pages[0] && !guarded,std::sync::atomic::Ordering::Relaxed);
        if self.media_fast_until.is_some_and(|until|Instant::now()>=until){self.media_fast_until=None;}
        self.media_enabled.set_interval(if self.media_fast_until.is_some(){smtc::POLL_FAST}else{self.app.media_poll_interval()});
        // 设置里改了岛体大小：主窗口输入每帧按 island_scale 换算（见 winit_runner），
        // 这里不再动全局 zoom——那会连设置页一起放大并让定位按错误的 ppp 计算。
        #[cfg(windows)]
        {
            // 跟随岛所在屏幕的刷新率限制帧间隔，绕过部分 Intel 驱动在垂直同步中的忙等待。
            self.interaction_interval=daozai::display_layout::selected(&self.app.displays,&self.app.settings.display_id)
                .map(|d|d.interaction_interval()).unwrap_or(daozai::display_layout::DEFAULT_INTERACTION_INTERVAL);
            let delay=self.interaction_interval.saturating_sub(self.frame_at.elapsed());
            if !delay.is_zero(){std::thread::sleep(delay);}
            self.frame_at=Instant::now();
        }
        #[cfg(windows)]
        self.poll_tray(&ctx);
        #[cfg(windows)]
        let foreground_changed=self.native.as_mut().is_some_and(|window|window.take_foreground_change());
        #[cfg(windows)]
        if foreground_changed {
            // 切到别的程序：收起，并在光标离开前不再自动展开
            self.app.foreground_changed();
        }
        #[cfg(windows)]
        let offset=self.app.placement_offset();
        #[cfg(windows)]
        let shift=self.oled_shift;
        // 拖动时位置不取整，按万分之一比例比较，窗口逐帧平滑跟随。
        #[cfg(windows)]
        let placement_key=(self.app.settings.display_id.clone(),(offset*10000.0).round() as i32,self.app.settings.dock,self.app.settings.avoids_top_bar(),shift);
        #[cfg(windows)]
        {
        let bounds=daozai::display_layout::selected(&self.app.displays,&self.app.settings.display_id)
            .map(|d|d.dock_bounds(self.app.settings.dock,self.app.settings.avoids_top_bar()));
        if !self.placed || self.placed_bounds!=bounds || self.placement_scale!=ctx.pixels_per_point() || self.placement_key!=placement_key || self.placement_at.ready(Duration::from_secs(1)) {
            // 只有位置变化时沿用已知屏幕，避免拖动中每帧枚举显示器。
            let offset_only=self.placed && self.placed_bounds==bounds && self.placement_scale==ctx.pixels_per_point() && !self.placement_at.ready(Duration::from_secs(1))
                && (&self.placement_key.0,self.placement_key.2,self.placement_key.3,self.placement_key.4)==(&placement_key.0,placement_key.2,placement_key.3,placement_key.4);
            if !offset_only {
                self.placement_at=PollClock::now();
                self.app.displays=daozai::display_layout::connected();
            }
            // 只有真正换了显示器（display_id 变化）才按目标屏 DPI 放置。
            // 换停靠边（Top→Bottom）也会改 bounds，但那不是跨屏——若据此切 scale，
            // d.scale()（dpi/96）与 ctx.ppp（window.scale_factor）在非整数缩放下不一致，
            // 窗口会按错误缩放被放到屏幕外（设置里选底部只闪一下就消失）。
            // placement_scale 初值 0，绝不能直接当定位输入。
            let cross_screen=self.placed && self.placement_key.0!=placement_key.0;
            let scale=if cross_screen {
                daozai::display_layout::selected(&self.app.displays,&self.app.settings.display_id)
                    .map(|d|d.scale(self.app.settings.island_scale()*ctx.zoom_factor()))
                    .filter(|s|s.is_finite() && *s>0.0)
                    .unwrap_or_else(||ctx.pixels_per_point())
            }else{ctx.pixels_per_point()};
            self.placement_scale=scale;
            self.placement_key=placement_key;
            let display=daozai::display_layout::selected(&self.app.displays,&self.app.settings.display_id);
            let bounds=display.map(|d|d.dock_bounds(self.app.settings.dock,self.app.settings.avoids_top_bar()));
            if bounds.is_some_and(|b|self.native.as_ref().is_some_and(|w|w.place_on_display(scale,b,offset,self.app.settings.dock,shift))) {
                self.placed_bounds=bounds;
                if !self.placed {diagnostics::startup("目标屏幕物理坐标定位完成，已请求显示");}
                self.placed=true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            } else if self.t0.elapsed()>=Duration::from_secs(2) {
                // Do not leave a hidden startup window forever when monitor discovery fails.
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            }
        }
        }
        #[cfg(not(windows))]
        if !self.placed {
            if let Some(mon)=ctx.input(|i|i.viewport().monitor_size) {
                self.placed=true;self.win_x=((mon.x-app::WIN_W)/2.0).round();
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(self.win_x,0.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            }
        }
        mark!("定位");
        #[cfg(windows)]
        {
            while let Ok(observation)=self.system_rx.try_recv(){
                let next=observation.input;
                // 授权随 observation 一起送达：采样时刻的按键窗口，而不是消费时刻的实时状态。
                // 快速连按时实时判断会让后一次按键覆盖前一次，发出提示后 clear() 又会
                // 误清掉下一次的授权，导致提示停留在上一次切换。
                let manual=next.is_some_and(|_|observation.input_switch);
                if let Some(label)=self.input_state.observe(next,manual){
                    if self.app.settings.system_hud{self.app.alert("键盘输入语言",label,5,false);}
                }
                #[cfg(feature="sdk-js")]
                self.app.set_plugin_input_state(observation.plugin_input_state);
                let new=observation.system;
                // 切换输出设备时，系统会恢复该设备的音量；等待它稳定后再提示调节。
                if new.audio_endpoint!=self.system_state.audio_endpoint {self.volume_quiet=PollClock::now();}
                if self.system_ready && self.app.settings.system_hud {
                    for (title,body) in new.changes(&self.system_state) {
                        // 拖动音量条刚改过音量时，系统回声不再单独弹一条。
                        if title=="系统音量" && !self.volume_quiet.ready(Duration::from_millis(900)) { continue; }
                        self.app.alert(title,body,5,false);
                    }
                }
                self.system_state=new;
                self.system_ready=true;
                self.fullscreen=observation.fullscreen;
            }
            self.hidden=daozai::display_layout::hide_for_fullscreen(self.app.settings.hide_fullscreen,self.fullscreen,daozai::display_layout::selected(&self.app.displays,&self.app.settings.display_id).map(|d|d.bounds));
            // 毛玻璃：在岛体左右两侧和画布底边（都在窗口区域之外）取样，估计岛背后的明暗。
            if self.app.settings.skin.is_glass() && !self.hidden {
                let sampler=self.backdrop.get_or_insert_with(daozai::backdrop::Sampler::start);
                // 用窗口实际放置时的缩放换算采样点：跨屏后 egui 的 ppp 可能仍是旧屏值，
                // 而窗口是按 placement_scale（目标屏 DPI）摆放的，二者不一致会让采样点偏到旧位置。
                let scale=if self.placed && self.placement_scale.is_finite() && self.placement_scale>0.0 {self.placement_scale}else{ctx.pixels_per_point()};
                if let Some((ox,oy))=self.native.as_ref().and_then(|w|w.physical_origin()) {
                    let points=self.app.backdrop_points(app::WIN_W);
                    sampler.set_points(points.iter().map(|&(x,y)|((ox as f32+x*scale).round() as i32,(oy as f32+y*scale).round() as i32)).collect());
                }
            } else {
                self.backdrop=None;
            }
            mark!("系统状态与取样");
            let wireless_on = self.app.module_on(crate::app::BLUETOOTH_PAGE);
            // 与上游一致：即使只开了无线设备页、没开"蓝牙提示"，也要启动蓝牙扫描，
            // 因为无线设备页把蓝牙设备和 2.4G 接收器合在一起显示。
            if self.app.settings.bluetooth_notifications || wireless_on {
                if self.bt_rx.is_none() {self.bt_rx=Some(daozai::bt::spawn(self.app.wireless_compat_store()));}
            } else {
                self.bt_rx=None;
                self.bt.clear();
                self.bt_ready=false;
            }
            if let Some(service)=&self.bt_rx {
                while let Ok(found)=service.rx.try_recv(){ self.bt=found; self.bt_ready=true; }
            }
            #[cfg(windows)]
            {
                // 兼容包插件启用时，用插件提供的 store 启动 USB 接收器监听。
                let wireless_on=self.app.module_on(crate::app::BLUETOOTH_PAGE);
                if wireless_on {
                    let service=self.receiver_rx.get_or_insert_with(||{
                        let ctx=ctx.clone();
                        daozai::bt::spawn_receivers(self.app.wireless_compat_store(),move||ctx.request_repaint())
                    });
                    while let Ok(found)=service.rx.try_recv(){ self.receivers=found; }
                } else {
                    self.receiver_rx=None;
                    self.receivers.clear();
                }
            }
            mark!("蓝牙与无线");
            let previous_pending=self.app.pending_messengers.clone();
            for event in self.messengers.poll_taskbar(&ctx,&self.app.settings){match event{
                TaskbarEvent::Status(client,status)=>self.app.set_messenger_status(client,status),
                TaskbarEvent::Message(unread,target)=>{
                    // 上游 v0.6.70：按窗口样式确认账号，修钉钉 9.x 误报「无法确认账号」。
                    if let Some(unread)=self.messengers.register_taskbar(unread,target){self.app.receive_messenger_reminder(unread);}
                }
            }}
            if let Some(rx)=&self.incoming {
                rx.taskbar_settings(&self.app.settings);
                while let Ok(event)=rx.try_recv(){match event {
                    daozai::system::Incoming::Revoked=>{self.app.settings.read_notifications=false;self.app.settings.save();},
                    daozai::system::Incoming::Status(s)=>self.app.listener_status=s,
                    daozai::system::Incoming::Message(a,id,b,target)=>{
                        if target.is_some_and(|target|self.messengers.track(target)==Err(OpenError::Exited)){continue;}
                        self.app.receive_notification_from(a,id,b,target.map(|target|target.unread));
                    }
                }}
            }
            if self.app.pending_messengers!=previous_pending || self.unread_at.ready(Duration::from_secs(1)){
                self.clear_exited_messengers(&ctx);
            }
            if !self.app.pending_messengers.is_empty(){ctx.request_repaint_after(Duration::from_secs(1));}
            if foreground_changed || self.app.pending_messengers!=previous_pending {
                // 在微信 / QQ 里打开了某个账号的窗口：清掉这个账号的未读。
                let mut sources:Vec<app::Messenger>=self.app.pending_messengers.iter().map(|u|u.source).collect();sources.dedup();
                match self.messengers.foreground(&sources){
                    Some((source,pid))=>{
                        if self.app.pending_messengers.iter().any(|u|u.source==source){messenger::windows::trace(format!("岛上清除 {} 账号 {pid}（前台切换={foreground_changed}）",source.name()));}
                        self.messengers.viewed_client(source,pid);
                        self.app.viewed_client(source,pid);
                    }
                    None=>if foreground_changed && !sources.is_empty(){messenger::windows::trace(format!("前台切换但不是消息客户端主窗口：{}；岛上未读 {:?}",messenger::windows::describe_foreground(),self.app.pending_messengers.iter().map(|u|(u.source.name(),u.pid)).collect::<Vec<_>>()));},
                }
            }
            if self.tray_opening.as_ref().is_some_and(|(unread,_)|!self.app.pending_messengers.contains(unread)){
                self.tray_opening=None;
            }
            if let Some((unread,rx))=&self.tray_opening {
                let unread=*unread;
                match rx.try_recv(){
                    Ok(Ok(_target))=>{
                        self.tray_opening=None;
                        if !self.confirm_messenger_open(unread){
                            self.opening_messenger=Some((unread,Instant::now()));
                            ctx.request_repaint_after(Duration::from_secs(4));
                        }
                    }
                    Ok(Err(error))=>{
                        self.tray_opening=None;
                        if error==OpenError::Exited{self.app.discard_unread(unread);}
                        else if unread.source.adapter().dismiss_unread{self.app.reveal_messenger_notice(unread);}
                        self.app.messenger_unavailable(error.message(unread.source));
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected)=>{
                        messenger::windows::trace(format!("唤起 {} 账号 {}：唤起线程异常结束，未返回结果",unread.source.name(),unread.pid));
                        self.tray_opening=None;self.app.messenger_unavailable(format!("{} 暂时无法响应，请重试",unread.source.name()));
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty)=>{}
                }
            }
            if let Some((unread,started))=self.opening_messenger {
                if !self.app.pending_messengers.contains(&unread){self.opening_messenger=None;}
                else if started.elapsed()>=Duration::from_secs(4){
                    self.opening_messenger=None;
                    if !self.confirm_messenger_open(unread){
                        self.app.messenger_unavailable(format!("{}尚未切到前台，可点图标重试",unread.source.name()));
                    }
                }
            }
        }
        if let Some((message,rx))=&self.seek_rx {
            if let Some(success)=match rx.try_recv(){Ok(success)=>Some(success),Err(std::sync::mpsc::TryRecvError::Disconnected)=>Some(false),Err(_)=>None}{
                let message=*message;
                self.seek_rx=None;
                if !success{self.app.say(message);}
            }
        }
        mark!("消息客户端");
        let env = self.env(&ctx);
        mark!("环境");
        self.reconcile_modules(&ctx);
        mark!("模块对齐");
        // v0.5.5 邮件：开关 / 间隔 / 账号清单变了就重新对齐收信线程，再把事件交给界面。
        // 每帧只比较不复制，确有变化时才复制账号清单。
        if let Some(mail)=&self.mail {
            let (mail_enabled,mail_interval)=(self.app.mail_active(),self.app.settings.mail_interval);
            if !self.mail_sig.as_ref().is_some_and(|known|(known.0,known.1)==(mail_enabled,mail_interval) && known.2.as_slice()==self.app.mail_accounts()){
                let sig=(mail_enabled,mail_interval,self.app.mail_accounts().to_vec());
                let accounts:&[daozai::mail::Account]=if sig.0{ &sig.2 }else{ &[] };
                mail.sync(accounts,sig.1);
                self.mail_sig=Some(sig);
            }
            while let Some(ev)=mail.try_recv(){self.app.mail_event(ev);}
        }
        // 日程连接或自动同步开关变化时下发给工作线程。
        // 录制/截图演示用的是假账号，别让真服务去连（会立刻失败、把状态改成红色）。
        #[cfg(feature="record")]
        let cal_demo=std::env::var("DAOZAI_CAL_DEMO").is_ok();
        #[cfg(not(feature="record"))]
        let cal_demo=false;
        if let Some(service)=&self.cal {
            let auto_sync=self.app.settings.calendar_auto_sync;
            let cal_same=self.cal_sig.as_ref().is_some_and(|(known,known_sync)|*known_sync==auto_sync && if cal_demo{known.is_empty()}else{self.app.calendar_configs_match(known)});
            if !cal_same{
                let cal=if cal_demo{Vec::new()}else{self.app.calendar_configs()};
                service.configure(cal.clone(),auto_sync);
                self.cal_sig=Some((cal,auto_sync));
            }
            while let Some(ev)=service.try_recv(){self.app.calendar_event(ev);}
        }
        if let Some(service) = &self.task_cal {
            let auto_sync = self.app.settings.calendar_tasks_auto_sync;
            let dedicated = self.app.task_calendar_is_dedicated();
            let read_tasks = self.app.settings.calendar_read_tasks && !cal_demo;
            let same = self.task_cal_sig.as_ref().is_some_and(|(known, auto, source)| {
                *auto == auto_sync && *source == dedicated
                    && self.app.task_calendar_accounts().filter(|_| read_tasks).eq(known)
            });
            if !same {
                let configs: Vec<_> = self.app.task_calendar_accounts().filter(|_| read_tasks).cloned().collect();
                service.configure_tasks(configs.clone(), auto_sync, dedicated);
                self.task_cal_sig = Some((configs, auto_sync, dedicated));
            }
            while let Some(event) = service.try_recv() { self.app.task_calendar_event(event); }
        }
        #[cfg(feature="record")] let quota_demo=std::env::var("DAOZAI_QUOTA_DEMO").is_ok();
        #[cfg(not(feature="record"))] let quota_demo=false;
        if !quota_demo {
            let (active,config)=(self.app.quota_active(),self.app.quota_config());
            if !self.quota_sig.as_ref().is_some_and(|known|quota_sig_matches(known,active,config)) || self.quota_at.ready(Duration::from_secs(180)){
                let sig=quota_sig(active,config);
                let accounts:Vec<_>=sig.1.iter().filter(|a|sig.0 && a.enabled).cloned().collect();
                if self.quota.refresh(accounts.clone()){self.app.quota_pending(&accounts);self.quota_sig=Some(sig);self.quota_at=PollClock::now();}
            }
            while let Some(ev)=self.quota.try_recv(self.app.quota_config()){self.app.quota_event(ev);}
        }
        mark!("邮件日程额度");
        // 逐帧诊断：拆出前置/岛体/设置三段。D3D11 自绘栈没有上游的 native 读回段。
        let pre_cost=frame_start.elapsed();
        let pre_parts={let mut last=Duration::ZERO;marks.iter().filter_map(|(name,at)|{let part=at.saturating_sub(last);last=*at;(part>=Duration::from_micros(500)).then(||format!("{name} {:.1}",part.as_secs_f64()*1000.0))}).collect::<Vec<_>>().join("、")};
        let island_start=Instant::now();
        let mut out = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::TRANSPARENT))
            .show(ui, |ui| {
                // 左右停靠时画布是竖向的 SIDE_W × SIDE_H。
                let size=if self.app.settings.dock.is_side() {egui::vec2(daozai::side_dock::SIDE_W,daozai::side_dock::SIDE_H)} else {egui::vec2(app::WIN_W,app::WIN_H)};
                let win = egui::Rect::from_min_size(ui.max_rect().min,size);
                out = Some(self.app.frame(ui, win, &env));
            });
        let Some(out) = out else { return };
        // MCP：每帧同步权限开关并处理本机 stdio 子进程转发的工具请求。
        #[cfg(windows)]
        self.mcp.poll(&mut self.app, &ctx, env.screen_locked);
        let island_cost=island_start.elapsed();

        #[cfg(windows)]
        {
            // 先处理本帧输入和动画，再决定是否移动，避免悬停或按下的首帧仍使用旧状态。
            let hovering=env.cursor.is_some_and(|p|out.hit.contains(p)||out.notice_hit.is_some_and(|r|r.contains(p)));
            let shift=if !self.app.settings.oled_shift {(0,0)}
                else if !self.hidden && !hovering && self.app.oled_shift_idle(&ctx) {
                    ctx.request_repaint_after(daozai::oled_shift::until_next_step(self.t0.elapsed()));
                    let target=daozai::oled_shift::shift(true,self.app.settings.dock,self.t0.elapsed());
                    daozai::oled_shift::toward(self.oled_shift,target)
                } else {self.oled_shift};
            if shift!=self.oled_shift {
                self.oled_shift=shift;
                let display=daozai::display_layout::selected(&self.app.displays,&self.app.settings.display_id);
                if display.is_some_and(|d|self.native.as_ref().is_some_and(|w|w.place_on_display(ctx.pixels_per_point(),d.dock_bounds(self.app.settings.dock,self.app.settings.avoids_top_bar()),self.app.placement_offset(),self.app.settings.dock,shift))) {
                    self.placement_key.4=shift;
                }
                ctx.request_repaint();
            }
        }

        #[cfg(windows)]
        if let Some(native) = &mut self.native {
            // 兼容渲染：读回的画面交给分层窗口，边缘保留抗锯齿。画面变化（或有其他输入）时才请求下一次读回，
            // 读回完成本身触发的那一帧若画面没变就停下，静止时不会一直空转。
            if native.wants_frames() {
                let shot=self.compat_shot.lock().unwrap_or_else(|e|e.into_inner()).take();
                let other_input=ctx.input(|i|!i.events.is_empty());
                let changed=shot.as_ref().is_some_and(|image|native.present_frame(image.resolution(),image.as_raw()));
                if shot.is_none() || changed || other_input {
                    // 拖动、悬停等有输入时满帧跟手；歌词滚动这类自己在动的画面约 30 帧/秒读回，
                    // 未到间隔就预约一次重绘，到时补上读回，动画停下时的最后一帧不会漏掉。
                    let now=Instant::now();
                    match daozai::layered::readback_delay(self.readback_at,now,other_input) {
                        None=>{
                            self.readback_at=Some(now);
                            let slot=self.compat_shot.clone();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                                egui::ScreenshotCallback::new(move |image| {
                                    if let Ok(mut guard)=slot.lock(){*guard=Some(image);}
                                }),
                            ));
                        }
                        Some(wait)=>ctx.request_repaint_after(wait),
                    }
                }
            }
            let r = |r: egui::Rect| (r.left(), r.top(), r.width(), r.height());
            // 保留主窗口的事件循环，避免全屏隐藏后设置窗口无法关闭或重新打开。
            let region=if self.hidden {(0.0,0.0,0.0,0.0)} else {r(out.region)};
            // 极简细条收起时清空命中区，WM_NCHITTEST 全区返回 HTTRANSPARENT，
            // 点击自然落到下层窗口；有通知时保留命中以便点开。
            let interactive = !self.hidden && !self.app.mouse_passthrough();
            let hit=if !interactive || out.click_through && out.notice_hit.is_none() {(0.0,0.0,0.0,0.0)} else {r(out.hit)};
            native.update(region, hit,
                if interactive {out.notice_hit.map(r)} else {None},
                if interactive {out.strip_rect.map(r)} else {None},
                if interactive {out.file_drop_zone.map(r)} else {None},
                if self.hidden {None} else {out.glass.as_deref()},
                ctx.pixels_per_point(), out.editing && interactive, interactive && out.expanded);
            if !self.hidden && self.app.settings.dock==daozai::model::Dock::Top {
                let on_top=self.app.settings.avoid_top_bar && self.app.settings.top_bar_on_top;
                if let Some(display)=daozai::display_layout::selected(&self.app.displays,&self.app.settings.display_id)
                    .filter(|_|on_top || out.top_bar_notice.is_some()) {
                    let notice=out.top_bar_notice.filter(|_|!on_top).map(|rect|(rect,ctx.pixels_per_point()));
                    native.keep_above_top_bar(display.bounds,notice);
                }
            }
        }
        for cmd in out.cmds {
            match cmd {
                #[cfg(windows)]
                Cmd::OpenPluginNotice { .. } => {
                    // 插件通知详情入口：暂不打开独立窗口，交由岛内插件通知 UI 处理。
                }
                Cmd::Media(t) => {
                    self.media_fast_until=Some(Instant::now()+Duration::from_secs(3));self.media_enabled.set_interval(smtc::POLL_FAST);
                    let source=self.media.lock().map(|media|media.source.clone()).unwrap_or_default();
                    let message=if source.eq_ignore_ascii_case("cloudmusic.exe"){"网易云暂未适配进度跳转，请在客户端调整"}
                        else if source.eq_ignore_ascii_case("bodian_pc.exe"){"波点音乐暂未适配进度跳转，请在客户端调整"}
                        else if source.eq_ignore_ascii_case("kwmusic.exe"){"酷我音乐暂未适配进度跳转，请在客户端调整"}
                        else{"播放器未完成跳转，请打开客户端后重试"};
                    if self.media_control.is_none(){self.media_control=smtc::ControlWorker::start(ctx.clone());}
                    match self.media_control.as_ref().ok_or(()).and_then(|worker|worker.submit(t,source)){
                        Ok(Some(rx))=>self.seek_rx=Some((message,rx)),Ok(None)=>{},Err(())=>self.app.say(daozai::t!("main.the_player_is_responding_try_again_later")),
                    }
                }
                Cmd::MusicVolume(command,source)=>{
                    self.media_fast_until=Some(Instant::now()+Duration::from_secs(3));self.media_enabled.set_interval(smtc::POLL_FAST);
                    if self.media_control.is_none(){self.media_control=smtc::ControlWorker::start(ctx.clone());}
                    match self.media_control.as_ref().ok_or(()).and_then(|worker|worker.submit(command,source.clone())){
                        Ok(Some(rx))=>self.music_volume_rx=Some((source,rx)),
                        _=>self.app.say(daozai::t!("main.music_app_volume_is_unavailable_right_now_tr")),
                    }
                }
                Cmd::ViewMessenger(unread)=>{
                    #[cfg(windows)] {
                        let was_pending=self.app.pending_messengers.contains(&unread);
                        self.clear_exited_messengers(&ctx);
                        if !self.app.pending_messengers.contains(&unread){
                            if was_pending{
                                messenger::windows::trace(format!("唤起 {} 账号 {}：未开始，账号进程已退出",unread.source.name(),unread.pid));
                                self.app.messenger_unavailable(OpenError::Exited.message(unread.source));
                            }
                            continue;
                        }
                        if self.tray_opening.is_some(){
                            messenger::windows::trace(format!("唤起 {} 账号 {}：未开始，上一次唤起还没结束",unread.source.name(),unread.pid));
                            self.app.messenger_unavailable(OpenError::Busy.message(unread.source));ctx.request_repaint();continue;
                        }
                        match self.messengers.request(unread,&self.app.settings).start(ctx.clone()){
                            Ok(rx)=>self.tray_opening=Some((unread,rx)),
                            Err(error)=>{
                                messenger::windows::trace(format!("唤起 {} 账号 {}：未开始 {error:?}",unread.source.name(),unread.pid));
                                if error==OpenError::Unidentified{self.app.reveal_messenger_notice(unread);}
                                self.app.messenger_unavailable(error.message(unread.source));ctx.request_repaint();
                            }
                        }
                    }
                }
                Cmd::RestartApp=>{
                    // 先拉起新进程（它会等本进程退出），再像托盘「退出」一样摘图标后结束。
                    if diagnostics::spawn_replacement(){
                        self.app.save_window_before_exit();
                        #[cfg(windows)] if let Some(tray)=&self.tray {tray.exit_process();}
                        std::process::exit(0);
                    }else{self.app.say(daozai::t!("main.could_not_restart_daozai_quit_from_the_tray"));}
                }
                Cmd::ExitForUpdate=>{
                    // 应用内更新：installer 脚本已校验并暂存好新 exe，正等本进程退出。
                    // 不要拉新进程——脚本替换完 exe 后会自己 Start-Process。
                    // 必须摘托盘再 exit，否则进程残留 → 脚本 WaitForExit 超时 → 更新失败。
                    self.app.save_window_before_exit();
                    #[cfg(windows)] if let Some(tray)=&self.tray {tray.exit_process();}
                    std::process::exit(0);
                }
                Cmd::Open(p) => {if let Err(e)=open_path(&p){self.app.say(e);}},
                Cmd::OpenUrl(url)=>{
                    if let Some(url)=daozai::mail::web_url(&url) {
                        if open_path(std::path::Path::new(&url)).is_err(){self.app.say(daozai::t!("main.could_not_open_the_browser_check_your_window"));}
                    }
                },
                Cmd::CalendarImport=>{
                    #[cfg(windows)] match daozai::system::pick_files_for("选择要导入的日历文件（.ics）",true){
                        Ok(files)=>if !files.is_empty(){
                            let read:Vec<(String,String)>=files.iter().map(|path|{
                                let name=path.file_name().map(|n|n.to_string_lossy().to_string()).unwrap_or_default();
                                let text=std::fs::read(path).ok().filter(|raw|raw.len()<=20*1024*1024).map(|raw|String::from_utf8_lossy(&raw).into_owned()).unwrap_or_default();
                                (name,text)
                            }).collect();
                            let note=self.app.import_ics(&read);self.app.say(note);
                        },
                        Err(e)=>self.app.say(format!("无法选择文件：{}",e.code())),
                    }
                },
                Cmd::AddFiles=>{
                    #[cfg(windows)] match daozai::system::pick_files(){Ok(files)=>if !files.is_empty(){self.app.on_drop(files);self.app.show_page(3);},Err(e)=>self.app.say(format!("无法选择文件：{}",e.code()))}
                },
                Cmd::DragFile(p)=>{
                    #[cfg(windows)] if let Err(e)=daozai::system::drag_file(&p){self.app.say(format!("无法拖出文件：{}",e.code()));}
                    ctx.input_mut(|i| i.pointer=Default::default());
                },
                Cmd::DisconnectNotifications=>{#[cfg(windows)]{self.incoming=None;self.app.settings.read_notifications=false;self.app.settings.save();self.app.listener_status="已断开，不再读取 Windows 通知".into();}},
                Cmd::Reveal(p)=>{
                    #[cfg(windows)] if let Err(e)=reveal_path(&p){self.app.say(e);}
                },
                Cmd::QuotaChooseFile=>{
                    #[cfg(windows)] match daozai::system::pick_files_for("选择 AI 账号的登录 JSON 文件",false){Ok(files)=>if let Some(path)=files.into_iter().next(){self.app.quota_set_source(path);},Err(_)=>self.app.say(daozai::t!("main.could_not_select_the_sign_in_file"))}
                },
                Cmd::PickMaaExe=>{
                    #[cfg(windows)] match daozai::system::pick_exe("选择 MAA 程序（MAA.exe）"){
                        Ok(Some(path))=>self.app.set_maa_exe(path.display().to_string()),
                        Ok(None)=>{},
                        Err(e)=>self.app.say(format!("无法选择程序：{}",e.code())),
                    }
                },
                Cmd::PickMaaLogDir=>{
                    #[cfg(windows)] match daozai::system::pick_folder("选择 MAA 日志目录（一般是 MAA 目录下的 debug）"){
                        Ok(Some(path))=>self.app.set_maa_log_dir(path.display().to_string()),
                        Ok(None)=>{},
                        Err(e)=>self.app.say(format!("无法选择文件夹：{}",e.code())),
                    }
                },
                Cmd::QuotaRefresh=>{
                    if self.quota_at.ready(Duration::from_secs(15)) {
                        let (active,config)=(self.app.quota_active(),self.app.quota_config());let accounts:Vec<_>=config.accounts.iter().filter(|a|active && a.enabled).cloned().collect();
                        if self.quota.refresh(accounts.clone()){self.app.quota_pending(&accounts);self.quota_at=PollClock::now();}
                    }else{self.app.say(daozai::t!("main.refresh_again_later"));}
                },
                Cmd::QuotaConnected=>{self.quota_sig=None;},
                Cmd::SetAutostart(on)=>{
                    #[cfg(windows)] self.apply_autostart(on);
                },
                Cmd::SetVolume(v)=>{
                    #[cfg(windows)] daozai::system::set_volume(v);
                    self.volume_quiet=PollClock::now();
                },
                Cmd::ToggleMute=>{
                    #[cfg(windows)] daozai::system::toggle_mute();
                    self.volume_quiet=PollClock::now();
                },
                Cmd::Copy(text)=>{ctx.copy_text(text);self.app.say(daozai::t!("main.copied"));},
                Cmd::CopyOtp(text)=>{
                    // 验证码只写系统剪贴板、不打进岛仔自己的剪贴板历史；
                    // copy_history 会带 HISTORY_COPY_FORMAT 标记，监听线程据此跳过记录。
                    #[cfg(windows)]
                    if !daozai::clipboard::copy_history(&text) { ctx.copy_text(text.clone()); }
                    #[cfg(not(windows))]
                    ctx.copy_text(text);
                    self.app.say(daozai::t!("main.copied"));
                },
                Cmd::Notify(title,body,sound)=>{
                    #[cfg(windows)] {
                        if sound==app::NotificationSound::Health {daozai::tray::play_health_sound();}
                        if let Some(tray)=&self.tray {tray.notify(&title,&body,sound==app::NotificationSound::System);}
                    }
                },
                cmd @ (Cmd::RequestNotifications|Cmd::RequestQqNotifications)=>{
                    #[cfg(windows)] {self.app.settings.qq_only=matches!(cmd,Cmd::RequestQqNotifications);self.app.settings.read_notifications=true;self.app.settings.save();self.incoming=None;match daozai::system::connect_with_settings(ctx.clone(),&self.app.settings){Ok(rx)=>{self.incoming=Some(rx);self.app.listener_status="正在请求 Windows 通知权限…".into();},Err(e)=>self.app.listener_status=format!("Windows 未允许读取通知：{}。需要相应的系统权限或应用身份。",e.code())}}
                },
                // 模块关闭时设置项已置灰；万一仍有命令到达，只提示，不为它临时启动服务。
                Cmd::MailSync=>if let Some(mail)=&self.mail {
                    let enabled=self.app.mail_active();
                    let accounts=if enabled{self.app.mail_accounts().to_vec()}else{Vec::new()};
                    mail.sync(&accounts,self.app.settings.mail_interval);
                    self.mail_sig=Some((enabled,self.app.settings.mail_interval,self.app.mail_accounts().to_vec()));
                },
                Cmd::MailTest(account,password)=>match &self.mail {Some(mail)=>mail.test(account,password),None=>self.app.say(MODULE_OFF)},
                Cmd::MailManage(request)=>match &self.mail {Some(mail)=>mail.manage(request),None=>self.app.say(MODULE_OFF)},
                Cmd::CalendarTest(cfg,password)=>match &self.cal {Some(cal)=>cal.test(cfg,password),None=>self.app.say(MODULE_OFF)},
                Cmd::CalendarSync=>match &self.cal {Some(cal)=>cal.sync_now(),None=>self.app.say(MODULE_OFF)},
                #[cfg(windows)]
                Cmd::TestTaskCalendar { config, password, id } => match &self.task_cal {
                    Some(cal) => cal.test_tasks(id, config, password),
                    None => self.app.say(MODULE_OFF),
                },
                #[cfg(windows)]
                Cmd::SyncTaskCalendar(_) => match &self.task_cal {
                    Some(cal) => cal.sync_now(),
                    None => self.app.say(MODULE_OFF),
                },
                Cmd::CalendarMonth(month)=>if let Some(cal)=&self.cal {cal.view_month(month);},
                Cmd::CalendarForget=>{
                    if let Err(error)=daozai::calendar::forget_config(){self.app.say(&error);continue;}
                    if let Some(old)=self.app.forget_calendar(){daozai::calendar::secrets::delete(&old);}
                    if let Some(cal)=&self.cal {
                        let configs=self.app.calendar_configs();
                        cal.configure(configs.clone(),self.app.settings.calendar_auto_sync);
                        self.cal_sig=Some((configs,self.app.settings.calendar_auto_sync));
                    }
                },
                #[cfg(windows)]
                Cmd::SetIslandHotkey { enabled, key } => {
                    let binding = enabled.then_some(key.as_str());
                    let applied = self.native.as_ref().is_some_and(|window| window.set_island_hotkey(binding));
                    self.app.island_hotkey_error = !applied;
                    if applied {
                        self.app.settings.island_hotkey_enabled = enabled;
                        self.app.settings.island_hotkey = key;
                        self.app.settings.save();
                    }
                    ctx.request_repaint_of(egui::ViewportId::ROOT);
                },
                Cmd::Focus => ctx.send_viewport_cmd(egui::ViewportCommand::Focus),
            }
        }


        #[cfg(windows)] let autostart = self.autostart;
        #[cfg(not(windows))] let autostart = false;
        let settings_start=Instant::now();
        self.app.settings_ui(&ctx, autostart);
        self.app.mail_reader_ui(&ctx);
        // 自研渲染循环不执行 egui 的 OpenUrl 命令；渲染层已把网址排到队列，
        // 这里和 Cmd::OpenUrl 用同一条校验/打开路径，保证「反馈设备适配」等链接生效。
        for url in daozai::app::take_open_urls() {
            if let Some(url) = daozai::mail::web_url(&url) {
                if open_path(std::path::Path::new(&url)).is_err() {
                    self.app.say(daozai::t!("main.could_not_open_the_browser_check_your_window"));
                }
            }
        }
        // 设置页在 frame() 之后才把 Cmd::OpenUrl 放进 pending，而 frame() 末尾的
        // cmds.append(&mut self.pending) 已经过去；等下一帧再消费会受主视口重绘
        // 节奏影响，点击「关于岛仔」里的仓库链接看起来像没反应。这里把本帧后段
        // 产生的打开命令立刻执行，其余命令原样留到下一帧。
        let deferred=self.app.take_deferred_cmds();
        let mut rest=Vec::new();
        for cmd in deferred {
            match cmd {
                Cmd::Open(p)=>if let Err(e)=open_path(&p){self.app.say(e);},
                Cmd::OpenUrl(url)=>if let Some(url)=daozai::mail::web_url(&url) {
                    if open_path(std::path::Path::new(&url)).is_err(){
                        self.app.say(daozai::t!("main.could_not_open_the_browser_check_your_window"));
                    }
                },
                other=>rest.push(other),
            }
        }
        self.app.requeue_cmds(rest);
        let settings_cost=settings_start.elapsed();
        #[cfg(windows)] let repaint_after=if self.hidden{Duration::from_secs(1)}else{out.repaint_after};
        #[cfg(not(windows))] let repaint_after=out.repaint_after;
        schedule_repaint(&ctx,repaint_after);
        // 只记慢帧：卡顿反馈时能直接看出是前置、岛体还是设置窗口慢。
        let elapsed=frame_start.elapsed();
        let plugin_cost=Duration::from_micros(daozai::resources::PLUGIN_FRAME_US.load(std::sync::atomic::Ordering::Relaxed) as u64);
        let other_cost=elapsed.saturating_sub(pre_cost+island_cost+settings_cost);
        if elapsed>=Duration::from_millis(60) {
            let (page,open)=self.app.debug_state();
            daozai::resources::append_log(&daozai::model::config_dir().join("diagnostics"),"frames",
                &format!("帧 {:.0} ms｜页面 {}｜展开 {}｜前置 {:.0}｜岛体 {:.0}（插件 {:.1}）｜设置 {:.0}｜其余 {:.0}",
                    elapsed.as_secs_f64()*1000.0,page,open,pre_cost.as_secs_f64()*1000.0,
                    island_cost.as_secs_f64()*1000.0,plugin_cost.as_secs_f64()*1000.0,
                    settings_cost.as_secs_f64()*1000.0,other_cost.as_secs_f64()*1000.0));
        }
        // DAOZAI_FRAME_TRACE：逐帧记间隔与上帧分段，定位动画帧到底耗在哪一段。
        thread_local!{
            static PREVIOUS_FRAME:std::cell::Cell<Option<(Instant,Duration)>>=const{std::cell::Cell::new(None)};
            static PREVIOUS_PARTS:std::cell::Cell<[Duration;4]>=const{std::cell::Cell::new([Duration::ZERO;4])};
        }
        let trace=std::env::var_os("DAOZAI_FRAME_TRACE").is_some();
        let parts=PREVIOUS_PARTS.replace([
            pre_cost,
            settings_cost,
            elapsed.saturating_sub(pre_cost+island_cost+settings_cost),
            update_start.elapsed().saturating_sub(elapsed),
        ]);
        // 立即重绘推进的动画帧也要记（不是只靠 repaint_after 判断）。
        let animating=out.repaint_after<=Duration::from_millis(34)
            || ctx.requested_repaint_last_pass() && trace;
        if trace && animating {
            if let Some((start,logic))=PREVIOUS_FRAME.get() {
                let interval=frame_start.saturating_duration_since(start);
                let (page,open)=self.app.debug_state();
                daozai::resources::append_log(&daozai::model::config_dir().join("diagnostics"),"frames",
                    &format!("间隔 {:.0} ms｜页面 {}｜展开 {}｜上帧逻辑 {:.1}（前置 {:.1}、设置窗口 {:.1}、其余 {:.1}、材质与提醒 {:.1}）｜逻辑之外 {:.1}｜本帧岛体 {:.1}（插件 {:.1}）｜本帧前置：{}｜过渡 {} 交互起点 {} 兼容 {}",
                        interval.as_secs_f64()*1000.0,page,open,logic.as_secs_f64()*1000.0,
                        parts[0].as_secs_f64()*1000.0,parts[1].as_secs_f64()*1000.0,parts[2].as_secs_f64()*1000.0,parts[3].as_secs_f64()*1000.0,
                        interval.saturating_sub(logic).as_secs_f64()*1000.0,
                        island_cost.as_secs_f64()*1000.0,plugin_cost.as_secs_f64()*1000.0,pre_parts,
                        out.animating,ctx.requested_repaint_last_pass(),self.app.render_compat_running));
            }
        }
        PREVIOUS_FRAME.set(Some((frame_start,elapsed)));
    }
}

impl eframe::App for Shell {
    fn raw_input_hook(&mut self,ctx:&egui::Context,input:&mut egui::RawInput) {
        if input.viewport_id!=egui::ViewportId::ROOT {return;}
        let was_passthrough = self.app.mouse_passthrough();
        self.poll_tray(ctx);
        self.app.filter_todo_input(input);
        self.app.filter_mouse_passthrough_input(input);
        if !was_passthrough && self.app.mouse_passthrough() {
            ctx.input_mut(|state| state.pointer = Default::default());
            #[cfg(windows)]
            if let Some(native) = &mut self.native { native.release_pointer_input(); }
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // D3D11 + DirectComposition 是逐像素 alpha：清屏必须全透明。
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }


}

// ---------------- 额度线程对齐 ----------------

/// 额度线程只关心总开关和账号身份；别名、置顶只影响显示，改了不重新查询。
/// `enabled` 是生效的开关：AI 额度模块开启且额度设置里打开。
fn quota_sig(enabled:bool,config:&daozai::quota::Config)->(bool,Vec<daozai::quota::Account>){
    (enabled,config.accounts.iter().cloned().map(|mut a|{a.alias.clear();a.pinned=false;a}).collect())
}

/// 与 `quota_sig(enabled,config)==*known` 等价，但每帧调用时不复制账号。
fn quota_sig_matches(known:&(bool,Vec<daozai::quota::Account>),enabled:bool,config:&daozai::quota::Config)->bool{
    known.0==enabled && known.1.len()==config.accounts.len() && known.1.iter().zip(&config.accounts).all(|(known,current)|{
        // 不用 `..`：账号新增字段时这里会编译失败，提醒决定新字段是否需要重新查询。
        let daozai::quota::Account{id,provider,alias:_,source,slot,enabled,pinned:_}=current;
        known.id==*id && known.provider==*provider && known.source==*source && known.slot==*slot && known.enabled==*enabled
    })
}

#[cfg(test)]
mod quota_sig_tests {
    use super::*;
    use daozai::quota::{Account,Config};

    fn account(id:&str)->Account{
        Account{id:id.into(),provider:daozai::quota::Provider::Claude,alias:"工作".into(),source:"a.json".into(),slot:None,enabled:true,pinned:false}
    }

    #[test]
    fn matching_without_copy_agrees_with_the_copied_signature(){
        // Config 有 pub(crate) 字段，bin 侧不能用 ..Default::default() 结构体更新语法。
        let mut config=Config::default();
        config.accounts=vec![account("a"),account("b")];
        let known=quota_sig(true,&config);
        assert!(quota_sig_matches(&known,true,&config));
        let mut display_only=config.clone();display_only.accounts[0].alias="改名".into();display_only.accounts[1].pinned=true;
        assert!(quota_sig_matches(&known,true,&display_only),"改别名、置顶不应重新查询");
        assert_eq!(quota_sig(true,&display_only),known);
        let changes:[fn(&mut Config);6]=[
            |c|c.enabled=false,
            |c|c.accounts[1].enabled=false,
            |c|c.accounts[0].source="b.json".into(),
            |c|c.accounts[0].slot=Some("org".into()),
            |c|{c.accounts.pop();},
            |c|c.accounts.swap(0,1),
        ];
        for change in changes {
            let mut changed=config.clone();change(&mut changed);
            assert!(!quota_sig_matches(&known,changed.enabled,&changed));
            assert_ne!(quota_sig(changed.enabled,&changed),known,"两种判断必须一致");
        }
        assert!(!quota_sig_matches(&known,false,&config),"关闭 AI 额度模块后应停止查询");
    }
}

// ---------------- 系统信息 ----------------

fn schedule_repaint(ctx:&egui::Context,interval:Duration){
    // egui 0.37 不再预减一帧：直接传目标间隔，别再补 predicted_dt。
    ctx.request_repaint_after(interval);
}

#[cfg(test)]
mod repaint_tests {
    use super::*;

    fn scheduled_delay(interval:Duration,immediate:bool)->Duration{
        let ctx=egui::Context::default();
        let mut delay=Duration::ZERO;
        for frame in 0..4 {
            let mut output=ctx.run_ui(egui::RawInput{time:Some(frame as f64),predicted_dt:1.0/60.0,..Default::default()}, |ui|{
                if immediate{ui.ctx().request_repaint();}
                schedule_repaint(&ctx,interval);
            });
            delay=output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            output.textures_delta.clear();
        }
        delay
    }

    #[test]
    fn background_repaint_keeps_the_requested_frame_interval(){
        for fps in [60.0,30.0,20.0,10.0,1.0] {
            let interval=Duration::from_secs_f64(1.0/fps);
            let actual=scheduled_delay(interval,false);
            assert!(actual.abs_diff(interval)<Duration::from_micros(1),"目标 {fps} 帧不应被提前唤醒：{actual:?}");
        }
    }

    #[test]
    fn interaction_and_service_events_still_repaint_immediately(){
        assert_eq!(scheduled_delay(Duration::from_secs(1),true),Duration::ZERO);
    }
}

#[cfg(windows)]
fn local_now() -> (String, String, String) {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let st = unsafe { GetLocalTime() };
    let wd = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];
    (
        format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond),
        format!("{:04}-{:02}-{:02}", st.wYear, st.wMonth, st.wDay),
        format!("{}月{}日 {}", st.wMonth, st.wDay, wd[(st.wDayOfWeek as usize).min(6)]),
    )
}

#[cfg(not(windows))]
fn local_now() -> (String, String, String) {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (h, m, s) = ((secs / 3600) % 24, (secs / 60) % 60, secs % 60);
    (format!("{h:02}:{m:02}:{s:02}"), "1970-01-01".into(), "1月1日 周四".into())
}

#[cfg(windows)]
fn read_power() -> (Option<u8>, bool) {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut st = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut st) }.is_ok() {
        let pct = if st.BatteryLifePercent == 255 { None } else { Some(st.BatteryLifePercent) };
        (pct, st.ACLineStatus == 1)
    } else {
        (None, false)
    }
}

#[cfg(not(windows))]
fn read_power() -> (Option<u8>, bool) {
    (None, true)
}

#[cfg(windows)]
fn cursor_physical() -> Option<(i32, i32)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok()?;
    Some((p.x, p.y))
}

#[cfg(windows)]
fn cursor_logical(ppp: f32) -> Option<(f32, f32)> {
    cursor_physical().map(|(x, y)| (x as f32 / ppp, y as f32 / ppp))
}

#[cfg(not(windows))]
fn cursor_logical(_ppp: f32) -> Option<(f32, f32)> {
    None
}

#[cfg(windows)]
fn open_path(p: &std::path::Path)->Result<(),String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{ShellExecuteExW,SHOpenWithDialog,SHELLEXECUTEINFOW,OPENASINFO,SEE_MASK_FLAG_NO_UI,OAIF_EXEC};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let mut wide: Vec<u16> = p.as_os_str().encode_wide().collect();
    wide.push(0);
    let mut info=SHELLEXECUTEINFOW{cbSize:std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,fMask:SEE_MASK_FLAG_NO_UI,lpVerb:windows::core::w!("open"),lpFile:PCWSTR(wide.as_ptr()),nShow:SW_SHOWNORMAL.0,..Default::default()};
    open_path_result(p,unsafe{ShellExecuteExW(&mut info)},||unsafe{
        SHOpenWithDialog(None,&OPENASINFO{pcszFile:PCWSTR(wide.as_ptr()),oaifInFlags:OAIF_EXEC,..Default::default()})
    })
}

#[cfg(windows)]
fn open_path_result(p:&std::path::Path,result:windows::core::Result<()>,choose:impl FnOnce()->windows::core::Result<()>)->Result<(),String>{
    use windows::Win32::Foundation::{ERROR_CANCELLED,ERROR_NO_ASSOCIATION};
    let result=match result{
        Err(error) if error.code()==windows::core::HRESULT::from_win32(ERROR_NO_ASSOCIATION.0)&&p.is_file()=>choose(),
        other=>other,
    };
    match result{
        Err(error) if error.code()==windows::core::HRESULT::from_win32(ERROR_CANCELLED.0)=>Ok(()),
        other=>other.map_err(|_|"无法打开，请检查文件位置和默认应用".into()),
    }
}

/// 在资源管理器里定位到文件（选中它），但不执行文件本体。
/// 与 open_path（关于页「打开本地数据目录」）一样走 ShellExecuteEx：
/// 之前的 explorer.exe /select + Command::spawn 在当前会话完整性/令牌下会静默失败，
/// 点「打开」没反应。参数用 `explorer.exe /select,<path>`，ShellExecuteEx 启动。
#[cfg(windows)]
fn reveal_path(p: &std::path::Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{ShellExecuteExW, SHELLEXECUTEINFOW, SEE_MASK_FLAG_NO_UI};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let explorer = std::env::var_os("SystemRoot")
        .map(|root| std::path::PathBuf::from(root).join("System32").join("explorer.exe"))
        .unwrap_or_else(|| std::path::PathBuf::from("explorer.exe"));
    // /select 开关在引号外，路径整体加引号；ShellExecuteEx 会正确拆分参数。
    let arg = format!("/select,\"{}\"", p.display());
    let exe_wide: Vec<u16> = explorer.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let arg_wide: Vec<u16> = arg.encode_utf16().chain(std::iter::once(0)).collect();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(exe_wide.as_ptr()),
        lpParameters: PCWSTR(arg_wide.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    match unsafe { ShellExecuteExW(&mut info) } {
        Ok(()) => Ok(()),
        Err(_) => {
            // 定位失败时至少打开父目录，不让「打开」按钮完全没反应。
            let parent = p.parent().unwrap_or(p);
            open_path(parent)
        }
    }
}

#[cfg(not(windows))]
fn reveal_path(_p: &std::path::Path) -> Result<(), String> { Ok(()) }

#[cfg(not(windows))]
fn open_path(_p: &std::path::Path)->Result<(),String> {Ok(())}

#[cfg(all(test,windows))]
mod open_path_tests {
    use super::*;
    use windows::Win32::Foundation::{ERROR_ACCESS_DENIED,ERROR_CANCELLED,ERROR_FILE_NOT_FOUND,ERROR_NO_ASSOCIATION};
    fn error(code:windows::Win32::Foundation::WIN32_ERROR)->windows::core::Error{windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(code.0))}

    #[test]
    fn unassociated_files_offer_open_with_and_cancellation_is_normal(){
        let path=std::env::temp_dir().join(format!("岛仔 无关联-{}.daozai-open-test",std::process::id()));
        std::fs::write(&path,b"fixture").unwrap();
        for cancel in [false,true]{
            let mut chosen=false;
            let result=open_path_result(&path,Err(error(ERROR_NO_ASSOCIATION)),||{chosen=true;if cancel{Err(error(ERROR_CANCELLED))}else{Ok(())}});
            std::fs::remove_file(&path).unwrap();
            assert!(chosen,"文件没有默认关联时应提供系统打开方式");
            assert_eq!(result,Ok(()),"用户取消选择不应显示打开失败");
            if !cancel{std::fs::write(&path,b"fixture").unwrap();}
        }
    }

    #[test]
    fn default_apps_urls_and_other_errors_never_open_the_file_picker(){
        let file=std::env::temp_dir().join(format!("daozai-open-errors-{}",std::process::id()));
        std::fs::write(&file,b"fixture").unwrap();
        for result in [Ok(()),Err(error(ERROR_ACCESS_DENIED)),Err(error(ERROR_FILE_NOT_FOUND))]{
            let success=result.is_ok();
            let actual=open_path_result(&file,result,||panic!("已有默认程序或其他打开错误不应弹出选择器"));
            assert_eq!(actual.is_ok(),success);
        }
        assert!(open_path_result(&file,Err(error(ERROR_NO_ASSOCIATION)),||Err(error(ERROR_ACCESS_DENIED))).is_err(),"选择器失败应保留错误提示");
        std::fs::remove_file(file).unwrap();
        for (path,result,success) in [
            ("https://example.com",Ok(()),true),
            ("https://example.com",Err(error(ERROR_NO_ASSOCIATION)),false),
            ("missing.daozai-open-test",Err(error(ERROR_NO_ASSOCIATION)),false),
            ("missing.daozai-open-test",Err(error(ERROR_FILE_NOT_FOUND)),false),
            ("blocked.daozai-open-test",Err(error(ERROR_ACCESS_DENIED)),false),
        ]{
            let actual=open_path_result(std::path::Path::new(path),result,||panic!("非文件关联问题不能弹出打开方式"));
            assert_eq!(actual.is_ok(),success);
        }
    }
}

// 内存剖析的全局分配器：必须挂在 crate 根，Profiler 才拦得到分配
// （放函数体内虽然能编译，语义上仍全局生效，但为了可读性放这里）。
#[cfg(feature = "memprof")]
#[global_allocator]
static MEMPROF_ALLOC: dhat::Alloc = dhat::Alloc;

fn main() -> std::process::ExitCode {
    // 浏览器扩展桥宿主已拆成独立二进制 daozai-bridge.exe（见 src/bin/daozai-bridge），
    // 不再复用本 exe，这里直接进入主程序。
    diagnostics::install();
    // 本地 MCP stdio 入口：作为独立子进程被 AI 客户端拉起，只转发有类型请求给运行中的岛仔。
    #[cfg(windows)]
    if std::env::args_os().nth(1).is_some_and(|arg| arg == "--mcp") {
        return match daozai::mcp::run_stdio() {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("岛仔 MCP：{error}");
                std::process::ExitCode::FAILURE
            }
        };
    }
    // 收集诊断：在单实例检查、创建窗口和初始化显卡之前处理，岛仔启动即崩溃、卡死时也能用。
    #[cfg(windows)]
    if daozai::diagnostics_tool::requested(std::env::args()) {
        return match daozai::diagnostics_tool::run(&daozai::model::config_dir()) {
            Ok(_) => std::process::ExitCode::SUCCESS,
            Err(error) => {diagnostics::report("诊断收集未完成。", &error); std::process::ExitCode::FAILURE}
        };
    }
    // 内存剖析（--features memprof）：Profiler 在 run() 里创建、run() 返回后 Drop，
    // 写 dhat-heap.json 并挪进 data\diagnostics。不能用 taskkill /F（不走 Drop 没有报告），
    // 配合 DAOZAI_MEMPROF_EXIT=<秒> 让 Shell 自己发 ViewportCommand::Close 优雅退出。
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            diagnostics::report("岛仔启动或运行失败。", &error.to_string());
            std::process::ExitCode::FAILURE
        }
    }
}

/// 第二个进程该让现有实例做什么：只有显式参数才打开具体窗口；
/// 开机自启（`--boot`）和无参数启动一律只唤醒岛体。
#[cfg(windows)]
fn duplicate_activation(args: impl Iterator<Item = String>) -> daozai::tray::Activation {
    let mut action = daozai::tray::Activation::Show;
    for arg in args {
        match arg.as_str() {
            "--settings" | "--maa" => action = daozai::tray::Activation::Settings,
            "--calendar" => action = daozai::tray::Activation::Calendar,
            _ => {}
        }
    }
    action
}

fn run() -> eframe::Result<()> {
    // 自动重启或「立即重启」拉起的新进程：先等旧进程退出，再做单实例检查。
    diagnostics::wait_for_previous_instance();
    // 单实例（与原版同名互斥体）
    #[cfg(windows)]
    if !daozai::tray::single_instance() {
        let action = duplicate_activation(std::env::args().skip(1));
        if !daozai::tray::activate_existing(action) {
            diagnostics::report("岛仔已在运行，但暂时无法打开窗口。\n请稍后重试；若仍无法打开，请在任务管理器的“详细信息”中结束 daozai.exe 后重试。", "已有实例可能正在启动或已无响应。请稍后重试；若仍无法打开，请在任务管理器的“详细信息”中结束 daozai.exe，再重新启动。");
        }
        diagnostics::duplicate_launch(match action {
            daozai::tray::Activation::Settings => "打开设置",
            daozai::tray::Activation::Calendar => "打开日历",
            daozai::tray::Activation::Show => "唤醒岛体",
        });
        return Ok(());
    }
    #[cfg(windows)]
    std::thread::spawn(daozai::record_install_size);
    diagnostics::startup("初始化图形窗口");
    let viewport = egui::ViewportBuilder::default()
        .with_title("岛仔").with_icon(daozai::theme::app_icon())
        .with_inner_size([app::CANVAS_W, app::WIN_H])
        .with_decorations(false)
        .with_transparent(true)
        .with_active(false)
        .with_resizable(false)
        .with_taskbar(false)
        .with_always_on_top()
        .with_visible(false);
    let _opts = eframe::NativeOptions { viewport, ..Default::default() };
    // 启动期快照：设置页用它与当前 settings 比较，判断"改了但未重启"以显示立即重启按钮。
    // DGPU 偏好是产品设置；选卡逻辑目前由 D3D11 运行时决定（见 d3d11/runtime.rs）。
    let boot = daozai::model::Settings::load();
    // 注意：必须用 --profile memprof 构建（带符号，Rust 帧才能符号化）；taskkill /F 没有报告。
    #[cfg(feature = "memprof")]
    let memprof = {
        let path=daozai::model::config_dir().join("diagnostics").join("dhat-heap.json");
        dhat::Profiler::builder().file_name(path).build()
    };
    #[cfg(windows)]
    { winit_runner::run(boot.liquid_prefer_dgpu).map_err(|e| eframe::Error::AppCreation(Box::new(std::io::Error::other(e.to_string())))) }
    #[cfg(not(windows))]
    {
        let _ = _opts;
        Err(eframe::Error::AppCreation(Box::new(std::io::Error::other("非 Windows 无自绘栈"))))
    }
}
