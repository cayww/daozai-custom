//! 自动检查正式版更新，下载与安装由用户确认。
use eframe::egui;
use std::{io::{Read, Write}, path::PathBuf, sync::{mpsc::{self, Receiver}, Arc, Mutex, atomic::{AtomicBool, Ordering}}, time::{Duration, Instant}};

const REPOSITORY: &str = "https://github.com/cayww/daozai-custom";
const API: &str = "https://api.github.com/repos/cayww/daozai-custom/releases/latest";
// Gitee 镜像：仓库必须公开，raw 清单与 release 附件需免登录可下载。
// 正式版优先 GitHub；GitHub 检查/下载失败时才走这里，且同一 ZIP 必须通过同一 SHA-256 校验。
const GITEE_REPO: &str = "https://gitee.com/ireinasuki/daozai-custom";
// 用 main 而非 master：Gitee 仓库初始分支是 main，raw 服务只对实际存在的分支
// 生成到 raw.giteeusercontent.com 的重定向；写 master 会得到 404，回退路径失效。
const GITEE_MANIFEST: &str = "https://gitee.com/ireinasuki/daozai-custom/raw/main/updates/latest.json";
const GITEE_RELEASES: &str = "https://gitee.com/ireinasuki/daozai-custom/releases";
const MAX_METADATA: usize = 256 * 1024;
const RELEASES: &str = "https://github.com/cayww/daozai-custom/releases/latest";
const STARTUP_WINDOW: Duration = Duration::from_secs(10);
// 常规检查间隔 1 小时：单次只是一次几 KB 的 HTTPS 请求 + 一个短命线程，
// 空闲期只有时间戳比较，不会常驻轮询占 CPU。
const CHECK_INTERVAL: Duration = Duration::from_secs(3600);
const RETRY_INTERVAL: Duration = Duration::from_secs(3600);
const MANUAL_INTERVAL: Duration = Duration::from_secs(30);
/// 这些历史版本只引导用户去浏览器下载安装包覆盖安装：
/// 应用内更新脚本是「旧版本自带的」，当更新程序本身有改动时旧脚本无法处理新文件，
/// v1.5.1 是唯一一次这类例外（更新脚本加入 -NoRestart、新增 Codex 适配器替换）。
/// 从 v1.5.2 起更新脚本未再变动，一律可用应用内更新；不要把新版本加进这里。
const BROWSER_ONLY_VERSIONS: &[&str] = &["v1.5.1"];

fn browser_only(tag: &str) -> bool { BROWSER_ONLY_VERSIONS.contains(&tag) }
/// 自动更新仅在 Windows 正式版可用（测试构建关闭，避免干扰测试）。
pub(crate) const AUTO_UPDATE_AVAILABLE: bool = cfg!(all(windows, not(debug_assertions))) && option_env!("DAOZAI_TEST_BUILD").is_none();
/// 历史文件结构版本：追加 etag/last-modified 之后必须让旧状态立即到期，
/// 否则从 24 小时间隔的旧版本升级上来，下一次自动检查要等到明天。
const HISTORY_SCHEMA: i64 = 2;
#[cfg(windows)]
const INSTALL_PREPARE_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Debug)]
struct Release { version: String, notes: String, page: String, package: Option<Package> }
#[derive(Clone, Debug)]
pub(crate) struct Package { pub(crate) url: String, pub(crate) size: u64, pub(crate) hash: String }
enum Event {
    Checked(Result<Option<Release>, String>),
    /// GitHub 建议：把 ETag / Last-Modified 存下来做条件请求，304 不消耗配额；
    /// 限流时按 Retry-After / X-RateLimit-Reset 退避。
    Headers(CheckHeaders),
    Progress(f32), Ready(DownloadedUpdate), Installed, Failed(String),
}

/// 已下载并校验的更新包目录；Drop 时自动清理未安装的缓存。
struct DownloadedUpdate(PathBuf);

impl DownloadedUpdate {
    fn install(mut self, restart: bool) -> Result<(), String> {
        launch_installer(&self.0, restart)?;
        // 安装脚本接管目录并在成功后清理。
        self.0.clear();
        Ok(())
    }
}

impl Drop for DownloadedUpdate {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() { let _ = std::fs::remove_dir_all(&self.0); }
    }
}

/// 自动更新下载完成后的暂存：用户从托盘退出时安装（不自动重启），或在更新弹窗点「立即安装并重启」。
#[derive(Clone, Default)]
pub(crate) struct ExitAction(Arc<Mutex<Option<DownloadedUpdate>>>);

impl ExitAction {
    pub(crate) fn apply(&self) {
        let update = self.0.lock().unwrap().take();
        if let Some(update) = update {
            if let Err(error) = update.install(false) {
                crate::resources::append_log(&crate::model::config_dir().join("diagnostics"), "updates",
                    &format!("{} 托盘退出时无法启动更新程序：{error}", chrono::Utc::now().timestamp()));
            }
        }
    }
}

#[derive(Clone, Default)]
struct CheckHeaders {
    etag: Option<String>,
    last_modified: Option<String>,
    retry_after: Option<Duration>,
}

#[derive(Default)]
pub(crate) struct State {
    rx: Option<Receiver<Event>>,
    result: Option<Result<Option<Release>, String>>,
    cancel: Option<Arc<AtomicBool>>,
    progress: f32,
    message: String,
    dialog_open: bool,
    focus_requested: bool,
    logo: Option<egui::TextureHandle>,
    startup_check_until: Option<Instant>,
    /// 自动检查的到期时刻：从 update-check.json 的下次检查时间恢复，每次检查后重排。
    /// 和 startup_check_until 分开，避免进程长期不重启时永远不再检查。
    next_auto_check: Option<Instant>,
    manual_check_after: Option<Instant>,
    automatic_check_until: Option<Instant>,
    notified_version: Option<String>,
    etag: Option<String>,
    last_modified: Option<String>,
    pending_retry_after: Option<Duration>,
    history_path: Option<PathBuf>,
    /// 自动更新开关（None=尚未配置，Some(false)=关闭，Some(true)=开启）：
    /// 开启后自动检查并在后台下载更新，下载完成后暂存，等用户从托盘退出时安装或在弹窗点安装。
    /// 由 Settings 在启动时和开关变化时注入，权威源在 Settings。
    auto_update: Option<bool>,
    /// 后台自动下载进行中（与用户在弹窗里手动点「下载并安装」区分）。
    background_download: bool,
    /// 后台下载完成、等待用户安装的更新包。
    staged: ExitAction,
    /// 安装脚本已就绪，等外壳摘托盘并退出（本地自绘栈不处理 ViewportCommand::Close）。
    exit_requested: bool,
    /// 弹窗里的链接改走 Cmd::OpenUrl（自绘栈不转发 egui 的 OpenUrl 平台命令）。
    pending_cmds: Vec<crate::app::Cmd>,
}

impl Drop for State {
    fn drop(&mut self) {
        if let Some(cancel) = &self.cancel { cancel.store(true, Ordering::Relaxed); }
        self.staged.0.lock().unwrap().take();
    }
}

impl State {
    /// 注入自动更新开关（Settings 是权威源）。
    pub(crate) fn set_auto_update(&mut self, enabled: bool) {
        self.configure_auto_update(enabled && AUTO_UPDATE_AVAILABLE);
    }

    fn configure_auto_update(&mut self, enabled: bool) {
        if self.auto_update == Some(enabled) { return; }
        // 首次读取设置沿用上次检查时间，手动打开则立即检查。
        if enabled && self.auto_update == Some(false) { self.next_auto_check = None; }
        self.auto_update = Some(enabled);
        if enabled { self.startup_check_until = None; }
        else {
            if self.automatic_check_until.take().is_some() { self.rx = None; }
            if self.background_download {
                if let Some(cancel) = &self.cancel { cancel.store(true, Ordering::Relaxed); }
            }
            if self.staged.0.lock().unwrap().take().is_some() { self.message.clear(); }
        }
    }

    pub(crate) fn exit_action(&self) -> ExitAction { self.staged.clone() }

    fn staged_ready(&self) -> bool { self.staged.0.lock().unwrap().is_some() }

    fn automatic_wait(&self, now: Instant) -> Option<Duration> {
        (self.auto_update == Some(true) && self.rx.is_none() && !self.staged_ready())
            .then(|| self.next_auto_check.map(|due| due.saturating_duration_since(now)).unwrap_or_default())
    }

    /// 启动下载；后台自动更新与弹窗手动下载共用同一条下载线程。
    fn start_download(&mut self, ctx: &egui::Context, release: &Release, background: bool) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        self.background_download = background;
        self.progress = 0.0;
        self.message.clear();
        let ctx = ctx.clone();
        let release = release.clone();
        std::thread::spawn(move || {
            let event = match download(&release, &tx, &cancel) {
                Ok(work) => Event::Ready(DownloadedUpdate(work)),
                Err(error) => Event::Failed(error),
            };
            let _ = tx.send(event);
            ctx.request_repaint();
        });
    }

    fn install_now(&mut self, ctx: &egui::Context, update: DownloadedUpdate) {
        let (tx, rx) = mpsc::channel(); self.rx = Some(rx);
        self.message = crate::t!("updates.preparing_to_restart").into();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let event = match update.install(true) { Ok(()) => Event::Installed, Err(error) => Event::Failed(error) };
            let _ = tx.send(event); ctx.request_repaint();
        });
    }

    pub(crate) fn load(path: PathBuf, auto_update: bool) -> Self {
        let mut state = Self::default();
        state.auto_update = Some(auto_update && AUTO_UPDATE_AVAILABLE);
        // 兼容旧的 [next, notified_version] 两元素格式；新格式追加 etag / last-modified。
        let history: serde_json::Value = std::fs::read(&path).ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let array = history.as_array();
        let next = array.and_then(|a| a.first()).and_then(|v| v.as_i64()).unwrap_or_default();
        let notified_version = array.and_then(|a| a.get(1)).and_then(|v| v.as_str()).map(str::to_owned);
        let etag = array.and_then(|a| a.get(2)).and_then(|v| v.as_str()).map(str::to_owned);
        let last_modified = array.and_then(|a| a.get(3)).and_then(|v| v.as_str()).map(str::to_owned);
        let schema = array.and_then(|a| a.get(4)).and_then(|v| v.as_i64()).unwrap_or_default();
        let legacy = schema != HISTORY_SCHEMA;
        let now_unix = chrono::Utc::now().timestamp();
        // 旧格式立即检查并清掉已通知标记，避免"设置里查过一次就永远不再提醒"。
        let next = if legacy { 0 } else { next };
        let notified_version = if legacy { None } else { notified_version };
        let wait = if next > now_unix { (next - now_unix) as u64 } else { 0 };
        state.next_auto_check = Some(Instant::now() + Duration::from_secs(wait));
        // 自动更新开启时由 automatic_wait 立即/按期检查；关闭时只在启动窗口内检查一次用于提醒。
        if option_env!("DAOZAI_TEST_BUILD").is_none() && next <= now_unix && state.auto_update != Some(true) {
            state.startup_check_until = Some(Instant::now() + STARTUP_WINDOW);
        }
        state.notified_version = notified_version;
        state.etag = etag;
        state.last_modified = last_modified;
        state.history_path = Some(path);
        state
    }

    fn remember_check(&mut self, delay: Duration) {
        // 运行期轮询至少隔 RETRY_INTERVAL 再排，避免「错过启动窗口」的 ZERO 延迟
        // 在同一进程里变成每帧网络请求；ZERO 只用于让下次启动立刻重试。
        let runtime_delay = if delay.is_zero() { RETRY_INTERVAL } else { delay };
        self.next_auto_check = Some(Instant::now() + runtime_delay);
        let Some(path) = &self.history_path else { return };
        let next = chrono::Utc::now().timestamp() + delay.as_secs() as i64;
        if let Some(parent) = path.parent() {
            if std::fs::create_dir_all(parent).is_err() { return; }
        }
        if let Ok(bytes) = serde_json::to_vec(&(next, &self.notified_version, &self.etag, &self.last_modified, HISTORY_SCHEMA)) {
            let _ = crate::model::atomic_write(path, &bytes);
        }
    }

    fn take_startup_check(&mut self, now: Instant) -> Option<Instant> {
        self.startup_check_until.take().filter(|until| now < *until)
    }

    fn manual_wait(&self) -> Duration {
        self.manual_check_after.map(|t| t.saturating_duration_since(Instant::now())).unwrap_or_default()
    }

    fn begin_check(&mut self, ctx: &egui::Context, automatic_until: Option<Instant>, load: impl FnOnce() -> Result<Option<Release>, String> + Send + 'static) -> bool {
        if self.rx.is_some() || self.staged_ready() || (automatic_until.is_none() && !self.manual_wait().is_zero()) { return false; }
        let (tx, rx) = mpsc::channel(); self.rx = Some(rx); self.automatic_check_until = automatic_until;
        self.message.clear(); self.result = None; self.dialog_open = false; self.focus_requested = false;
        let ctx = ctx.clone();
        std::thread::spawn(move || { let _ = tx.send(Event::Checked(load())); ctx.request_repaint(); });
        true
    }

    /// 带 GitHub 条件请求头的一次检查。头部事件先入队，结果事件后入队，
    /// poll 会先更新缓存再处理响应，保证 304/限流后下一次请求带上正确头。
    fn begin_check_with_headers(&mut self, ctx: &egui::Context, automatic_until: Option<Instant>, load: impl FnOnce(CheckHeaders) -> (Result<Option<Release>, String>, CheckHeaders) + Send + 'static) -> bool {
        if self.rx.is_some() || self.staged_ready() || (automatic_until.is_none() && !self.manual_wait().is_zero()) { return false; }
        let (tx, rx) = mpsc::channel(); self.rx = Some(rx); self.automatic_check_until = automatic_until;
        self.message.clear(); self.result = None; self.dialog_open = false; self.focus_requested = false;
        let ctx = ctx.clone();
        let headers = CheckHeaders { etag: self.etag.clone(), last_modified: self.last_modified.clone(), retry_after: None };
        std::thread::spawn(move || {
            let (result, headers) = load(headers);
            let _ = tx.send(Event::Headers(headers));
            let _ = tx.send(Event::Checked(result));
            ctx.request_repaint();
        });
        true
    }

    pub(crate) fn poll(&mut self, ctx: &egui::Context) {
        loop {
            let event = match self.rx.as_ref().map(|rx| rx.try_recv()) {
                Some(Ok(event)) => event,
                Some(Err(mpsc::TryRecvError::Disconnected)) => {
                    self.rx = None; self.cancel = None;
                    if self.automatic_check_until.take().is_some() || self.background_download { self.remember_check(RETRY_INTERVAL); }
                    self.background_download = false;
                    self.message = crate::t!("updates.the_update_was_interrupted_try_again").into(); break;
                }
                _ => break,
            };
            match event {
                Event::Headers(headers) => {
                    self.etag = headers.etag;
                    self.last_modified = headers.last_modified;
                    self.pending_retry_after = headers.retry_after;
                }
                Event::Checked(result) => {
                    let automatic_until = self.automatic_check_until.take();
                    let now = Instant::now();
                    self.manual_check_after = Some(now + MANUAL_INTERVAL);
                    let new_notice = matches!(&result, Ok(Some(release)) if self.notified_version.as_deref() != Some(release.version.as_str()));
                    // 自动更新开启且这次是自动检查：有新版本就直接后台下载（不弹窗），
                    // 下载完成后暂存，等用户从托盘退出时安装或在弹窗点「立即安装并重启」。
                    let automatic = automatic_until.is_some() && self.auto_update == Some(true);
                    let download = automatic && matches!(&result, Ok(Some(release)) if release.package.is_some());
                    self.dialog_open = !automatic && matches!(&result, Ok(Some(_)))
                        && automatic_until.is_none_or(|until| now < until && new_notice);
                    self.focus_requested = self.dialog_open;
                    if self.dialog_open { if let Ok(Some(release)) = &result { self.notified_version = Some(release.version.clone()); } }
                    // 错过启动时段的新版留在设置里，下次启动时可以再提醒。
                    let delay = if let Some(retry) = self.pending_retry_after.take() { retry }
                        else if result.is_err() || download { RETRY_INTERVAL }
                        else if !automatic && new_notice && !self.dialog_open { Duration::ZERO }
                        else { CHECK_INTERVAL };
                    self.remember_check(delay);
                    self.rx = None;
                    if download {
                        if let Ok(Some(release)) = &result {
                            self.message = crate::t!("updates.automatic_update_downloading_the_new_version").into();
                            self.start_download(ctx, release, true);
                        }
                    }
                    self.result = Some(result);
                }
                Event::Progress(value) => self.progress = value,
                Event::Failed(message) => {
                    if self.background_download {
                        let canceled = self.cancel.as_ref().is_some_and(|cancel| cancel.load(Ordering::Relaxed));
                        self.remember_check(if canceled { CHECK_INTERVAL } else { RETRY_INTERVAL });
                    }
                    self.background_download = false;
                    self.message = message; self.rx = None; self.cancel = None;
                }
                Event::Ready(update) => {
                    let background = std::mem::take(&mut self.background_download);
                    self.rx = None;
                    if self.cancel.take().is_some_and(|cancel| cancel.load(Ordering::Relaxed)) {
                        if background { self.remember_check(CHECK_INTERVAL); }
                        self.message = crate::t!("updates.download_canceled").into();
                        continue;
                    }
                    if background {
                        if self.auto_update == Some(true) {
                            *self.staged.0.lock().unwrap() = Some(update);
                            self.message = crate::t!("updates.update_ready_install_on_tray_exit").into();
                        }
                    } else {
                        self.install_now(ctx, update);
                    }
                }
                Event::Installed => {
                    self.rx = None;
                    // 本地自绘栈不处理 ViewportCommand::Close：交给外壳走摘托盘 + exit。
                    self.exit_requested = true;
                }
            }
        }
        if !cfg!(test) {
            let now = Instant::now();
            if self.auto_update == Some(true) {
                if let Some(wait) = self.automatic_wait(now) {
                    if wait.is_zero() { self.begin_check_with_headers(ctx, Some(now + STARTUP_WINDOW), check_with_headers); }
                    else { ctx.request_repaint_after(wait); }
                }
            } else if let Some(until) = self.take_startup_check(now) {
                self.begin_check_with_headers(ctx, Some(until), check_with_headers);
            }
        }
        if self.rx.is_some() && self.automatic_check_until.is_none() { ctx.request_repaint_after(Duration::from_millis(100)); }
    }

    pub(crate) fn ui(&mut self, ui: &mut egui::Ui) {
        let wait = self.manual_wait();
        let staged = self.staged_ready();
        if ui.add_enabled(self.rx.is_none() && !staged && wait.is_zero(), egui::Button::new(crate::t!("updates.check_for_updates"))).clicked() {
            self.begin_check(ui.ctx(), None, check);
        }
        match &self.result {
            Some(Ok(Some(release))) => {
                if ui.button(crate::t!("updates.version_available_view_update", arg0 = release.version)).clicked() {
                    self.dialog_open = true; self.focus_requested = true;
                }
                if release.package.is_none() {
                    if ui.link(crate::t!("updates.this_version_requires_browser_download")).clicked() {
                        self.pending_cmds.push(crate::app::Cmd::OpenUrl(release.page.clone()));
                    }
                    ui.weak(crate::t!("updates.browser_install_recommended_when_updater_changed"));
                }
            }
            Some(Ok(None)) => { ui.label(crate::t!("updates.you_have_the_latest_version")); }
            Some(Err(message)) => {
                ui.label(message);
                if ui.link("GitHub").clicked() { self.pending_cmds.push(crate::app::Cmd::OpenUrl(RELEASES.into())); }
                if ui.link("Gitee").clicked() { self.pending_cmds.push(crate::app::Cmd::OpenUrl(GITEE_RELEASES.into())); }
            }
            None if self.rx.is_some() => { ui.label(crate::t!("updates.checking")); }
            _ => {}
        }
        if self.background_download {
            ui.add(egui::ProgressBar::new(self.progress).show_percentage().text(crate::t!("updates.downloading_update_automatically")));
        }
        if !self.message.is_empty() { ui.weak(&self.message); }
        if self.rx.is_none() && !staged && !wait.is_zero() {
            let seconds = wait.as_secs_f64().ceil() as u64;
            ui.weak(crate::t!("updates.showing_the_last_result_check_again_in_seconds_s", seconds = seconds));
            ui.ctx().request_repaint_after(Duration::from_secs(1).min(wait));
        }
        ui.add_space(5.0);
    }

    pub(crate) fn take_exit_request(&mut self) -> bool {
        std::mem::take(&mut self.exit_requested)
    }

    pub(crate) fn take_cmds(&mut self) -> Vec<crate::app::Cmd> {
        std::mem::take(&mut self.pending_cmds)
    }

    fn dismiss(&mut self) {
        if !self.background_download {
            if let Some(cancel) = &self.cancel { cancel.store(true, Ordering::Relaxed); }
        }
        self.dialog_open = false;
    }

    pub(crate) fn dialog_ui(&mut self, ctx: &egui::Context) {
        use crate::theme::{self, W};
        if !self.dialog_open { return; }
        let Some(Ok(Some(release))) = self.result.clone() else { return; };
        let focus = std::mem::take(&mut self.focus_requested);
        let logo = self.logo.get_or_insert_with(|| {
            let icon = theme::app_icon();
            ctx.load_texture("update-logo", egui::ColorImage::from_rgba_unmultiplied([icon.width as usize,icon.height as usize],&icon.rgba),egui::TextureOptions::LINEAR)
        }).id();
        let installing = self.rx.is_some() && self.cancel.is_none();
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("daozai-update"),
            egui::ViewportBuilder::default().with_title(crate::t!("updates.daozai_update")).with_icon(theme::app_icon())
                .with_inner_size([520.0, 416.0]).with_resizable(false).with_decorations(false)
                .with_transparent(true).with_active(true), |ctx, _| {
                if focus {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                if ctx.input(|input| input.viewport().close_requested()) {
                    if installing { ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose); }
                    else { self.dismiss(); return; }
                }
                let ppp = ctx.pixels_per_point();
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    let window = ui.max_rect().shrink(8.0);
                    #[cfg(windows)]
                    clip_update_window(window, ppp);
                    ui.painter().rect_filled(window, 22.0, egui::Color32::from_rgb(25,25,28));
                    ui.painter().rect_stroke(window, 22.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(55,55,61)), egui::StrokeKind::Inside);
                    let close_rect = egui::Rect::from_min_size(window.right_top()+egui::vec2(-42.0,12.0),egui::vec2(28.0,28.0));
                    let close = ui.interact(close_rect, ui.scope_id().with("update-close"), egui::Sense::click()).on_hover_text(crate::t!("plugin_notice_ui.close"));
                    if close.hovered() { ui.painter().rect_filled(close_rect, 8.0, theme::BTN_HOVER); }
                    let center = close_rect.center();
                    for direction in [-1.0,1.0] {
                        ui.painter().line_segment([center+egui::vec2(-4.0,-4.0*direction),center+egui::vec2(4.0,4.0*direction)],egui::Stroke::new(1.5,theme::GRAY));
                    }
                    if close.clicked() && !installing { self.dismiss(); }
                    let drag_rect = egui::Rect::from_min_max(window.min,egui::pos2(close_rect.left()-8.0,window.top()+42.0));
                    if ui.interact(drag_rect,ui.scope_id().with("update-drag"),egui::Sense::drag()).drag_started() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    ui.scope_builder(egui::UiBuilder::new().max_rect(window.shrink2(egui::vec2(24.0,24.0))), |ui| {
                        let style = ui.style_mut();
                        style.visuals.override_text_color = Some(theme::WHITE);
                        style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(10);
                        style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(10);
                        style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(10);
                        style.spacing.item_spacing = egui::vec2(10.0,8.0);
                        style.text_styles.insert(egui::TextStyle::Body,theme::font(13.0,W::Regular));
                        style.text_styles.insert(egui::TextStyle::Button,theme::font(13.0,W::Semibold));
                        ui.horizontal(|ui| {
                            ui.image((logo,egui::vec2(52.0,52.0)));
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new(crate::t!("updates.a_daozai_update_is_available")).font(theme::font(21.0,W::Semibold)));
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(option_env!("DAOZAI_BUILD_LABEL").unwrap_or(env!("CARGO_PKG_VERSION"))).color(theme::DIM));
                                    ui.label(egui::RichText::new("→").color(theme::DIM));
                                    egui::Frame::new().fill(theme::alpha_blue(0.12)).corner_radius(6.0)
                                        .inner_margin(egui::Margin::symmetric(8,3)).show(ui, |ui| {
                                            ui.label(egui::RichText::new(&release.version).color(theme::BLUE).font(theme::font(12.0,W::Semibold)));
                                        });
                                });
                            });
                        });
                        ui.add_space(12.0);
                        egui::Frame::new().fill(egui::Color32::from_rgb(35,35,39)).corner_radius(12.0)
                            .inner_margin(16.0).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(egui::RichText::new(crate::t!("updates.what_s_new")).color(theme::GRAY).font(theme::font(11.5,W::Semibold)));
                                egui::ScrollArea::vertical().id_salt("update-notes").max_height(96.0).min_scrolled_height(96.0)
                                    .auto_shrink([false,false]).show(ui, |ui| {
                                        if release.notes.trim().is_empty() { ui.label(crate::t!("updates.the_update_is_ready")); }
                                        else { for line in release.notes.lines() {
                                            let line = line.trim();
                                            if line.is_empty() { ui.add_space(3.0); continue; }
                                            let heading = line.starts_with('#');
                                            let text = if heading { line.trim_start_matches('#').trim().to_owned() }
                                                else if let Some(item) = line.strip_prefix("- ").or_else(||line.strip_prefix("* ")) { format!("•  {item}") }
                                                else { line.to_owned() };
                                            ui.label(egui::RichText::new(text).font(theme::font(13.0,if heading{W::Semibold}else{W::Regular})).color(egui::Color32::from_gray(225)));
                                        } }
                                    });
                            });
                        ui.add_space(4.0);
                        let message = if !self.message.is_empty() { &self.message }
                            else if self.background_download { crate::t!("updates.after_download_install_on_tray_exit") }
                            else { crate::t!("updates.daozai_restarts_after_updating_and_keeps_your_se") };
                        ui.label(egui::RichText::new(message).color(theme::DIM).size(11.5));
                        if self.cancel.is_some() {
                            ui.add(egui::ProgressBar::new(self.progress).fill(theme::BLUE).desired_height(8.0));
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(if self.progress==0.0{crate::t!("updates.connecting_to_the_download_server").into()}else if self.progress<1.0{crate::t!("updates.downloading_update_0", arg0 = self.progress*100.0 : {:.0})}else{crate::t!("updates.verifying_the_download").into()}).color(theme::GRAY));
                                if ui.button(crate::t!("updates.cancel_download")).clicked() { self.cancel.as_ref().unwrap().store(true,Ordering::Relaxed); }
                            });
                        } else {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if ui.add_enabled(!installing,egui::Button::new(crate::t!("updates.later")).fill(theme::BTN).min_size(egui::vec2(110.0,40.0))).clicked() { self.dismiss(); }
                                let label = if release.package.is_none() { crate::t!("updates.open_browser_to_install") }
                                    else if installing { crate::t!("updates.preparing_to_restart") }
                                    else if self.staged_ready() { crate::t!("updates.install_and_restart_now") }
                                    else { crate::t!("updates.download_and_install") };
                                let install = egui::Button::new(egui::RichText::new(label).color(theme::WHITE))
                                    .fill(theme::BLUE).min_size(egui::vec2(ui.available_width(),40.0));
                                if ui.add_enabled(self.rx.is_none(),install).clicked() {
                                    if release.package.is_none() {
                                        self.pending_cmds.push(crate::app::Cmd::OpenUrl(release.page.clone()));
                                        self.dismiss();
                                    } else {
                                        let staged = self.staged.0.lock().unwrap().take();
                                        if let Some(update) = staged { self.install_now(ui.ctx(), update); }
                                        else { self.start_download(ui.ctx(), &release, false); }
                                    }
                                }
                            });
                        }
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            if ui.link(egui::RichText::new(crate::t!("updates.download_in_browser")).size(11.5).color(theme::GRAY)).clicked() {
                                self.pending_cmds.push(crate::app::Cmd::OpenUrl(release.page.clone()));
                            }
                            ui.label(egui::RichText::new("·").color(theme::DIM));
                            if ui.link(egui::RichText::new(crate::t!("updates.release_notes")).size(11.5).color(theme::GRAY)).clicked() {
                                self.pending_cmds.push(crate::app::Cmd::OpenUrl(release.page.clone()));
                            }
                        });
                        if release.package.is_none() { ui.label(egui::RichText::new(crate::t!("updates.download_this_version_in_your_browser")).size(11.5).color(theme::DIM)); }
                    });
                    if self.rx.is_some() { ui.ctx().request_repaint_after(Duration::from_millis(100)); }
                });
            });
    }

}

/// 只统计岛仔自己的文件（KB）。共享安装文件夹里的其他软件不算在内。
/// 诊断脚本已内嵌在程序里（`--collect-diagnostics`），安装目录不再附带单独的诊断文件。
fn own_files_kb(dir: &std::path::Path) -> u32 {
    let bytes: u64 = ["daozai.exe", "daozai-codex-adapter.exe", "daozai-halo.exe", "hid-probe.exe", "bridge/daozai_bridge.exe", "Uninstall.exe", "LICENSE", "THIRD_PARTY_NOTICES.txt"].iter()
        .filter_map(|name| std::fs::metadata(dir.join(name)).ok()).filter(|meta| meta.is_file()).map(|meta| meta.len()).sum();
    bytes.div_ceil(1024).min(u64::from(u32::MAX)) as u32
}

/// 启动时为安装版登记真实大小：旧版安装器没有写 `EstimatedSize`，
/// 软件管家会统计整个安装文件夹；装进共享文件夹时会显示几十 GB。只在登记的安装位置就是本程序所在目录时写入。
#[cfg(windows)]
pub fn record_install_size() {
    use windows::{core::w, Win32::System::Registry::{RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_SZ}};
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Daozai");
    let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from)) else { return };
    let mut buffer = [0u16; 1024];
    let mut size = (buffer.len() * 2) as u32;
    if unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("InstallLocation"), RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size)) }.is_err() { return; }
    let location = String::from_utf16_lossy(&buffer[..buffer.iter().position(|c| *c == 0).unwrap_or(0)]);
    let same = |a: &std::path::Path, b: &std::path::Path| a.canonicalize().ok().zip(b.canonicalize().ok()).is_some_and(|(a, b)| a == b);
    if location.trim().is_empty() || !same(std::path::Path::new(location.trim()), &dir) { return; }
    let kb = own_files_kb(&dir);
    if kb == 0 { return; }
    let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, w!("EstimatedSize"), REG_DWORD.0, Some((&kb as *const u32).cast()), 4) };
}

#[cfg(windows)]
fn clip_update_window(rect: egui::Rect, scale: f32) {
    use windows::Win32::{Foundation::{BOOL, HWND, LPARAM}, Graphics::Gdi::*,
        System::Threading::GetCurrentThreadId, UI::WindowsAndMessaging::*};
    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
        let mut title = [0u16; 64];
        let len = GetWindowTextW(hwnd, &mut title) as usize;
        if !matches!(String::from_utf16_lossy(&title[..len]).as_str(), "岛仔更新" | "Daozai Update") { return BOOL(1); }
        let &(rect, scale) = &*(data.0 as *const (egui::Rect, f32));
        let region = update_window_region(rect, scale);
        let old = CreateRectRgn(0, 0, 0, 0);
        GetWindowRgn(hwnd, old);
        if EqualRgn(old, region).as_bool() || SetWindowRgn(hwnd, region, true) == 0 {
            let _ = DeleteObject(region);
        }
        let _ = DeleteObject(old);
        BOOL(0)
    }
    let data = (rect, scale);
    unsafe { let _ = EnumThreadWindows(GetCurrentThreadId(), Some(visit), LPARAM(&data as *const _ as isize)); }
}

#[cfg(windows)]
unsafe fn update_window_region(rect: egui::Rect, scale: f32) -> windows::Win32::Graphics::Gdi::HRGN {
    windows::Win32::Graphics::Gdi::CreateRoundRectRgn(
        (rect.left()*scale).round() as i32, (rect.top()*scale).round() as i32,
        (rect.right()*scale).round() as i32 + 1, (rect.bottom()*scale).round() as i32 + 1,
        (44.0*scale).round() as i32, (44.0*scale).round() as i32,
    )
}

fn update_agent_builder(proxy: Option<&str>, timeout: Duration) -> Result<ureq::AgentBuilder, String> {
    // 整体 timeout 会覆盖读取超时，分别限制连接和无数据等待。
    let mut builder = ureq::AgentBuilder::new().try_proxy_from_env(false)
        .timeout_connect(Duration::from_secs(20)).timeout_read(timeout).timeout_write(timeout);
    if let Some(proxy) = proxy {
        builder = builder.proxy(ureq::Proxy::new(proxy).map_err(|_| crate::t!("updates.invalid_proxy_address_check_your_proxy_settings"))?);
    }
    Ok(builder)
}

pub(crate) fn http_agent_builder() -> Result<ureq::AgentBuilder, String> {
    let proxy = ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "HTTP_PROXY", "http_proxy"]
        .iter().find_map(|key| std::env::var(key).ok().filter(|value| !value.trim().is_empty()))
        .or_else(crate::quota::system_proxy);
    update_agent_builder(proxy.as_deref(), Duration::from_secs(15))
}

fn check_error(error: ureq::Error) -> String {
    let limited_message = crate::t!("updates.the_update_service_is_rate_limited_try_again_lat");
    match error {
        ureq::Error::Status(429, _) => limited_message,
        ureq::Error::Status(403, response) => {
            let limited = response.header("X-RateLimit-Remaining") == Some("0") || response.has("Retry-After")
                || serde_json::from_reader::<_, serde_json::Value>(response.into_reader().take(8192))
                    .is_ok_and(|body| body["message"].as_str().is_some_and(|s| s.to_ascii_lowercase().contains("rate limit")));
            if limited { limited_message } else { crate::t!("updates.the_update_service_denied_access_403_see_the_rel") }
        }
        ureq::Error::Status(404, _) => crate::t!("updates.no_release_found_see_the_releases_page"),
        _ => crate::t!("updates.could_not_reach_the_update_service_check_your_co"),
    }.to_owned()
}

/// GitHub 官方建议：按 Retry-After 或 X-RateLimit-Reset 退避，而不是固定 1 小时重试。
fn rate_limit_delay(error: &ureq::Error) -> Option<Duration> {
    let ureq::Error::Status(code, response) = error else { return None };
    if *code != 429 && *code != 403 { return None; }
    const MAX: u64 = 24 * 3600;
    if let Some(seconds) = response.header("Retry-After").and_then(|v| v.trim().parse::<u64>().ok()) {
        return Some(Duration::from_secs(seconds.min(MAX)));
    }
    if response.header("X-RateLimit-Remaining") == Some("0") {
        if let Some(reset) = response.header("X-RateLimit-Reset").and_then(|v| v.trim().parse::<i64>().ok()) {
            let seconds = (reset - chrono::Utc::now().timestamp()).clamp(1, MAX as i64);
            return Some(Duration::from_secs(seconds as u64));
        }
    }
    None
}

/// 带条件请求头的检查：ETag / Last-Modified 命中时 GitHub 返回 304，
/// 未改动的响应不消耗主要配额（官方建议）。头部随结果一起回传并落盘。
fn check_github_with_headers(headers: CheckHeaders) -> (Result<Option<Release>, String>, CheckHeaders) {
    let mut out = headers.clone();
    let agent = match http_agent_builder() { Ok(builder) => builder.build(), Err(message) => return (Err(message), out) };
    let mut request = agent.get(API)
        .set("User-Agent", concat!("Daozai/", env!("CARGO_PKG_VERSION")))
        .set("Accept", "application/vnd.github+json");
    if let Some(etag) = &headers.etag { request = request.set("If-None-Match", etag); }
    if let Some(last_modified) = &headers.last_modified { request = request.set("If-Modified-Since", last_modified); }
    let response = match request.call() {
        Ok(response) => response,
        Err(ureq::Error::Status(304, response)) => {
            out.etag = response.header("etag").map(str::to_owned).or(headers.etag);
            out.last_modified = response.header("last-modified").map(str::to_owned).or(headers.last_modified);
            return (Ok(None), out);
        }
        Err(error) => {
            out.retry_after = rate_limit_delay(&error);
            return (Err(check_error(error)), out);
        }
    };
    out.etag = response.header("etag").map(str::to_owned);
    out.last_modified = response.header("last-modified").map(str::to_owned);
    let content_type = response.header("content-type").unwrap_or("").to_owned();
    let mut bytes = Vec::new();
    // 读 body 失败（中途断流/超时）或超过上限是网络/服务异常，不能再报成「格式异常」。
    if response.into_reader().take((MAX_METADATA + 1) as u64).read_to_end(&mut bytes).is_err() {
        return (Err(crate::t!("updates.could_not_reach_the_update_service_check_your_co").to_owned()), out);
    }
    (parse_github_body(&content_type, &bytes, env!("CARGO_PKG_VERSION")), out)
}

/// 解析 GitHub `/releases/latest` 的响应体。
/// - 代理/防火墙/门户页可能返回 HTTP 200 的 HTML，此时报「无法连接更新服务」而不是格式异常；
/// - 只有确实是 JSON 但解析/字段校验失败才报「更新信息格式异常」。
fn parse_github_body(content_type: &str, bytes: &[u8], current: &str) -> Result<Option<Release>, String> {
    let invalid = || crate::t!("updates.invalid_update_data_try_again_later").to_owned();
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if bytes.is_empty() || bytes.len() > MAX_METADATA { return Err(invalid()); }
    let ct = content_type.to_ascii_lowercase();
    let first = bytes.iter().copied().find(|b| !b.is_ascii_whitespace());
    if ct.contains("html") || first == Some(b'<') {
        return Err(crate::t!("updates.could_not_reach_the_update_service_check_your_co").to_owned());
    }
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    release_info(&value, current)
}

/// GitHub 检查超过这个耗时就当「网慢」，改用 Gitee 清单（下载链接也跟着换成 Gitee 附件）。
const SLOW_CHECK_MS: u128 = 1200;

/// GitHub 慢（>1.2s，即使拿到了结果也切换以加快后续下载）或失败（任何耗时，包括快速 403/断网/HTML）
/// 时都应改走 Gitee 清单。
fn should_try_gitee(result: &Result<Option<Release>, String>, elapsed: Duration) -> bool {
    result.is_err() || elapsed.as_millis() > SLOW_CHECK_MS
}

/// UI 实际走这个入口：GitHub 慢或失败时回退 Gitee，ETag/Last-Modified 仍按 GitHub 的落盘。
fn check_with_headers(headers: CheckHeaders) -> (Result<Option<Release>, String>, CheckHeaders) {
    let started = Instant::now();
    let (result, out) = check_github_with_headers(headers);
    if !should_try_gitee(&result, started.elapsed()) { return (result, out); }
    match check_gitee() {
        Ok(release) => (Ok(release), out),
        Err(_) => (result, out),
    }
}

fn check() -> Result<Option<Release>, String> {
    check_with_headers(CheckHeaders::default()).0
}

fn metadata(response: ureq::Response) -> Result<serde_json::Value, String> {
    let invalid = || crate::t!("updates.invalid_update_data_try_again_later").to_owned();
    let mut bytes = Vec::new();
    response.into_reader().take((MAX_METADATA + 1) as u64).read_to_end(&mut bytes).map_err(|_| invalid())?;
    if bytes.len() > MAX_METADATA { return Err(invalid()); }
    serde_json::from_slice(&bytes).map_err(|_| invalid())
}

fn valid_package_fields(size: u64, hash: &str) -> bool {
    size > 0 && size <= 200 * 1024 * 1024 && hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit())
}

fn package_name(tag: &str) -> String {
    format!("Daozai-v{}-windows-x64.zip", tag.trim_start_matches('v'))
}

fn gitee_zip(tag: &str) -> String {
    format!("{GITEE_REPO}/releases/download/{tag}/{}", package_name(tag))
}

fn check_gitee() -> Result<Option<Release>, String> {
    let agent = update_agent_builder(None, Duration::from_secs(4))?.timeout(Duration::from_secs(4)).redirects(0).build();
    let response = gitee_get(&agent, GITEE_MANIFEST, None, &AtomicBool::new(false)).map_err(|e| e.message)?;
    mirror_release(&metadata(response)?, env!("CARGO_PKG_VERSION"))
}

fn mirror_release(value: &serde_json::Value, current: &str) -> Result<Option<Release>, String> {
    let invalid = || crate::t!("updates.invalid_gitee_update_data").to_owned();
    if value["schema"].as_u64() != Some(1) { return Err(invalid()); }
    let tag = value["version"].as_str().ok_or_else(invalid)?;
    let latest = version(tag).ok_or_else(invalid)?;
    if tag != format!("v{}.{}.{}", latest[0], latest[1], latest[2]) { return Err(invalid()); }
    let size = value["size"].as_u64().ok_or_else(invalid)?;
    let hash = value["sha256"].as_str().ok_or_else(invalid)?;
    if !valid_package_fields(size, hash) { return Err(invalid()); }
    if latest <= version(current).ok_or_else(invalid)? { return Ok(None); }
    let package = if browser_only(tag) { None }
        else { Some(Package {url: gitee_zip(tag), size, hash: hash.to_ascii_lowercase()}) };
    Ok(Some(Release {
        version: tag.into(),
        notes: value["notes"].as_str().unwrap_or("").to_owned(),
        page: format!("{GITEE_REPO}/releases/tag/{tag}"),
        package,
    }))
}

fn https_host(url: &url::Url, host: &str) -> bool {
    url.scheme() == "https" && url.host_str() == Some(host) && url.port().is_none()
        && url.username().is_empty() && url.password().is_none() && url.fragment().is_none()
}

fn numbered_path(path: &str, prefix: &str, suffix: &str) -> bool {
    path.strip_prefix(prefix).and_then(|s| s.strip_suffix(suffix))
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

fn mirror_redirect(first: &url::Url, from: &url::Url, next: &str, name: Option<&str>) -> Option<url::Url> {
    let target = from.join(next).ok()?;
    let allowed = match name {
        None => from == first && https_host(&target, "raw.giteeusercontent.com")
            && target.path() == first.path()
            && target.query_pairs().any(|(k, v)| k == "signature" && !v.is_empty()),
        Some(name) => {
            let attach_prefix = match url::Url::parse(GITEE_REPO) {
                Ok(u) => format!("{}/attach_files/", u.path().trim_end_matches('/')),
                Err(_) => String::new(),
            };
            let attachment = |u: &url::Url| https_host(u, "gitee.com")
                && numbered_path(u.path(), &attach_prefix, &format!("/download/{name}"));
            // 上游 v0.6.73：Gitee 对象存储回包里的文件名可能被改成小写，
            // 逐个比对目录与文件名（大小写不敏感），而不是整段路径拼字符串。
            if from == first { attachment(&target) }
            else {
                attachment(from) && https_host(&target, "foruda.gitee.com")
                    && target.path().rsplit_once('/').is_some_and(|(directory, filename)| {
                        numbered_path(directory, "/attach_file/", "") && filename.eq_ignore_ascii_case(name)
                    })
            }
        }
    };
    allowed.then_some(target)
}

fn gitee_get(agent: &ureq::Agent, initial: &str, name: Option<&str>, cancel: &AtomicBool) -> Result<ureq::Response, DownloadError> {
    let failed = || DownloadError::source(crate::t!("updates.could_not_reach_the_gitee_mirror"));
    let first = url::Url::parse(initial).map_err(|_| failed())?;
    let mut current = first.clone();
    let metadata_deadline = name.is_none().then(|| Instant::now() + Duration::from_secs(4));
    for _ in 0..3 {
        if cancel.load(Ordering::Relaxed) { return Err(DownloadError::canceled()); }
        let mut request = agent.get(current.as_str()).set("User-Agent", concat!("Daozai/", env!("CARGO_PKG_VERSION")))
            .set("Cache-Control", "no-cache");
        if let Some(deadline) = metadata_deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() { return Err(failed()); }
            request = request.timeout(remaining);
        }
        let response = request.call().map_err(|_| failed())?;
        match response.status() {
            200 => return Ok(response),
            301 | 302 | 303 | 307 | 308 => {
                current = response.header("Location").and_then(|loc| mirror_redirect(&first, &current, loc, name)).ok_or_else(failed)?;
            }
            _ => return Err(failed()),
        }
    }
    Err(failed())
}

fn release_info(value: &serde_json::Value, current: &str) -> Result<Option<Release>, String> {
    let Some(tag) = parse_release(value, current)? else { return Ok(None); };
    let name = package_name(&tag);
    let expected = format!("{REPOSITORY}/releases/download/{tag}/{name}");
    let package = if browser_only(&tag) { None }
        else {
            value["assets"].as_array().and_then(|assets| assets.iter().find(|asset| asset["name"] == name))
                .and_then(|asset| {
                    let hash = asset["digest"].as_str()?.strip_prefix("sha256:")?;
                    let size = asset["size"].as_u64()?;
                    (asset["browser_download_url"].as_str()? == expected && valid_package_fields(size, hash))
                        .then(|| Package { url: expected, size, hash: hash.to_ascii_lowercase() })
                })
        };
    Ok(Some(Release { page: format!("{REPOSITORY}/releases/tag/{tag}"), version: tag,
        notes: value["body"].as_str().unwrap_or("").to_owned(), package }))
}

/// 写出给 PowerShell 执行的安装脚本，保证恰好一个 UTF-8 BOM。
/// `installer/update.ps1` 源文件本身已带 BOM，早期代码又拼了一个 `\u{feff}`，
/// 结果写出双 BOM：PowerShell 把第二个 BOM 当成字符 `?` 拼到首行 `param` 前，
/// 脚本在解析阶段就失败（退出码 1、无 error.txt），应用内更新永远走不通。
fn installer_script() -> Vec<u8> {
    const BOM: &str = "\u{feff}";
    let source = include_str!("../../installer/update.ps1");
    let body = source.strip_prefix(BOM).unwrap_or(source);
    let mut bytes = BOM.as_bytes().to_vec();
    bytes.extend_from_slice(body.as_bytes());
    bytes
}

// [daozai-custom] 不再使用 ghfast.top / gh-proxy.com / ghproxy.net 等第三方 GitHub 代理。
// 检查阶段 GitHub 慢或连不上就切 Gitee 清单；下载阶段 GitHub 附件失败再用同一 tag
// 的 Gitee 附件重试。两边必须是同一个 ZIP、同一个 SHA-256。
fn download_one(package: &Package, work: &std::path::Path, tx: &mpsc::Sender<Event>, cancel: &AtomicBool) -> Result<PathBuf, DownloadError> {
    let response = http_agent_builder().map_err(DownloadError::source)?.build()
        .get(&package.url).call().map_err(|_| DownloadError::source("连接下载服务器失败，请检查网络或代理，请重试"))?;
    if !response.get_url().starts_with("https://") { return Err(DownloadError::local("更新下载未使用安全连接")); }
    let mut input = response.into_reader();
    let mut output = std::fs::File::create(work.join("update.zip")).map_err(|_| DownloadError::local("无法保存更新包"))?;
    transfer_checked(&mut input, &mut output, package, cancel, |progress| { let _ = tx.send(Event::Progress(progress)); })?;
    std::fs::write(work.join("apply.ps1"), installer_script()).map_err(|_| DownloadError::local("无法准备更新程序"))?;
    std::fs::write(work.join("hash.txt"), &package.hash).map_err(|_| DownloadError::local("无法保存校验信息"))?;
    if cancel.load(Ordering::Relaxed) { return Err(DownloadError::canceled()); }
    Ok(work.to_path_buf())
}

fn download(release: &Release, tx: &mpsc::Sender<Event>, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let package = release.package.as_ref().ok_or(crate::t!("updates.download_this_version_in_your_browser_2"))?;
    let root = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).ok_or(crate::t!("updates.could_not_find_the_update_cache_folder"))?.join("Daozai/Updates");
    let work = root.join(format!("{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
    std::fs::create_dir_all(&work).map_err(|_| crate::t!("updates.could_not_create_the_update_cache"))?;
    std::fs::write(work.join("version.txt"), release.version.trim_start_matches('v')).map_err(|_| "无法保存更新信息".to_owned())?;
    let result = if package.url.starts_with("https://github.com/") {
        let gitee_package = Package { url: gitee_zip(&release.version), size: package.size, hash: package.hash.clone() };
        download_sources(false, cancel,
            || download_one(package, &work, tx, cancel),
            || download_one(&gitee_package, &work, tx, cancel))
    } else {
        download_one(package, &work, tx, cancel)
    };
    if result.is_err() { let _ = std::fs::remove_dir_all(&work); }
    result.map_err(|error| error.message)
}

#[derive(Debug)]
struct DownloadError {
    can_retry: bool,
    message: String,
}

impl DownloadError {
    fn source(message: impl Into<String>) -> Self { Self { can_retry: true, message: message.into() } }
    fn local(message: impl Into<String>) -> Self { Self { can_retry: false, message: message.into() } }
    fn canceled() -> Self { Self::local(crate::t!("updates.download_canceled")) }
}

fn download_sources<T>(
    mirror_only: bool, cancel: &AtomicBool,
    github: impl FnOnce() -> Result<T, DownloadError>,
    gitee: impl FnOnce() -> Result<T, DownloadError>,
) -> Result<T, DownloadError> {
    if cancel.load(Ordering::Relaxed) { return Err(DownloadError::canceled()); }
    if !mirror_only {
        match github() {
            success @ Ok(_) => return success,
            Err(error) if !error.can_retry => return Err(error),
            Err(_) if cancel.load(Ordering::Relaxed) => return Err(DownloadError::canceled()),
            Err(_) => {}
        }
    }
    gitee().map_err(|e| if e.can_retry {
        DownloadError::source(crate::t!("updates.the_download_failed_or_could_not_be_verified_ret"))
    } else { e })
}

pub(crate) fn transfer(input: &mut impl Read, output: &mut impl Write, package: &Package, cancel: &AtomicBool, progress: impl FnMut(f32)) -> Result<(), String> {
    transfer_checked(input, output, package, cancel, progress).map_err(|e| e.message)
}

fn transfer_checked(input: &mut impl Read, output: &mut impl Write, package: &Package, cancel: &AtomicBool, mut progress: impl FnMut(f32)) -> Result<(), DownloadError> {
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buffer = [0u8; 65536]; let mut total = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) { return Err(DownloadError::canceled()); }
        let length = input.read(&mut buffer).map_err(|_| DownloadError::source(
            crate::t!("updates.download_interrupted_or_timed_out_try_again")))?;
        if length == 0 { break; }
        total += length as u64;
        if total > package.size { return Err(DownloadError::source(crate::t!("updates.unexpected_download_size_download_again"))); }
        output.write_all(&buffer[..length]).map_err(|_| DownloadError::local(
            crate::t!("updates.could_not_save_the_update_check_available_disk_s")))?;
        hash.update(&buffer[..length]); progress(total as f32 / package.size as f32);
    }
    let digest: String = hash.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
    if total != package.size || digest != package.hash { return Err(DownloadError::source(
        crate::t!("updates.the_update_is_incomplete_or_failed_verification"))); }
    Ok(())
}

#[cfg(windows)]
fn launch_installer(work: &std::path::Path, restart: bool) -> Result<(), String> {
    let target = std::env::current_exe().map_err(|_| crate::t!("updates.could_not_locate_the_current_app"))?;
    let shell = std::env::var_os("SystemRoot").map(PathBuf::from).ok_or(crate::t!("updates.could_not_locate_the_windows_folder"))?
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut command = std::process::Command::new(shell);
    command.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(work.join("apply.ps1")).arg("-WorkPath").arg(work).arg("-TargetExe").arg(target)
        .arg("-ParentProcessId").arg(std::process::id().to_string());
    if !restart { command.arg("-NoRestart"); }
    let mut child = crate::child_process::spawn(&mut command)
        .map_err(|_| crate::t!("updates.could_not_start_the_updater_download_and_install"))?;
    // 脚本完成二次校验和解压后，才允许主程序退出。
    let ready = work.join("ready");
    let deadline = Instant::now() + INSTALL_PREPARE_TIMEOUT;
    let failure = loop {
        match child.try_wait() {
            Ok(None) => {}
            Ok(Some(status)) => break crate::t!("updates.the_updater_exited_during_setup_code_download_an", arg0 = status.code().unwrap_or(-1)),
            Err(error) => break crate::t!("updates.could_not_read_updater_status_error_download_and", error = error),
        }
        if ready.is_file() { return Ok(()); }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break crate::t!("updates.installation_preparation_timed_out_try_again_or").into();
        }
        std::thread::sleep(remaining.min(Duration::from_millis(50)));
    };
    if child.kill().is_ok() { let _ = child.wait(); }
    Err(std::fs::read_to_string(work.join("error.txt")).unwrap_or(failure))
}
#[cfg(not(windows))]
fn launch_installer(_: &std::path::Path, _: bool) -> Result<(), String> { Err(crate::t!("updates.in_app_updates_are_available_on_windows").into()) }

fn version(value: &str) -> Option<[u64; 3]> {
    let mut parts = value.strip_prefix('v').unwrap_or(value).split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next()?;
        if part.is_empty() || !part.bytes().all(|c| c.is_ascii_digit()) { return None; }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

fn parse_release(value: &serde_json::Value, current: &str) -> Result<Option<String>, String> {
    let invalid = || crate::t!("updates.invalid_update_data_try_again_later").to_owned();
    if value["draft"].as_bool() != Some(false) || value["prerelease"].as_bool() != Some(false) {
        return Err(invalid());
    }
    let tag = value["tag_name"].as_str().ok_or_else(invalid)?;
    let latest = version(tag).ok_or_else(invalid)?;
    let current = version(current).ok_or_else(invalid)?;
    Ok((latest > current).then(|| tag.to_owned()))
}

#[cfg(all(test, feature="__upstream_tests_off__"))]
mod install_size_tests {
    #[test]
    fn install_size_counts_only_daozai_files() {
        let dir = std::env::temp_dir().join(format!("daozai-size-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Other App")).unwrap();
        std::fs::write(dir.join("daozai.exe"), vec![0u8; 3000]).unwrap();
        std::fs::write(dir.join("LICENSE"), vec![0u8; 100]).unwrap();
        std::fs::write(dir.join("Other App").join("big.bin"), vec![0u8; 5 * 1024 * 1024]).unwrap();
        std::fs::write(dir.join("other.exe"), vec![0u8; 2 * 1024 * 1024]).unwrap();
        assert_eq!(super::own_files_kb(&dir), 4, "共享文件夹里其他软件的文件不计入");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod auto_update_tests {
    use super::*;

    #[test]
    fn auto_update_setting_is_gated_and_toggleable() {
        let mut state = State::default();
        assert_eq!(state.auto_update, None, "初始状态未配置");
        state.set_auto_update(true);
        assert_eq!(state.auto_update, Some(AUTO_UPDATE_AVAILABLE), "按构建能力决定是否真正启用");
        state.set_auto_update(false);
        assert_eq!(state.auto_update, Some(false));
        assert!(state.automatic_wait(Instant::now()).is_none());
    }

    #[test]
    fn disabling_auto_update_cancels_only_background_downloads() {
        for background in [false, true] {
            let mut state = State::default();
            state.auto_update = Some(true);
            state.background_download = background;
            let cancel = Arc::new(AtomicBool::new(false));
            state.cancel = Some(cancel.clone());
            state.set_auto_update(false);
            assert_eq!(cancel.load(Ordering::Relaxed), background);
        }
    }

    #[test]
    fn browser_only_release_never_exposes_an_in_app_package() {
        let github = serde_json::json!({
            "tag_name": "v1.5.1", "draft": false, "prerelease": false,
            "assets": [{
                "name": package_name("v1.5.1"),
                "size": 1024,
                "digest": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "browser_download_url": format!("{REPOSITORY}/releases/download/v1.5.1/{}", package_name("v1.5.1"))
            }]
        });
        let release = release_info(&github, "1.5.0").unwrap().unwrap();
        assert!(release.package.is_none(), "v1.5.1 更新程序本身有变动，只引导浏览器安装");
        let gitee = serde_json::json!({"schema": 1, "version": "v1.5.1", "size": 1024,
            "sha256": "a".repeat(64), "notes": ""});
        assert!(mirror_release(&gitee, "1.5.0").unwrap().unwrap().package.is_none());
        let next = serde_json::json!({"schema": 1, "version": "v1.5.2", "size": 1024,
            "sha256": "a".repeat(64), "notes": ""});
        assert!(mirror_release(&next, "1.5.1").unwrap().unwrap().package.is_some());
    }

    /// 仓库里的 Gitee 清单必须能被解析成应用内更新包：size/sha256 缺失会让旧版用户
    /// 更新时报「数据无效」或只能去浏览器下载。v1.5.2 起更新脚本未变，必须支持应用内更新。
    #[test]
    fn shipped_gitee_manifest_supports_in_app_update() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!("../../updates/latest.json")).unwrap();
        let tag = manifest["version"].as_str().unwrap();
        assert_ne!(tag, "v1.5.1", "v1.5.1 是浏览器下载的历史例外，不应作为当前清单");
        let release = mirror_release(&manifest, "1.5.1").unwrap().unwrap();
        assert_eq!(release.version, tag);
        let package = release.package.expect("当前清单必须提供应用内更新包");
        assert!(package.url.contains(tag));
        assert_eq!(package.hash.len(), 64);
    }

    #[test]
    fn background_download_stages_update_until_user_installs_or_exits() {
        let work = std::env::temp_dir().join(format!("daozai-staged-{}", std::process::id()));
        std::fs::create_dir_all(&work).unwrap();
        let mut state = State::default();
        state.auto_update = Some(true);
        state.background_download = true;
        state.cancel = Some(Arc::new(AtomicBool::new(false)));
        let (tx, rx) = mpsc::channel();
        state.rx = Some(rx);
        tx.send(Event::Ready(DownloadedUpdate(work.clone()))).unwrap();
        state.poll(&egui::Context::default());
        assert!(state.staged_ready() && state.rx.is_none() && work.exists(), "后台下载只暂存，不立即安装");
        assert!(!state.dialog_open && !state.focus_requested);
        state.set_auto_update(false);
        state.exit_action().apply();
        assert!(!state.staged_ready() && !work.exists(), "关闭自动更新应丢弃已暂存的更新包");
    }
}

#[cfg(all(test, feature="__upstream_tests_off__"))]
mod tests {
    #[test]
    fn falls_back_for_check_failure_but_not_for_a_valid_no_update() {
        assert!(super::check_sources(|| Ok(None), || panic!("valid GitHub result must not query Gitee")).unwrap().is_none());
        let value = serde_json::json!({"schema": 1, "version": "v0.6.72", "size": 32,
            "sha256": "A".repeat(64), "notes": "release notes",
            "url": "https://untrusted.invalid/file.zip"});
        let release = super::check_sources(|| Err("GitHub blocked".into()), || super::mirror_release(&value, "0.6.71"))
            .unwrap().unwrap();
        let package = release.package.unwrap();
        assert_eq!(release.notes, "release notes");
        assert_eq!(package.url, super::gitee_zip("v0.6.72"));
        assert_eq!(package.hash, "a".repeat(64));
        assert!(super::mirror_release(&value, "0.6.72").unwrap().is_none());
        assert!(super::mirror_release(&value, "0.6.73").unwrap().is_none());
        for (field, bad) in [("schema", serde_json::json!(2)), ("size", serde_json::json!(0)),
            ("version", serde_json::json!("v0.06.72")), ("sha256", serde_json::json!("broken"))] {
            let mut broken = value.clone(); broken[field] = bad;
            assert!(super::mirror_release(&broken, "0.6.71").is_err());
        }
    }

    #[test]
    fn retries_interrupted_or_invalid_bytes_against_the_original_checksum() {
        use super::*;
        let downloaded = b"verified bytes";
        let package = Package { url: String::new(), size: downloaded.len() as u64,
            hash: ring::digest::digest(&ring::digest::SHA256, downloaded).as_ref().iter().map(|b| format!("{b:02x}")).collect() };
        let cancel = AtomicBool::new(false);
        let attempt = |bytes: &[u8]| {
            let mut out = Vec::new();
            transfer_checked(&mut &bytes[..], &mut out, &package, &cancel, |_|{})?;
            Ok(out)
        };
        assert_eq!(download_sources(false, &cancel, || attempt(b"partial"), || attempt(downloaded)).unwrap(), downloaded);
        assert!(download_sources(false, &cancel, || attempt(b"partial"), || attempt(b"tampered data!")).is_err());
        assert_eq!(download_sources(true, &cancel, || panic!("Gitee-only update"), || attempt(downloaded)).unwrap(), downloaded);
        assert_eq!(download_sources(false, &cancel, || attempt(downloaded), || panic!("already downloaded")).unwrap(), downloaded);
        assert!(download_sources::<()>(false, &cancel, || Err(DownloadError::local("disk full")), || panic!("disk error")).is_err());
        assert!(download_sources::<()>(false, &cancel, || {
            cancel.store(true, Ordering::Relaxed);
            Err(DownloadError::source("connection reset"))
        }, || panic!("canceled")).is_err());
    }

    #[test]
    fn permits_only_official_gitee_release_and_raw_redirects() {
        use super::*;
        let first = url::Url::parse(GITEE_MANIFEST).unwrap();
        let raw = format!("https://raw.giteeusercontent.com{}?signature=signed", first.path());
        assert!(mirror_redirect(&first, &first, &raw, None).is_some());
        assert!(mirror_redirect(&first, &first, &raw.replace("signed", ""), None).is_none());
        assert!(mirror_redirect(&first, &first, &raw.replace("https:", "http:"), None).is_none());
        let first = url::Url::parse(&gitee_zip("v0.6.72")).unwrap();
        let name = package_name("v0.6.72");
        let attach_prefix = url::Url::parse(GITEE_REPO).unwrap().path().trim_end_matches('/').to_owned();
        let link = format!("{attach_prefix}/attach_files/12/download/{name}");
        let attachment = mirror_redirect(&first, &first, &link, Some(&name)).unwrap();
        let object = format!("https://foruda.gitee.com/attach_file/456/{name}?token=test");
        assert!(mirror_redirect(&first, &attachment, &object, Some(&name)).is_some());
        // 对象存储把附件名改成小写时仍应放行（上游 v0.6.73 修复）。
        let lowercase = object.replace(&name, &name.to_ascii_lowercase());
        assert!(mirror_redirect(&first, &attachment, &lowercase, Some(&name)).is_some());
        for other in [object.replace("foruda.gitee.com", "foruda.gitee.com.evil.invalid"), object.replace(&name, "other.zip")] {
            assert!(mirror_redirect(&first, &attachment, &other, Some(&name)).is_none());
        }
        assert!(mirror_redirect(&first, &first, &object, Some(&name)).is_none());
    }

    use super::*;
    #[test]
    fn automatic_check_does_not_wait_for_cooldown_in_this_session() {
        let path = std::env::temp_dir().join(format!("daozai-update-cooldown-{}.json", std::process::id()));
        let next = chrono::Utc::now().timestamp() + 60;
        std::fs::write(&path, serde_json::to_vec(&(next, Some("v0.6.66"))).unwrap()).unwrap();
        let mut state = State::load(path.clone(), false);
        assert!(state.startup_check_until.is_none());
        assert!(state.take_startup_check(Instant::now() + Duration::from_secs(60)).is_none());
        std::fs::write(&path, b"[0,null]").unwrap();
        let state = State::load(path.clone(), false);
        std::fs::remove_file(path).unwrap();
        assert_eq!(state.startup_check_until.is_some(), option_env!("DAOZAI_TEST_BUILD").is_none());
    }

    #[test]
    fn automatic_check_is_consumed_during_startup() {
        let start = Instant::now();
        let until = start + STARTUP_WINDOW;
        let mut state = State::default();
        state.startup_check_until = Some(until);
        assert_eq!(state.take_startup_check(start), Some(until));
        assert!(state.take_startup_check(start).is_none());
        state.startup_check_until = Some(until);
        assert!(state.take_startup_check(until).is_none());
    }

    #[test]
    fn automatic_check_records_cooldown_for_future_launches() {
        let path = std::env::temp_dir().join(format!("daozai-update-retry-{}.json", std::process::id()));
        for (result, delay) in [(Ok(None), 24 * 3600), (Err("网络失败".into()), 3600)] {
            let mut state = State::default();
            state.history_path = Some(path.clone());
            state.automatic_check_until = Some(Instant::now() + STARTUP_WINDOW);
            let (tx, rx) = mpsc::channel(); state.rx = Some(rx);
            tx.send(Event::Checked(result)).unwrap();
            let before = chrono::Utc::now().timestamp();
            state.poll(&egui::Context::default());
            let (next, _): (i64, Option<String>) = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            assert!((before + delay..=chrono::Utc::now().timestamp() + delay).contains(&next));
            assert!(!state.dialog_open); assert!(!state.focus_requested);
            assert!(state.automatic_check_until.is_none()); assert!(state.rx.is_none());
            assert!(state.take_startup_check(Instant::now()).is_none());
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn late_startup_result_stays_available_without_opening_the_dialog() {
        let path = std::env::temp_dir().join(format!("daozai-update-late-{}.json", std::process::id()));
        let mut state = State::default();
        state.history_path = Some(path.clone());
        state.automatic_check_until = Some(Instant::now());
        let (tx, rx) = mpsc::channel(); state.rx = Some(rx);
        tx.send(Event::Checked(Ok(Some(Release {
            version: "v0.6.67".into(), notes: String::new(), page: RELEASES.into(), package: None,
        })))).unwrap();
        state.poll(&egui::Context::default());
        assert!(!state.dialog_open);
        assert!(!state.focus_requested);
        assert!(matches!(&state.result, Some(Ok(Some(release))) if release.version == "v0.6.67"));
        let (next, notified_version): (i64, Option<String>) = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert!(next <= chrono::Utc::now().timestamp());
        assert!(notified_version.is_none());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn automatic_notice_is_once_per_version_and_manual_check_can_reopen_it() {
        let path=std::env::temp_dir().join(format!("daozai-update-check-{}.json",std::process::id()));
        let _=std::fs::remove_file(&path);
        for (automatic, version, expected) in [(true, "v0.6.65", true), (true, "v0.6.65", false),
            (true, "v0.6.66", true), (false, "v0.6.66", true)] {
            let mut state=State::load(path.clone(), false);
            if path.exists() { assert!(state.startup_check_until.is_none()); }
            state.automatic_check_until = automatic.then(|| Instant::now() + STARTUP_WINDOW);
            let (tx, rx) = mpsc::channel(); state.rx = Some(rx);
            tx.send(Event::Checked(Ok(Some(Release { version: version.into(), notes: String::new(), page: RELEASES.into(),
                package: Some(Package { url: String::new(), size: 1, hash: String::new() }) })))).unwrap();
            state.poll(&egui::Context::default());
            assert_eq!(state.dialog_open, expected); assert_eq!(state.focus_requested, expected);
            assert!(state.rx.is_none()); assert!(state.cancel.is_none()); assert_eq!(state.progress, 0.0);
            assert!(matches!(&state.result, Some(Ok(Some(release))) if release.version == version));
            state.dismiss();
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn recent_check_keeps_its_result_on_manual_retry() {
        let ctx = egui::Context::default();
        for result in [Ok(None), Err("更新服务拒绝访问".into())] {
            let mut state = State::default();
            let (tx, rx) = mpsc::channel();
            state.rx = Some(rx);
            tx.send(Event::Checked(result)).unwrap();
            state.poll(&ctx);
            assert!(!state.begin_check(&ctx, None, || Ok(None)));
            assert!(state.result.is_some() && state.rx.is_none());
            let page = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| state.ui(ui));
            });
            assert!(page.shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Text(t) if t.galley.text().contains("秒后可重新检查"))));
            state.manual_check_after = Some(Instant::now());
            assert!(state.begin_check(&ctx, None, || Ok(None)));
        }
    }

    #[test]
    fn update_service_distinguishes_rate_limits_from_access_denied() {
        for (code, headers, body, limited) in [
            (429, "", "", true),
            (403, "X-RateLimit-Remaining: 0\r\n", "", true),
            (403, "Retry-After: 60\r\n", "", true),
            (403, "", r#"{"message":"You have exceeded a secondary rate limit."}"#, true),
            (403, "X-RateLimit-Remaining: 59\r\n", r#"{"message":"Forbidden"}"#, false),
        ] {
            let response = format!("HTTP/1.1 {code} Error\r\n{headers}\r\n{body}").parse().unwrap();
            let message = check_error(ureq::Error::Status(code, response));
            assert!(message.contains(if limited { "暂时限流" } else { "拒绝访问" }), "{message}");
        }
    }

    #[test]
    fn background_checks_do_not_overlap_active_work() {
        let mut state = State::default();
        let ctx = egui::Context::default();
        assert!(state.begin_check(&ctx, Some(Instant::now() + STARTUP_WINDOW), || Ok(None)));
        assert!(!state.begin_check(&ctx, None, || panic!("已有任务时不应发起检查")));
        assert!(matches!(state.rx.as_ref().unwrap().recv_timeout(Duration::from_secs(3)), Ok(Event::Checked(Ok(None)))));
    }

    #[test]
    fn update_requests_use_configured_proxy() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let proxy = format!("http://{}", listener.local_addr().unwrap());
        let worker = std::thread::spawn(move || {
            let start = std::time::Instant::now();
            loop {
                if let Ok((mut stream, _)) = listener.accept() {
                    stream.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                    let mut request = [0; 4096];
                    let n = stream.read(&mut request).unwrap();
                    assert!(String::from_utf8_lossy(&request[..n]).starts_with("GET http://127.0.0.1:1/update.zip"));
                    stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok").unwrap();
                    return;
                }
                if start.elapsed() > Duration::from_secs(3) { return; }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let result = update_agent_builder(Some(&proxy), Duration::from_millis(200)).unwrap().build()
            .get("http://127.0.0.1:1/update.zip").call();
        worker.join().unwrap();
        assert_eq!(result.unwrap().into_string().unwrap(), "ok");
    }

    #[test]
    fn stalled_update_response_times_out() {
        for (scheme, body) in [("http", false), ("https", false), ("http", true)] {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("{scheme}://{}", listener.local_addr().unwrap());
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            if body {
                stream.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                stream.read(&mut [0; 4096]).unwrap();
                stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n").unwrap();
            }
            std::thread::sleep(Duration::from_millis(1200));
        });
        let start = std::time::Instant::now();
        let result = update_agent_builder(None, Duration::from_millis(100)).unwrap().build().get(&url).call();
        if body { assert!(result.unwrap().into_string().is_err()); }
        else { assert!(result.is_err()); }
        let elapsed = start.elapsed();
        worker.join().unwrap();
        assert!(elapsed < Duration::from_secs(1), "等待响应超时未生效：{elapsed:?}");
        }
    }
    fn release(tag: &str) -> serde_json::Value {
        serde_json::json!({"tag_name":tag,"draft":false,"prerelease":false})
    }
    #[test]
    fn compares_versions_numerically_and_never_downgrades() {
        for tag in ["v0.6.40", "0.10.0", "v1.0.0"] {
            assert_eq!(parse_release(&release(tag), "0.6.39"), Ok(Some(tag.into())));
        }
        for tag in ["v0.6.39", "v0.6.9", "v0.5.99"] {
            assert_eq!(parse_release(&release(tag), "0.6.39"), Ok(None));
        }
    }
    #[test]
    fn rejects_invalid_and_unpublished_releases() {
        for tag in ["", "latest", "v1.0", "v1.0.0.1", "v1.0.0-beta", "v+1.0.0"] {
            assert!(parse_release(&release(tag), "0.6.39").is_err());
        }
        for field in ["draft", "prerelease"] {
            let mut value = release("v1.0.0"); value[field] = true.into();
            assert!(parse_release(&value, "0.6.39").is_err());
        }
        assert!(parse_release(&serde_json::json!({}), "0.6.39").is_err());
    }
    #[test]
    fn only_matching_verified_windows_package_can_install() {
        let mut value = release("v0.6.40");
        value["body"] = "更新说明".into();
        value["assets"] = serde_json::json!([{"name":"Daozai-v0.6.40-windows-x64.zip",
            "browser_download_url":format!("{REPOSITORY}/releases/download/v0.6.40/Daozai-v0.6.40-windows-x64.zip"),
            "size":123,"digest":format!("sha256:{}", "a".repeat(64))}]);
        let parsed = release_info(&value, "0.6.39").unwrap().unwrap();
        assert!(parsed.package.is_some()); assert_eq!(parsed.notes, "更新说明");
        for (field, bad) in [("name", serde_json::json!("source.zip")), ("browser_download_url", serde_json::json!("https://example.com/download.zip")),
            ("digest", serde_json::Value::Null), ("digest", serde_json::json!("sha256:bad")), ("size", serde_json::json!(0))] {
            let mut invalid = value.clone(); invalid["assets"][0][field] = bad;
            assert!(release_info(&invalid, "0.6.39").unwrap().unwrap().package.is_none());
        }
    }
    #[test]
    fn download_rejects_truncation_corruption_excess_and_cancellation() {
        let data = b"verified update";
        let package = Package { url: String::new(), size: data.len() as u64,
            hash: ring::digest::digest(&ring::digest::SHA256, data).as_ref().iter().map(|b|format!("{b:02x}")).collect() };
        let cancel = AtomicBool::new(false); let mut output = Vec::new(); let mut progress = 0.0;
        transfer(&mut &data[..], &mut output, &package, &cancel, |value| progress = value).unwrap();
        assert_eq!(output, data); assert_eq!(progress, 1.0);
        for bad in [&data[..3], &b"corrupted data!"[..], &b"verified update excess"[..]] {
            assert!(transfer(&mut &bad[..], &mut Vec::new(), &package, &cancel, |_|{}).is_err());
        }
        cancel.store(true, Ordering::Relaxed);
        assert!(transfer(&mut &data[..], &mut Vec::new(), &package, &cancel, |_|{}).unwrap_err().contains("取消"));
    }
    #[test]
    #[ignore = "需要连接 GitHub"]
    fn live_update_check() { assert!(check().is_ok()); }

    #[cfg(windows)]
    #[test]
    fn installer_accepts_ready_after_five_seconds() {
        let work = std::env::temp_dir().join(format!("daozai-update-slow-{}", std::process::id()));
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(work.join("apply.ps1"), r#"
param($WorkPath, $TargetExe, $ParentProcessId)
Start-Sleep -Seconds 6
[IO.File]::WriteAllText((Join-Path $WorkPath 'ready'), 'ok')
$null = (Get-Process -Id $ParentProcessId).WaitForExit(2000)
"#).unwrap();
        let result = launch_installer(&work);
        std::fs::remove_dir_all(work).unwrap();
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn background_result_and_disconnect_clear_in_flight_state() {
        let ctx = egui::Context::default();
        for disconnected in [false, true] {
            let (tx, rx) = mpsc::channel();
            if !disconnected { tx.send(Event::Checked(Ok(None))).unwrap(); }
            drop(tx);
            let mut state = State::default(); state.rx = Some(rx);
            state.automatic_check_until = Some(Instant::now() + STARTUP_WINDOW);
            let _ = ctx.run(Default::default(), |ctx| {
                state.poll(ctx);
                egui::CentralPanel::default().show(ctx, |ui| state.ui(ui));
            });
            assert!(state.rx.is_none());
            assert!(state.automatic_check_until.is_none());
            assert_eq!(!state.message.is_empty(), disconnected);
        }
    }

    #[test]
    fn cancellation_before_install_handoff_keeps_the_app_open() {
        let mut state = State::default();
        let (tx, rx) = mpsc::channel(); state.rx = Some(rx);
        state.cancel = Some(Arc::new(AtomicBool::new(true)));
        let work = std::env::temp_dir().join(format!("daozai-cancel-test-{}", std::process::id()));
        std::fs::create_dir_all(&work).unwrap();
        tx.send(Event::Ready(work.clone())).unwrap();
        state.poll(&egui::Context::default());
        assert_eq!(state.message, "下载已取消");
        assert!(state.rx.is_none()); assert!(!work.exists());
    }

    #[test]
    fn only_a_new_release_opens_the_update_dialog() {
        for result in [Ok(None), Err("网络失败".into()), Ok(Some(Release {
            version: "v0.6.40".into(), notes: String::new(), page: RELEASES.into(), package: None,
        }))] {
            let expected = matches!(&result, Ok(Some(_)));
            let mut state = State::default();
            let (tx, rx) = mpsc::channel(); state.rx = Some(rx);
            tx.send(Event::Checked(result)).unwrap();
            state.poll(&egui::Context::default());
            assert_eq!(state.dialog_open, expected);
            assert_eq!(state.focus_requested, expected);
        }
    }

    #[test]
    fn dismissing_update_dialog_cancels_download_and_keeps_release_available() {
        let mut state = State::default(); state.dialog_open = true;
        state.result = Some(Ok(Some(Release { version: "v0.6.40".into(), notes: String::new(), page: RELEASES.into(), package: None })));
        let cancel = Arc::new(AtomicBool::new(false)); state.cancel = Some(cancel.clone());
        state.dismiss();
        assert!(!state.dialog_open); assert!(cancel.load(Ordering::Relaxed));
        assert!(matches!(state.result, Some(Ok(Some(_)))));
    }

    #[test]
    #[ignore = "按需导出发现新版时的设置界面，使用独立数据目录"]
    fn available_update_preview() {
        let dest = std::path::PathBuf::from(std::env::var_os("DAOZAI_UPDATE_PREVIEW_DIR").expect("需指定预览目录"));
        std::fs::create_dir_all(&dest).unwrap();
        let old = std::env::var_os("DAOZAI_DATA_DIR");
        std::env::set_var("DAOZAI_DATA_DIR", dest.join("data"));
        let ctx = egui::Context::default();
        let mut app = crate::app::App::new(&ctx, Default::default());
        app.updates.result = Some(Ok(Some(Release { version: "v0.6.63".into(),
            notes: "- 更新下载支持 Windows 系统代理\n- 连接失败及时提示，避免长时间停在 0%".into(), page: RELEASES.into(),
            package: Some(Package { url: String::new(), size: 100, hash: String::new() }) })));
        app.updates.dialog_open = true;
        app.settings_tab = 9;
        app.settings_open = false;
        ctx.set_embed_viewports(false);
        let output = std::sync::Arc::new(std::sync::Mutex::new(None));
        let capture = output.clone();
        egui::Context::set_immediate_viewport_renderer(move |ctx, mut viewport| {
            let id = viewport.ids.this;
            assert_eq!(id, egui::ViewportId::from_hash_of("daozai-update"));
            let raw = egui::RawInput {
                viewport_id: id,
                viewports: std::iter::once((id, egui::ViewportInfo { native_pixels_per_point: Some(1.0), ..Default::default() })).collect(),
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(520.0, 416.0))),
                ..Default::default()
            };
            *capture.lock().unwrap() = Some(ctx.run(raw, |ctx| (viewport.viewport_ui_cb)(ctx)));
        });
        let mut raster = crate::preview_raster::Raster::new(520, 416);
        for (name, progress, message) in [
            ("update-dialog", None, ""),
            ("update-connecting", Some(0.0), ""),
            ("update-downloading", Some(0.42), ""),
            ("update-failed", None, "连接下载服务器失败，请检查网络或代理，请重试"),
        ] {
        app.updates.cancel = progress.map(|_| Arc::new(AtomicBool::new(false)));
        app.updates.progress = progress.unwrap_or_default();
        app.updates.message = message.into();
        for frame in 0..5 {
            let root = ctx.run(Default::default(), |ctx| app.settings_ui(ctx, false));
            raster.update_textures(&root.textures_delta);
            let child = output.lock().unwrap().take().unwrap();
            raster.update_textures(&child.textures_delta);
            if frame == 4 {
                raster.buf.fill([0.0, 0.0, 0.0, 0.0]);
                raster.draw(&ctx.tessellate(child.shapes, child.pixels_per_point), child.pixels_per_point);
                let mut rgba = Vec::new();
                raster.to_rgba8(&mut rgba);
                image::save_buffer(dest.join(format!("{name}.png")), &rgba, 520, 416, image::ColorType::Rgba8).unwrap();
            }
            raster.free_textures(&root.textures_delta);
            raster.free_textures(&child.textures_delta);
        }
        }
        if let Some(old) = old { std::env::set_var("DAOZAI_DATA_DIR", old); }
        else { std::env::remove_var("DAOZAI_DATA_DIR"); }
    }
}

#[cfg(all(test, windows))]
#[test]
fn update_window_region_excludes_black_corners() {
    use windows::Win32::Graphics::Gdi::*;
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let rect = egui::Rect::from_min_max(egui::pos2(8.0,8.0), egui::pos2(512.0,408.0));
        unsafe {
            let region = update_window_region(rect, scale);
            for (x,y) in [(9.0,9.0),(511.0,9.0),(9.0,407.0),(511.0,407.0),(1.0,208.0)] {
                assert!(!PtInRegion(region,(x*scale) as i32,(y*scale) as i32).as_bool());
            }
            for (x,y) in [(260.0,208.0),(260.0,9.0),(9.0,208.0)] {
                assert!(PtInRegion(region,(x*scale) as i32,(y*scale) as i32).as_bool());
            }
            let _ = DeleteObject(region);
        }
    }
}

#[cfg(test)]
mod update_schedule_tests {
    use super::*;

    #[test]
    fn installer_script_has_exactly_one_bom() {
        // 双 BOM 会让 PowerShell 把第二个 BOM 当字符拼到 `param` 前，
        // 脚本解析即失败、退出码 1 且不写 error.txt。
        let bytes = installer_script();
        let bom = "\u{feff}".as_bytes();
        assert_eq!(&bytes[..bom.len()], bom, "脚本必须以 UTF-8 BOM 开头");
        assert!(!bytes[bom.len()..].starts_with(bom), "脚本出现了双 BOM");
        let text = std::str::from_utf8(&bytes[bom.len()..]).unwrap();
        assert!(
            text.starts_with("param("),
            "BOM 之后应紧接 param，实际是 {:?}",
            &text[..text.len().min(20)]
        );
    }

    #[test]
    fn periodic_check_is_scheduled_with_a_retry_floor() {
        let mut state = State::default();
        assert!(state.next_auto_check.is_none());
        state.remember_check(Duration::ZERO);
        let at = state.next_auto_check.expect("轮询时刻应被写入");
        assert!(at > Instant::now(), "ZERO 延迟不能在同进程里变成立刻重查");
        assert!(at <= Instant::now() + RETRY_INTERVAL);
        state.remember_check(CHECK_INTERVAL);
        assert!(state.next_auto_check > Some(at));
    }

    #[test]
    fn conditional_headers_roundtrip_in_history() {
        let path = std::env::temp_dir().join(format!("daozai-update-headers-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut state = State::default();
        state.history_path = Some(path.clone());
        state.etag = Some("\"v142\"".into());
        state.last_modified = Some("Sat, 28 Nov 2026 02:00:00 GMT".into());
        state.remember_check(Duration::from_secs(3600));
        let loaded = State::load(path.clone(), false);
        assert_eq!(loaded.etag.as_deref(), Some("\"v142\""));
        assert_eq!(loaded.last_modified.as_deref(), Some("Sat, 28 Nov 2026 02:00:00 GMT"));
        assert!(loaded.next_auto_check.is_some());
        // 旧格式（两元素 / v1.4.3 的四元素）必须立即到期并清掉已通知标记。
        std::fs::write(&path, b"[0,null]").unwrap();
        let legacy = State::load(path.clone(), false);
        assert!(legacy.etag.is_none() && legacy.notified_version.is_none());
        assert!(legacy.startup_check_until.is_some() == option_env!("DAOZAI_TEST_BUILD").is_none());
        let future = chrono::Utc::now().timestamp() + 3600;
        std::fs::write(&path, format!(r#"[{future},"v1.4.4",null,null]"#)).unwrap();
        let migrated = State::load(path.clone(), false);
        assert!(migrated.notified_version.is_none());
        assert!(migrated.startup_check_until.is_some() == option_env!("DAOZAI_TEST_BUILD").is_none());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn html_or_broken_github_response_is_not_reported_as_format_error() {
        let format_err = crate::t!("updates.invalid_update_data_try_again_later").to_owned();
        let network_err = crate::t!("updates.could_not_reach_the_update_service_check_your_co").to_owned();
        // 代理/防火墙/门户页返回 200 HTML：应是连接/服务异常，而不是「格式异常」。
        assert_eq!(parse_github_body("text/html; charset=utf-8", b"<html>blocked</html>", "1.5.2").unwrap_err(), network_err.clone());
        assert_eq!(parse_github_body("application/json", b"  <!doctype html>", "1.5.2").unwrap_err(), network_err);
        // 真正的坏 JSON / 空响应才是格式异常。
        assert_eq!(parse_github_body("application/json", b"{\"draft\":", "1.5.2").unwrap_err(), format_err.clone());
        assert_eq!(parse_github_body("application/json", b"", "1.5.2").unwrap_err(), format_err);
        // 合法响应：能解析并识别新版本；同版本返回 None。
        let release = serde_json::json!({
            "draft": false, "prerelease": false, "tag_name": "v9.9.9",
            "body": "notes", "assets": []
        }).to_string();
        let parsed = parse_github_body("application/json; charset=utf-8", release.as_bytes(), "1.5.2").unwrap().unwrap();
        assert_eq!(parsed.version, "v9.9.9");
        assert_eq!(parsed.notes, "notes");
        assert!(parse_github_body("application/json", release.as_bytes(), "9.9.9").unwrap().is_none());
        // 非 semver tag 仍按格式异常拒绝（不会误当成新版本）。
        let weird = serde_json::json!({"draft": false, "prerelease": false, "tag_name": "nightly", "assets": []}).to_string();
        assert_eq!(parse_github_body("application/json", weird.as_bytes(), "1.5.2").unwrap_err(), format_err);
    }

    #[test]
    fn gitee_fallback_triggers_on_fast_github_failure_and_on_slow_success() {
        let ok = Ok(None);
        let err: Result<Option<Release>, String> = Err("blocked".into());
        assert!(!should_try_gitee(&ok, Duration::from_millis(200)), "GitHub 快速成功且无更新：不查 Gitee");
        assert!(should_try_gitee(&err, Duration::from_millis(20)), "GitHub 快速失败（403/断网/HTML）也要回退 Gitee");
        assert!(should_try_gitee(&ok, Duration::from_millis(1500)), "GitHub 超过 1.2s 时切 Gitee 加速");
        assert!(should_try_gitee(&err, Duration::from_millis(1500)), "GitHub 慢且失败：回退 Gitee");
    }
}
