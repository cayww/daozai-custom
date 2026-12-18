//! App 的 frame 相关方法。
use super::*;

/// 选中「玻璃透镜」皮肤时作为内置 WGSL 材质走 D3D11 转译路径，与液态玻璃区分。
/// 内置玻璃透镜已改为 HLSL 预编译 PS（glass_lens_ps.bin），由 runtime 直接加载。
impl App {
    /// v0.5.4：把系统音量与蓝牙设备状态同步进界面；只在连接/断开时提示一次。
    pub(super) fn sync_device(&mut self, env: &Env) {
        // 与上游 v0.6.70 对齐：设备列表必须先同步，且不受"连接提示开关"影响。
        // 2.4G 接收器由 Env.receivers 提供；漏掉这段时设备实际连着，页上却显示未连接。
        if !(self.open && self.page == BLUETOOTH_PAGE) { self.wireless_enter_at = None; }
        // 离开置物架/剪贴板页或收起时释放图片缩略图纹理，回到页面再按需解码。
        if !(self.open && self.page == SHELF_PAGE) && !self.clip_thumbs.is_empty() {
            self.clip_thumbs.clear();
        }
        self.track_wireless_changes(&env.bt);
        self.wireless_devices = env.bt.clone();
        if self.module_on(BLUETOOTH_PAGE) {
            self.wireless_devices.extend(env.receivers.iter().cloned());
        }
        if self.wireless_focus.as_ref().is_some_and(|id| !self.wireless_devices.iter().any(|d| &d.id == id)) {
            self.wireless_focus = None;
        }
        if self.t >= self.volume_quiet_until {
            if let Some(v) = env.volume {
                self.volume_ui = Some(v);
            }
        }
        let battery_enabled = self.settings.bluetooth_battery_notifications && self.module_on(BLUETOOTH_PAGE);
        let connection_enabled = self.settings.bluetooth_notifications;
        if !battery_enabled || !connection_enabled {
            let enabled = |a: &crate::extras::Alert| {
                a.source != crate::extras::AlertSource::Internal || a.title != "蓝牙设备"
                    || if a.page == BLUETOOTH_PAGE { battery_enabled } else { connection_enabled }
            };
            self.alerts.retain(&enabled);
            if self.notice.as_ref().is_some_and(|a| !enabled(a)) { self.notice = None; }
        }
        if !connection_enabled {
            self.bt_shown.clear();
            self.bt_initialized=false;
            return;
        }
        if !env.bt_ready { return; }
        // 只把首次完整扫描作为基线，之后的连接变化都应提示。
        if !self.bt_initialized {
            self.bt_initialized = true;
            self.bt_shown = env.bt.iter().filter(|d| d.connected).cloned().collect();
            return;
        }
        let connected: Vec<_> = env.bt.iter()
            .filter(|d| d.connected && !self.bt_shown.iter().any(|old| old.id == d.id))
            .cloned().collect();
        let disconnected: Vec<_> = self.bt_shown.iter()
            .filter(|d| !env.bt.iter().any(|new| new.connected && new.id == d.id))
            .cloned().collect();
        for device in &connected { self.bluetooth_alert(device, true); }
        for device in &disconnected { self.bluetooth_alert(device, false); }
        self.bt_shown = env.bt.iter().filter(|d| d.connected).cloned().collect();
    }
    /// 距离上次交互的秒数（小精灵出现的依据）。
    pub fn idle_for(&self) -> f64 {
        self.system_idle.unwrap_or(self.t - self.last_input)
    }
    #[cfg(windows)]
    pub fn wireless_compat_store(&self) -> crate::bt::compat::Store {
        #[cfg(feature="sdk-js")]
        let store = self.plugins.wireless_store();
        #[cfg(not(feature="sdk-js"))]
        let store = crate::bt::compat::Store::default();
        store.with_component(self.wireless_enhancement.clone())
    }
    /// 当前激活的 D3D11 材质包（方案 B；不依赖已退役的 sdk-material/wgpu 栈）。
    #[cfg(all(windows, feature="sdk-js"))]
    pub fn material_spec(&self) -> Option<crate::local_plugins::MaterialSpec<'_>> {
        self.plugins.active_material()
    }
    /// 取消材质包激活，回退到内置液态玻璃 pass。
    #[cfg(all(windows, feature="sdk-js"))]
    pub fn deactivate_material(&mut self) -> Result<(), String> {
        self.plugins
            .activate_material(None, false)
            .map_err(|error| error.to_string())
    }
    /// 模块是否开启（与「页面管理」里的页面开关一致）。
    pub fn module_on(&self,page:usize)->bool {
        self.settings.visible_pages.get(page).copied().unwrap_or_else(||page-PAGE_NAMES.len()<self.status_page_count())
    }
    /// 旧版设置页里「新邮件提醒」「开启 AI 额度」与页面管理的模块开关是两层开关。
    /// 合并后只保留模块开关：旧的内部开关关着时，迁移为模块关闭，内部开关恢复为开。
    /// 只剩这一个页面、模块关不掉时保持原样，不改变已有行为。
    pub fn migrate_merged_switches(&mut self){
        let mut settings_changed=false;
        if !self.settings.mail_enabled {
            self.set_page_visible(MAIL_PAGE,false);
            if !self.settings.visible_pages[MAIL_PAGE] {self.settings.mail_enabled=true;settings_changed=true;}
        }
        if !self.quota.config.enabled {
            self.set_page_visible(QUOTA_PAGE,false);
            if !self.settings.visible_pages[QUOTA_PAGE] {self.quota.config.enabled=true;self.quota.config.save();settings_changed=true;}
        }
        if settings_changed {self.settings.save();}
    }
    /// 插件常驻胶囊点击：根据声明打开临时查看页或执行快捷动作。
    #[cfg(feature="sdk-js")]
    pub(crate) fn click_pinned(&mut self, ctx: &egui::Context, id: &str, primary: crate::sdk_spike::local::PinnedPrimary) {
        use crate::sdk_spike::local::PinnedActionResult;
        self.sync_status_pages();
        let Some(index)=self.status_pages.iter().position(|(source,_)|source==id) else {return;};
        let page=PAGE_NAMES.len()+index;
        match primary {
            crate::sdk_spike::local::PinnedPrimary::Page => { self.show_page(page); return; }
            crate::sdk_spike::local::PinnedPrimary::View { view, item } => {
                if !self.plugins.open_pinned_entry(id, &view, item.as_deref()) {return;}
            }
            crate::sdk_spike::local::PinnedPrimary::Action { action, label } => {
                let feedback=match self.plugins.submit_pinned_action(ctx,id,&action,&label) {
                    PinnedActionResult::Copied => Some(crate::t!("app.copied")),
                    PinnedActionResult::Opened => Some(crate::t!("app.link_opened")),
                    PinnedActionResult::Queued => Some(crate::t!("app.running")),
                    PinnedActionResult::Unavailable => Some(crate::t!("app.action_unavailable")),
                    PinnedActionResult::NeedsPage => None,
                };
                if let Some(message)=feedback {
                    self.say(message);
                    self.toast_below=true;
                    return;
                }
            }
        }
        self.pinned_return_page.get_or_insert(self.page);
        self.turn_to_page(page,1.0);
        self.hover_lock=false;
        self.forced_open_until=0.0;
        self.expand_page();
    }
    /// 常驻内容缩放：有插件停靠内容或歌词时不压缩，保证内容完整可读。
    pub(super) fn resident_fit(&self)->f32 {
        #[cfg(feature="sdk-js")]
        if !self.pinned_displays.is_empty() { return 1.0; }
        if self.island_lyrics_active() { return 1.0; }
        (self.resident_limit()/self.resident.target.width).min(1.0)*self.resident_squeeze()
    }
    /// 慢帧日志用：当前页与展开状态。
    pub fn debug_state(&self) -> (usize, bool) {
        (self.page, self.open)
    }
    pub(super) fn dots_target(&mut self) {
        for (i, d) in self.dots.iter_mut().enumerate() {
            d.target = if i == self.page { 16.0 } else { 4.0 };
        }
        #[cfg(feature="sdk-js")]
        {
            // 状态页数量变化时同步弹簧数量，避免 nav() 越界。
            if self.status_dots.len()!=self.status_pages.len() {
                self.status_dots=(0..self.status_pages.len())
                    .map(|i|Spring::new(if PAGE_NAMES.len()+i==self.page {16.0}else{4.0},380.0,0.86)).collect();
            }
            for (i,d) in self.status_dots.iter_mut().enumerate() {
                d.target=if PAGE_NAMES.len()+i==self.page {16.0}else{4.0};
            }
        }
    }
    pub(crate) fn effective_minimal(&self)->bool {self.settings.minimal || self.browser_minimal_active}
    /// 下载流程是否活跃：状态总线里有下载聚合条目（id == "dl"）。
    /// 下载中 / 完成 / 取消的提示期间都算活跃，此时岛不避让、保持常驻显示。
    pub(crate) fn download_active(&self)->bool {
        self.status_live.iter().any(|s| (s.id == "dl" || s.id.starts_with("dl-")) && !s.banner_only)
    }
    pub(crate) fn pet_enabled(&self)->bool {self.settings.pet && !self.effective_minimal() && !self.side()}
    pub(crate) fn pet_space(&self)->f32 {if self.pet_enabled(){44.0}else{0.0}}
    pub fn set_pet(&mut self,enabled:bool) {
        self.settings.pet=enabled;if enabled {self.settings.minimal=false;}self.settings.save();
    }
    pub fn set_minimal(&mut self,enabled:bool) {
        self.settings.minimal=enabled;if enabled {self.settings.pet=false;}self.settings.save();
    }
    pub(super) fn base_size(&self) -> (f32, f32) {
        if !self.compact_notices()&&!self.open {
            if let Some(a)=&self.notice {let (width,height)=self.notice_size(a);return (width+self.pet_space(),height);}
        }
        if self.side() {
            // 左右停靠：竖向胶囊（通知仍是贴边滑出的横向卡片，见上）。
            return self.side_base_size(self.effective_minimal()&&self.notification_bell().is_none());
        }
        if self.island_lyrics_active() {
            (self.lyric_bar_width(),BAR_H)
        } else if self.effective_minimal()&&self.notification_bell().is_none() {
            (BAR_W_MIN, BAR_H_MIN)
        } else {
            (self.resident.target.width.min(self.resident_limit()), BAR_H)
        }
    }
    /// 入口视觉同步：玻璃档位/主题/形变参数、浏览器最小态与截图坐标。
    pub(super) fn sync_visual_env(&mut self, env: &Env, win: Rect, dt: f32) {
        let render_skin = self.effective_skin();
        let glass_pass = self.needs_glass_pass();
        if glass_pass {
            // 桌面拓扑检测放在这里（而不是只放在抓屏路径）：切显示模式时岛仔多半
            // 是收起态、根本不抓屏，只在抓屏时检测会整段错过 —— 展开后仍用旧拓扑
            // 的背景，玻璃直接花掉。内部自带 ~100ms 降频，开销可忽略。
            crate::wgc::poll_topology();
            // 液态玻璃的背景来自实时抓屏，有动画/悬停/拖动时要保持高节拍。
            // 外圈叠加型材质（如跑马灯）同样需要持续刷新材质 pass。
            let cursor_in_window = env.cursor.is_some_and(|p| win.contains(p));
            // 激活的插件外观材质通常自带持续动画（虹彩光浪/方块三界/小柴/液态流动等）：
            // 静止空闲时也从 idle_fps 提到 30fps，否则 15fps 下动效明显发顿；交互/形变时
            // 仍满帧 60fps，深休眠仍按 deep_sleep 降到 1Hz。内置玻璃皮肤保持原档位。
            #[cfg(all(windows, feature="sdk-js"))]
            let plugin_material = self.active_plugin_material().is_some();
            #[cfg(not(all(windows, feature="sdk-js")))]
            let plugin_material = false;
            self.glass_tick = if render_skin.is_gpu_glass() {
                let tick = crate::core::frame::glass_tick(render_skin, self.glass_morph, self.ctl_down, cursor_in_window);
                if tick == 3 && plugin_material { 2 } else { tick }
            } else if self.glass_morph > 0.01 || self.ctl_down || cursor_in_window {
                1
            } else if plugin_material {
                2
            } else {
                3
            };
        } else {
            self.glass_tick = 0;
        }
        // 叠加型材质 + GPU 玻璃基础皮肤时，材质 pass 之前还要先画一遍底座玻璃 pass：
        // 液态玻璃走内置 HLSL 玻璃 pass；玻璃透镜 / 长虹玻璃走 lens 家族 HLSL PS（带投影）。
        let lens_skin = self.settings.skin.spec().shader.is_hlsl_body();
        let lens_under = lens_skin && self.material_overlay();
        crate::gpu_glass::set_material_glass_under(self.hlsl_glass_pass() || lens_under);
        // 内置玻璃透镜 / 长虹玻璃走 HLSL 预编译 PS；fluted_hlsl 决定 runtime 选 lens_ps 还是 fluted_ps。
        // 叠加型材质（多彩描边等）叠在其上时保留底座，lens_hlsl 仍有效（HLSL 底座带投影）。
        let effective_shader = self.effective_skin().spec().shader;
        let lens_hlsl = effective_shader.is_hlsl_body() || (lens_skin && self.material_overlay());
        crate::gpu_glass::set_lens_hlsl(lens_hlsl);
        crate::gpu_glass::set_fluted_hlsl(effective_shader == crate::skin_spec::ShaderKind::Fluted);
        // 选哪份预编译 PS（1=Lens,2=Fluted,3=Lava,4=Neon,5=Frost,6=Ripple）：本帧有效皮肤或叠加材质下的基础皮肤。
        let hlsl_code = if effective_shader.is_hlsl_body() { effective_shader.hlsl_code() }
            else if lens_skin && self.material_overlay() { self.settings.skin.spec().shader.hlsl_code() }
            else { 0 };
        crate::gpu_glass::set_skin_hlsl(hlsl_code);
        // 外圈叠加/收起态覆盖材质 + egui 自绘岛体的皮肤：材质 pass 以 PaintCallback
        // 标记插在「岛体底色之后、内容之前」，运行时在 egui 形状流此处切成两段绘制。
        crate::gpu_glass::set_material_via_callback(
            self.material_overlay() && !self.effective_skin().is_gpu_glass(),
        );
        crate::gpu_glass::set_time(self.t as f32);
        // 液态玻璃深/浅主题：自动模式按 OKLab 感知亮度判断（0.61/0.73 滞回避免闪），
        // 手动模式直接固定深或浅；WCAG luma 只做极端值兜底：过亮必须深墨字、过暗必须白字。
        // GPU 透镜已在展开期提前放行，矢量预览与 GPU 读同一个 liquid_k，
        // 所以自动主题持续跟随实时采样，不再锁快照——否则会停在收起态的壁纸色。
        let tone=crate::gpu_glass::background_tone();
        let wcag=crate::gpu_glass::background_luma();
        let target=crate::core::frame::liquid_target(
            self.settings.liquid_theme,tone,wcag,self.liquid_k,
        );
        self.liquid_k+=(target-self.liquid_k)*(dt as f32*6.0).clamp(0.0,1.0);
        // 形变强度：用展开进度的变化率驱动，按帧衰减。
        // 展开/折叠只有约 100ms，progress 一帧就到 1，所以不能用 progress 本身
        // 做包络；用速度才能在形变期间持续给出「玻璃被拉动」的增强。
        let prog=self.progress().clamp(0.0,1.0);
        let dp=((prog-self.last_progress)/dt.max(0.001)).abs();
        self.last_progress=prog;
        self.glass_morph=(self.glass_morph*0.74).max((dp*0.30).min(1.0));
        // 形变强度倍数来自设置项，每帧同步给着色器（成本就是一次原子写）。
        crate::gpu_glass::set_morph_scale(self.settings.liquid_morph);
        if render_skin.spec().shader == crate::skin_spec::ShaderKind::Lens {
            // 玻璃透镜：暗色棚灯光学——更强的色散与折射、更细更亮的边缘高光，
            // 与液态玻璃的柔和磨砂观感明显区分（参数不写入用户设置）。
            crate::gpu_glass::set_liquid_optics(24.0, 10.0);
            crate::gpu_glass::set_liquid_look(1.2, 44.0, 1.2, 0.98);
        } else {
            crate::gpu_glass::set_liquid_optics(self.settings.liquid_refract_px,self.settings.liquid_chroma_px);
            crate::gpu_glass::set_liquid_look(self.settings.liquid_blur_px,self.settings.liquid_band_px,self.settings.liquid_edge_w_px,self.settings.liquid_edge_op);
        }
        #[cfg(windows)]
        crate::d3d11::wgc_capture::set_cursor_capture(self.settings.liquid_cursor_capture);
        // 高光跟随鼠标：迁移到 D3D11 时漏接的线——之前 shader 的 lightcfg.x 恒为 0，
        // 滑杆怎么拖都只出固定左上光。每帧同步，拖滑杆立即生效。
        crate::gpu_glass::set_light_follow(self.settings.liquid_light_mode);
        // 岛体投影开关：投影已移到 HLSL 玻璃 pass 里画，egui 侧不再画。
        crate::gpu_glass::set_shadow(self.settings.liquid_shadow);
        // 材质清单 material.shadow（0..1.5）缺省 1.0：作为投影强度系数，同时作用于
        // egui 多层落影与 HLSL 投影 pass（lightcfg.z 传系数而非 0/1）。
        crate::gpu_glass::set_material_shadow_scale(self.material_shadow().unwrap_or(1.0));
        if let Some(at_top)=env.browser_at_top {self.browser_at_top=at_top;}
        self.screen=env.screen;
        self.window_origin=env.window_origin;
        self.cursor_win=env.cursor;
        if render_skin.is_glass() {
            self.glass_tint=crate::core::frame::glass_tint_step(
                render_skin,env.backdrop,env.glass_blur,self.glass_tint,dt,
            );
        }
        // 下载流程（下载中/完成/取消的提示）活跃时不避让，保持常驻显示，
        // 下载流程活跃时保持常驻，否则浏览器全屏时下载进度/结果会被收成细线看不见。
        let browser_minimal=self.settings.browser_minimal && self.browser_at_top && !self.download_active();
        if browser_minimal && !self.browser_minimal_active && !self.hold_open {
            self.open=false;
            self.hover_lock=!self.hold_open;
            self.hover_since=None;
            self.leave_since=None;
            self.hover_open_area=None;
            self.forced_open_until=0.0;
        }
        self.browser_minimal_active=browser_minimal;
    }
    /// MAA 日志轮询：仅在启用时跟随 asst.log / gui.log，否则清空读取器与状态。
    pub(super) fn poll_maa(&mut self) {
        // MAA 对接：仅在通知名单里开启 MAA 时跟随日志；关掉即停（不读盘）。
        // asst.log 提供一次性事件（公招高星/出错），gui.log 提供任务队列进度（常驻胶囊）。
        if self.maa_enabled() {
            let dir=self.maa_log_path().and_then(|p|p.parent().map(|d|d.to_path_buf()));
            self.maa.watch.follow(dir.as_ref().map(|d|d.join("asst.log")));
            for line in self.maa.watch.poll_lines() {
                if let Some(event)=crate::maa::parse_callback(&line) { self.maa_event(event); }
            }
            self.maa.prog.follow(dir.as_ref().map(|d|d.join("gui.log")));
            for line in self.maa.prog.poll_lines() { self.maa.tracker.feed(&line); }
            self.refresh_maa_status();
        } else {
            self.maa.watch.follow(None);
            self.maa.prog.follow(None);
            self.maa.tracker.reset();
            self.maa.status=None;
        }

    }
    /// 上游 v0.6.70：常驻区比展开面板还宽时（比如开了综合监测），展开、收起途中
    /// 岛宽会先窄于常驻内容；让常驻内容跟着岛宽等比收拢，而不是被岛边缘直接切掉。
    pub(super) fn resident_squeeze(&self)->f32 {
        if self.side()||self.island_lyrics_active()||self.notice.is_some() {return 1.0;}
        let content=self.resident.target.width.min(self.resident_limit());
        (self.w.pos/content.max(1.0)).clamp(0.5,1.0)
    }
    /// 0 = 药丸，1 = 完整面板（展开时可略超过 1）。
    #[cfg(test)]
    pub(crate) fn current_width(&self) -> f32 { self.w.pos+self.notice_width.pos }
    pub fn progress(&self) -> f32 {
        let (bw, bh) = self.base_size();
        // 左右停靠时面板沿水平方向从边缘滑出，用宽度衡量展开程度。
        if self.side() {return (self.w.pos - bw) / (PW - bw).max(1.0);}
        (self.h.pos - bh) / (self.page_height.pos - bh).max(1.0)
    }
    // ---------------------------------------------------------------
    // 每帧入口
    // ---------------------------------------------------------------
    /// 把当前激活的插件材质同步到 D3D11 运行时（源码未变时只更新参数，不会重复编译）。
    /// 外壳在每帧 render 之前会先调一次：运行时随即在 App 跑 UI 之前完成材质类型探测，
    /// 这样切换材质当帧的 effective_skin / PaintCallback 判断就是正确分类，不闪帧。
    /// 不再把 settings.skin 改写为「插件材质」：整套外观型材质由 effective_skin()
    /// 临时接管渲染；仅外圈叠加型材质（跑马灯等）保留用户选择的皮肤作为基础外观。
    /// 内置玻璃透镜已改为 HLSL 预编译 PS（glass_lens_ps.bin），由 gpu_glass::lens_hlsl
    /// 标志在 runtime 里直接选 PS，不再需要 WGSL 转译或 set_base_lens 底座。
    #[cfg(all(windows, feature="sdk-js"))]
    pub fn sync_active_material(&mut self) {
        let builtin_lens = self.settings.skin.spec().shader.is_hlsl_body();
        let applied = if let Some(spec) = self.plugins.active_material() {
            // 选中的插件材质优先于皮肤（含玻璃透镜）：整套外观型接管岛体；
            // 仅外圈叠加型叠在皮肤上，底座由 set_base_lens / HLSL 玻璃 pass 提供。
            crate::local_plugins::material_d3d11::set_active(
                Some(spec.id), spec.entry, spec.source, spec.params,
                spec.layer.map_or(0, |layer| layer.code()),
            )
        } else if builtin_lens {
            // 内置玻璃透镜已改为 HLSL 预编译 PS（glass_lens_ps.bin），不再走 WGSL 转译。
            // 清掉可能残留的转译材质，避免 runtime 误用 material_ps。
            crate::local_plugins::material_d3d11::clear();
            Ok(())
        } else {
            crate::local_plugins::material_d3d11::clear();
            Ok(())
        };
        // 安装时已经校验过；这里失败就回退内置玻璃，不逐帧弹提示打扰用户。
        if let Err(error) = applied {
            crate::wgc::log(&format!("材质包加载失败：{error}"));
        }
    }
    #[cfg(not(all(windows, feature="sdk-js")))]
    pub fn sync_active_material(&mut self) {}

    pub fn frame(&mut self, ui: &mut egui::Ui, win: Rect, env: &Env) -> FrameOut {
        let ctx = ui.ctx().clone();
        #[cfg(feature="sdk-js")]
        {
            self.pet.set_body(self.plugins.appearance_pet_body());
            self.plugins.sync_canvas_fonts(&ctx);
            self.pet.expressions.set_sheets(self.plugins.appearance_pet());
        }
        self.sync_active_material();
        let (dt, elapsed) = crate::core::frame::frame_timing(self.last_t, env.t);
        // 控件弹簧要先于页面绘制更新，读不到 egui 的 response，只能问指针状态。
        self.ctl_down = ctx.input(|i| i.pointer.primary_down());
        self.last_t = Some(env.t);
        self.t = env.t;
        self.fullscreen_hidden=env.fullscreen_hidden;
        // 模态文件对话框（选快捷方式/导入文件）会阻塞 UI 循环，say() 记下的起点
        // 还是阻塞前的帧时间，下一帧时间一跳，提示会被判成过期、一帧都看不到。
        // 这里把起点对齐到 say() 之后的第一帧，仍然只用 Env::t，不读系统时钟。
        if self.toast_align {
            if let Some((_,at))=&mut self.toast {*at=self.t;}
            self.toast_align=false;
        }
        self.quota_tick();
        self.weather_tick();
        self.current_hour=env.hour();
        self.system_idle=env.idle_seconds;
        self.dt = dt;
        // 展开瞬间请求立即采样：收起态往往只有壁纸，展开后必须尽快采到真实背景。
        if self.open && !self.was_open { crate::wgc::request_theme_sample(); }
        self.was_open = self.open;
        self.sync_visual_env(env, win, dt);
        if !self.started {
            self.started = true;
            self.last_input = env.t;
            self.last_reminder = env.t;
            self.sit_start = env.t;
            self.page_t0 = env.t - 10.0;
            if self.page==CALENDAR_PAGE {self.request_calendar_month(false);}
        }
        let mut cmds = Vec::new();

        self.tick(env, dt, elapsed);
        #[cfg(all(windows, feature="sdk-js"))]
        self.tick_codex_live(&ctx, env);
        #[cfg(feature="sdk-js")]
        if self.plugins.watch_files_enabled() { ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)); }
        self.sync_device(env);
        self.update_mail_code_alerts(env);
        self.tick_alerts();
        // 上游 v0.6.70：锁屏/全屏/Esc 时收起插件详情，并按设置隐藏通知正文。
        #[cfg(windows)]
        self.tick_plugin_notices(&ctx, env);
        // 插件通知详情展开时独占岛体，普通常驻/面板内容让位。
        #[cfg(windows)]
        let plugin_notice_detail = self.plugin_notice_detail_open();
        #[cfg(not(windows))]
        let plugin_notice_detail = false;
        self.sync_notice_snapshot(dt);
        self.update_media(env,&ctx);
        let bell=self.notification_bell().is_some()&&!self.compact_notices();
        // 手机电量已迁入「无线设备」页，岛仔常驻不再轮询（避免每帧读手机连接卡片）。
        let phone=(None,false);
        // 本机电量与手机电量彻底分开：电量开关只管本机，手机电量开关只管手机，
        // 两个来源各自判断、各自显示，互不影响。
        self.resident_power=(env.battery,env.charging);
        self.phone_resident=phone;
        if self.settings.phone_battery {self.phone_events(phone.0,phone.1);}
        self.pc_events(env.battery,env.charging);
        // 勿扰到点自动解除；同时把设置项归零，避免界面上还显示着「60 分钟」。
        if self.meeting.quiet_until>0.0 && self.t>=self.meeting.quiet_until {self.meeting.quiet_until=0.0;self.settings.quiet_minutes=0;self.settings.save();}
        if self.t-self.meeting.meeting_checked_at>5.0 {self.meeting.meeting_checked_at=self.t;self.meeting_quiet(env);}
        self.tick_snoozed();
        if self.keyword_src!=self.settings.notice_keywords {
            self.keyword_src=self.settings.notice_keywords.clone();
            self.keywords=self.settings.keywords().iter().map(|word|word.to_lowercase()).collect();
        }
        self.clipboard.flush();
        if self.t-self.quota_checked_at>30.0 {self.quota_checked_at=self.t;self.quota_threshold_alert();}
        let mut layout=Layout::new(self.battery_visible(),self.quota_bar_indices().len(),self.player.now.is_island_media()&&!bell,self.pomo.running,bell,self.pet_enabled(),self.weather_pill().is_some());
        let performance_bar=self.performance_on_bar();
        if performance_bar { layout.add_performance(self.settings.performance_bar.width(self.live_performance_metrics(),&self.settings.performance_metric_order)); }
        // [daozai-custom] 对齐上游 v0.6.74：日期常驻时给时钟槽加宽，放日期组。
        let layout_day=if self.settings.resident_date==model::ResidentDate::Off {None}else{
            chrono::NaiveDate::parse_from_str(&env.today,"%Y-%m-%d").ok()
                .and_then(|today|ResidentDay::new(self.settings.resident_date,today))
        };
        if let Some(day)=layout_day.as_ref() {
            let clk=self.settings.show_clock.then(||self.settings.clock_text(&env.clock));
            layout.set_clock_width(day.group_width(ui.ctx(),clk.as_deref()));
        }else{
            let extra=crate::core::frame::clock_extra_width(
                self.settings.clock_period!=0, self.settings.clock_seconds,
            );
            if extra>0.0 {layout.widen_clock(extra);}
        }
        // 两个电量环并排：电池槽加宽 20px，其余槽位自动让开。
        #[cfg(feature="sdk-js")]
        {
            let suppress = false;
            let (mut displays, repaint) = self.plugins.pinned_displays(self.open || suppress);
            self.pinned_frame = PinnedFrame { repaint_after: repaint, animating: false };
            for display in &mut displays { display.measure_width(ui); }
            self.pinned_horizontal_width=WIN_W;
            if !self.side() {
                let widths:Vec<f32>=displays.iter().map(|d|d.width(156.0)).collect();
                let pinned_width: f32=widths.iter().map(|w|w+12.0).sum();
                if pinned_width>0.0 {
                    self.pinned_horizontal_width=(layout.width+pinned_width+32.0+self.unread_stack_len(true)).max(WIN_W);
                }
                layout.append_pinned(&widths,self.resident_limit());
            }
            self.pinned_displays = displays;
            self.visible_plugin_pins.clear();
        }
        // 上游 v0.6.70：无线设备常驻整组接入；放不下就整组隐藏，不挤压其它常驻项。
        // 必须在 reorder 之前 append：让 BLUETOOTH 槽位先存在，reorder 才能按
        // resident_order 把它排到用户拖动的位置（以前在 reorder 之后 append，
        // 导致设置页拖动了无线设备、岛体上却总被追加到最右）。
        let wireless=self.wireless_resident();
        let wireless_w=self.wireless_bar_width();
        let wireless_fits=!wireless.is_empty() && wireless_w<=self.resident_limit()-layout.width-12.0;
        if wireless_fits { layout.append_bluetooth(wireless_w); }
        if !self.settings.resident_order.is_empty() {
            let order: Vec<_> = self.settings.resident_order.iter().filter_map(|item| match item {
                bar::ResidentItem::Builtin(slot) => Some(*slot),
                #[cfg(feature="sdk-js")]
                bar::ResidentItem::Plugin(id) => layout.pinned_slots().zip(&self.pinned_displays)
                    .find_map(|(slot, display)| (display.plugin == *id).then_some(slot)),
                #[cfg(not(feature="sdk-js"))]
                bar::ResidentItem::Plugin(_) => None,
            }).collect();
            layout.reorder(&order);
        }
        if self.battery_ring_count()==2 {layout.widen_battery(20.0);}
        for (position,extra) in self.quota_balance_layout(&ctx){layout.balance_tail(position,extra);}
        if self.settings.clock_period!=0 { layout.widen_clock(40.0); }
        if self.settings.clock_seconds { layout.widen_clock(24.0); }
        if let Some(extra)=self.weather_pill_extra(&ctx){ layout.widen(bar::WEATHER,extra); }
        if !self.settings.show_clock {layout.hide_clock();}
        // [daozai-custom] 状态总线末位槽：所有上游布局（含 pinned/wireless/reorder/widen）完成后，
        // 状态区只吃剩余空间；不够一个圆环就隐藏。上游布局一行不改，合并时无需处理。
        let status_width=self.status_total_width();
        if status_width>0.0 { layout.add_status(status_width,self.resident_limit()); }
        if self.pet_enabled() {
            if let Some(a)=self.notice.as_ref().filter(|_|!self.compact_notices()&&!self.open){layout.x[bar::PET]=Some(22.0-(self.notice_size(a).0+self.pet_space())/2.0);}
            else if self.island_lyrics_active() {
                // 与歌词共用同一个 `left` 基准：宠物固定贴在封面右侧，
                // 专注模式 / 宽度动画改变 content_width 时也不会漂进歌词区。
                let base=if cfg!(test) {self.lyric_bar_width()} else {self.w.pos.max(self.lyric_bar_width()-self.lyric_focus_space())};
                let pet_center=self.lyric_lane().map(|(p,_)|p).unwrap_or(60.0);
                layout.x[bar::PET]=Some(pet_center-base/2.0);
            }
        }
        // 性能采样：仅在性能页可见或常驻性能槽开启时 tick。
        let performance_visible=!env.fullscreen_hidden && !env.screen_locked &&
            (self.open&&self.page==PERFORMANCE_PAGE || self.settings.show_performance && self.notice.is_none());
        // 上游 v0.6.73 把 tick 改名 tick_requested，多一个「常驻功耗位」参数：
        // 收起态常驻栏若勾了 CPU/GPU 功耗，要继续采样，否则读数一直是「—」；
        // 展开看性能详情时 detail 已涵盖，不必再额外要求。
        let resident_power=if performance_visible && !self.open && self.settings.show_performance {
            self.settings.performance_visible_metrics() & crate::performance::Metric::POWER_MASK
        } else {0};
        self.performance.tick_requested(self.module_on(PERFORMANCE_PAGE),performance_visible,self.open&&self.page==PERFORMANCE_PAGE,self.settings.performance_temperature,resident_power,&ctx);
        if self.page!=PERFORMANCE_PAGE {self.performance.view=None;}
        self.resident.step(layout,dt,ctx.style_of(egui::Theme::Dark).animation_time>0.0&&bar::animations_enabled(),false);
        if self.opts.fetch_lyrics {
            self.poll_lyrics();
        }
        self.update_island_lyric_layout(&ctx);
        self.sync_status_bus();

        self.poll_maa();
        // 胶囊皮肤悬浮在屏幕顶边下方。
        let pill = self.settings.island_shape==model::IslandShape::Pill;
        let top = win.top() + if pill { PILL_GAP } else { 0.0 };
        // 底部停靠：region 等矩形按顶部坐标系算出后要沿窗口垂直中线翻转到下部。
        // 本地漏了这一步，导致 Bottom 时岛体画在 win 底部、裁剪区却在顶部 → 内容被裁掉看不见。
        let bottom=self.dock()==model::Dock::Bottom;
        let orient=|r:Rect| if bottom {
            let axis=win.top()+win.bottom();
            Rect::from_min_max(Pos2::new(r.left(),axis-r.bottom()),Pos2::new(r.right(),axis-r.top()))
        }else{r};
        let side = self.side();
        let dock = self.dock();

        let (hovering_files, plugin_drop_hovered) = self.handle_file_drop(&ctx, env, win, dt);

        // ---------- 输入：悬停 ----------
        let p_prev = self.progress();
        // 上游 v0.6.70：常驻图标/通知与主面板共用停靠中线，必要时一起偏移，
        // 命中区域也跟着挪；否则岛体被屏幕边界推开后，图标的 hover 会落在空处。
        let (offset,badge,notice)=self.bar_parts(win,self.island_rect(win,self.w.pos,self.h.pos));
        let cx = win.center().x+offset.x;
        let hit = if side {self.side_hit_rect(win,p_prev,self.page_height.pos).translate(offset)} else {orient(self.hit_rect(cx, top, p_prev))};
        let page_before=self.page;
        let previous_menu=self.shelf_menu_rect.take();
        let inside = crate::core::frame::cursor_in_rects(env.cursor,hit,previous_menu);
        let can_keep_hover = !env.fullscreen_hidden && !env.screen_locked && self.position_drag.is_none();
        if !can_keep_hover || !self.open && !self.hover_lock {
            self.hover_open_area = None;
        }
        let cursor_from_center = env.cursor.map(|c| c - win.center().to_vec2());
        let opening_area_hovered = self.hover_open_area.zip(cursor_from_center)
            .is_some_and(|(area, cursor)| area.contains(cursor));
        let scroll_input_blocked=ctx.input(|i|i.pointer.any_pressed() || i.key_pressed(egui::Key::Escape));
        self.page_scroll_area=self.page_scroll_area.filter(|area|crate::core::frame::keep_page_scroll_area(
            *area,self.open,self.hover_lock,env.fullscreen_hidden,env.screen_locked,env.cursor,scroll_input_blocked,
        ));
        let page_hover=inside || self.page_scroll_area.is_some();
        // 鼠标停在插件胶囊的快捷热区时也算悬停，避免误收起岛体。
        #[cfg(feature="sdk-js")]
        let blocked=crate::core::frame::pinned_entry_blocks_hover(
            env.cursor,self.open,self.pinned_displays.is_empty(),&self.pinned_entry_rects,
        );
        let page_hover=page_hover && !blocked;
        #[cfg(feature="sdk-js")]
        self.pinned_entry_rects.clear();
        // 展开时穿过面板到通知图标之间的空隙也算悬停；按钮仍只在图标本身响应点击。
        let notice_rects: Vec<Rect> = badge.into_iter().chain(notice).collect();
        let on_notice=crate::core::frame::notice_rect_hovered(
            env.cursor,&notice_rects,self.open,side,hit,self.notice_details_rect(notice),
        );
        if !inside && !opening_area_hovered {
            self.hover_lock = false;
        }
        if env.cursor != self.last_cursor || ctx.input(|i| !i.events.is_empty()) {
            if inside || hovering_files || ctx.input(|i| !i.events.is_empty()) {
                self.last_input = env.t;
            }
            self.last_cursor = env.cursor;
        }
        self.handle_escape(&ctx);
        if self.notifications_open {
            let scroll = raw_scroll_y(&ctx);
            // 用户预期：向下滚看到后面的通知，向上滚回到前面的通知。
            if scroll > 0.0 { self.notifications_scroll = self.notifications_scroll.saturating_sub(1); }
            else if scroll < 0.0 { self.notifications_scroll = self.notifications_scroll.saturating_add(1); }
            if scroll != 0.0 { crate::core::frame::clear_wheel_events(&ctx); }
            self.wheel.reset();
        } else if self.approval_open {
            self.wheel.reset();
            crate::core::frame::clear_wheel_events(&ctx);
        } else if !plugin_notice_detail && {
            // 待办页原地编辑时，光标在清单卡片内仍允许滚轮浏览其它行（对齐上游）。
            let scrolling_todo_editor = self.page == 4 && self.editing.is_some()
                && env.cursor.is_some_and(|pointer| {
                    let cursor = pointer - self.content_origin(win).to_vec2();
                    Rect::from_min_max(Pos2::new(122.0,31.0),Pos2::new(377.0,124.0)).contains(cursor)
                });
            (!self.is_editing() || self.todo_choosing || scrolling_todo_editor) && page_hover && self.open && self.reveal > 0.95
        } {
            let (left, right, esc) = ctx.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight), i.key_pressed(egui::Key::Escape)));
            let scroll = raw_scroll_y(&ctx);
            if esc { self.hover_lock = true; }
            if (left || right) && !self.todo_choosing {
                self.wheel.reset();
                self.navigate_page(right);
            } else if scroll!=0.0 {
                self.handle_wheel_navigation(&ctx,env,win,scroll,inside);
            }
        } else {self.wheel.reset();}
        let volume_dragging=self.music_volume_open && ctx.is_being_dragged(egui::Id::unique(("card-drag",true,"m-volume-track")));
        if opening_area_hovered && !page_hover && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.hover_lock = true;
        }
        let notices_ok = self.compact_notices() || self.notice.is_none() || self.open;
        let hover_wants_open = crate::core::frame::hover_wants_open(
            page_hover,self.open,opening_area_hovered,self.hover_lock,notices_ok,
        );
        let want = crate::core::frame::expand_wants(
            plugin_notice_detail,self.hold_open,hover_wants_open,self.open,on_notice,
            self.t<self.forced_open_until,self.drag_hot,plugin_drop_hovered,volume_dragging,
            self.is_editing(),
        );
        #[cfg(feature="sdk-js")]
        let want = {
            // 插件交互提示：屏幕锁定/录制/全屏/截图排除时清掉，正常时按 30s 过期。
            // 这段清理不能省——否则浏览器授权请求会永久悬挂，后续交互被卡住。
            if crate::plugin_status_ui::plugin_actions_blocked(env) || plugin_notice_detail {
                self.plugins.clear_island_prompts();
            } else {
                self.plugins.expire_island_prompts();
            }
            want || self.open && (self.plugin_keyboard.is_some() || self.plugins.island_prompt_pending())
        };
        if !can_keep_hover {
            self.hotkey_waiting_for_mouse = false;
        } else if self.hotkey_waiting_for_mouse && inside {
            self.hotkey_waiting_for_mouse = false;
            self.hover_lock = false;
        }
        let was_open = self.open;
        let mut hotkey_closed = false;
        if env.island_hotkey_pressed && can_keep_hover && !self.is_editing() {
            self.forced_open_until = 0.0;
            if self.open {
                self.hold_open = false;
                self.hover_lock = true;
                #[cfg(windows)]
                if plugin_notice_detail { self.close_plugin_notice_detail(); }
                #[cfg(feature="sdk-js")]
                { self.plugin_keyboard = None; }
                self.hotkey_waiting_for_mouse = false;
                hotkey_closed = true;
            } else {
                self.leave_since = None;
                self.hover_lock = false;
                self.hotkey_waiting_for_mouse = !inside;
                self.expand_page();
            }
        }
        let want = want || self.hotkey_waiting_for_mouse;
        let want = want && !hotkey_closed;
        self.morph(want, hotkey_closed, env.t, dt);
        // 长条收窄后仍认原来的悬停位置，实际点击和滚轮继续按展开面板命中。
        if can_keep_hover && !was_open && self.open && hover_wants_open && !self.drag_hot {
            self.hover_open_area = Some(hit.translate(-win.center().to_vec2()));
        }
        let staying_open = self.open && want;
        if !self.drag_departing || staying_open {
            self.drag_a = crate::core::frame::approach_flag(self.drag_a, self.drag_hot, dt);
        }
        if self.drag_departing && (staying_open && self.drag_a <= 0.004
            || !self.open && self.w.settled(PW) && self.h.settled(self.expanded_height())) {
            // 先收完外形再静默恢复页面；保持展开时则等放置框淡出。
            self.drag_departing = false;
            self.drag_a = 0.0;
            if let Some(page) = self.drag_saved.take() {
                self.go(page, if page < SHELF_PAGE { -1.0 } else { 1.0 });
                self.page_from = self.page;
                self.page_t0 = self.t - 1.0;
            }
        }
        self.hold_slot=ctx.animate_bool_with_time(egui::Id::unique("hold-open-slot"),self.shows_hold_open(),0.18);
        // 收起判定靠「离开延迟到了」/「强制停留到点了」，两者都发生在未来某一帧；
        // 而窗口没有输入事件时会睡死，鼠标移开后再没有事件，岛仔就一直停在展开态。
        // 这里替它把下一帧约到状态真会改变的时刻（没人悬停时不白转）。
        if self.open {
            let wake = if !want {
                self.t + LEAVE_DELAY + 0.02
            } else if self.t < self.forced_open_until {
                self.forced_open_until + 0.02
            } else {
                0.0
            };
            if wake > 0.0 {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((wake - self.t).max(0.01)));
            }
        }
        self.update_pet(env, cx);

        // ---------- 绘制 ----------
        let p = self.progress();
        let (sx, sy) = self.drag_scale();
        // 拿起放大不能超出透明画布，否则两端会被切掉。
        let (max_w, max_h) = if side {(crate::side_dock::SIDE_W, crate::side_dock::SIDE_H)} else {(WIN_W, WIN_H)};
        let (w, h) = ((self.w.pos * sx).min((max_w - 24.0).max(self.w.pos)), (self.h.pos * sy).min((max_h - 24.0).max(self.h.pos)));
        let panel = self.island_rect(win, w, h);
        let (offset,messenger_rect,notice_rect)=self.bar_parts(win,panel);
        let panel=panel.translate(offset);
        let cx=panel.center().x;
        let appear=self.messenger_appear();
        let outside_badge=messenger_rect.filter(|_|appear>0.02);
        let pc = anim::clamp01(p);
        let painter = ui.painter_at(ui.max_rect().expand(40.0));
        let feather = 1.0 / ctx.pixels_per_point();
        let notice_shape=notice_rect.map(|r|Rect::from_min_max(Pos2::new(r.left()-36.0,r.top()),r.max));
        let body=messenger_rect.filter(|_|outside_badge.is_none()).map_or(panel,|badge|panel.union(badge));
        let body=notice_shape.map_or(body,|notice|body.union(notice));
        // 细条点穿：去掉动画门槛 pc，收起过程早期就进入「点击穿透」；
        // minimal_pill 仍保留 pc 门槛，视觉表现完全不变。
        let minimal_strip = self.effective_minimal() && !self.island_lyrics_active() && self.notice.is_none() && self.notification_bell().is_none();
        let minimal_pill = minimal_strip && pc < 0.02;
        // 玻璃透镜：展开时把刘海肩部收成圆角矩形（上游 glass_lens 行为）。
        let flare = if minimal_pill || pill { 0.0 } else if self.settings.skin.spec().shader == crate::skin_spec::ShaderKind::Lens { lerp(5.0, 0.0, smoothstep(0.0, 1.0, pc)) } else { lerp(5.0, FLARE, pc) };
        let k = (w / PW).clamp(0.3, 1.1);
        let thickness = if side { crate::side_dock::SIDE_BAR_W } else { BAR_H };
        let radius = if minimal_pill { BAR_H_MIN / 2.0 } else if pill { (w.min(h) * 0.5).min(lerp(thickness * 0.5, 26.0, pc)) } else { lerp(12.5, RAD * k.min(1.0), pc) };
        let flare_h = lerp(8.0, FLARE_H, pc);
        let thick = glass::thickness(PH);
        let render_skin = self.effective_skin();
        let glass_skin = render_skin.is_glass();
        let layer = painter.layer_id();
        let palette = self.skin_palette();
        // 时光岛风景需要在岛体几何上绘制：page_time_island 会 take() 这个 backdrop，
        // 上游由材质管线在画 panel 时注入；定制版没有那条管线，在这里按当前
        // 岛体几何直接构造。缺了它 page_time_island 会提前 return，展开页空白。
        let pe = self.page_e();
        if pc > 0.45
            && (self.page == crate::app::TIME_ISLAND_PAGE
                || (self.page_from == crate::app::TIME_ISLAND_PAGE && pe < crate::app::PAGE_TURN_DURATION))
        {
            self.time_island.backdrop = Some(crate::time_island::Backdrop {
                slot: painter.add(egui::Shape::Noop),
                rect: panel,
                radius,
                dock,
                shoulder: (!pill).then_some((flare, flare_h)),
                palette: palette.clone(),
                translucent: glass_skin
                    || render_skin.is_gpu_glass()
                    || render_skin.animates()
                    || matches!(render_skin, model::Skin::Fluid),
            });
        }
        // 换色时跳过的图形范围（岛体底色、阴影、吉祥物）。
        let mut keep_colors:Vec<(usize,usize)>=Vec::new();
        // 毛玻璃：真实模糊下保留柔和投影增加层次；无模糊时阴影再减淡一些，保持轻盈。
        let skin_shadow = if !glass_skin {1.0} else if env.glass_blur {0.75} else {0.7};
        // 阴影强度：非液态皮肤走 egui 的 pill_shadow / shadow_docked（strength<=0.01 早退）；
        // 液态皮肤的投影已移到 HLSL 玻璃 pass，开关通过 set_shadow → lightcfg.z 传递，
        // 这里的 shadow_k 对液态皮肤不再使用（island_shadow 闭包里直接跳过）。
        // 「岛体投影」开关（外观页，所有皮肤共用）：非液态皮肤在下面传 0 强度即可关掉；
        // shadow_k 本身不归零，保持预告详情卡片（0.5*shadow_k）的投影不受影响。
        let shadow_k = glass::shadow_alpha(0.0, thick) / 0.12 * skin_shadow
            * self.material_shadow().map(|v| v.clamp(0.0, 1.5)).unwrap_or(1.0);
        // 液态玻璃的投影由 HLSL 在玻璃 pass 里画（见 glass.hlsl 的 outside 分支）：
        // D3D11 栈是「先画玻璃、后画 egui」，egui 侧任何阴影都会盖在折射玻璃上——
        // 迁移前 wgpu 是反过来（阴影先画、paint callback 的玻璃后画），所以那套
        // pill_shadow/shadow_docked 在迁移后全部失效。液态皮肤这里直接不画，
        // 交给 shader 按岛体 SDF 画外阴影，形状/位置/方向天然与玻璃一致。
        // 其他皮肤维持原有 egui 实心阴影观感。
        let liquid_skin = render_skin.is_gpu_glass();
        let island_shadow=|r:Rect,flare:f32,flare_h:f32,radius:f32,strength:f32| {
            if liquid_skin {
                // 投影已移到 shader，egui 不画（liquid_shadow 开关在 shader 侧生效）。
            } else if pill {
                pill_shadow(&painter,r,radius,strength);
            } else if side {
                shape::shadow_docked(&painter,r,dock,flare,flare_h,radius,strength);
            } else {
                shape::shadow(&painter,r,flare,flare_h,radius,strength);
            }
        };
        // 拿起时投影加深，像被从屏幕边缘提起来。岛体投影开关关闭时非玻璃皮肤不画影子。
        let lifted = self.drag_lift.pos.clamp(0.0, 1.2);
        let shadow_strength = if self.settings.liquid_shadow {
            (smoothstep(0.1, 0.9, pc) + lifted * 0.9) * shadow_k
        } else {
            0.0
        };
        island_shadow(body, flare, flare_h, radius, shadow_strength);
        // 跨屏拖动：靠近屏幕接缝 / 刚落到新屏时，在停靠边画一条短暂提示线。
        let arrival=1.0-smoothstep(0.0,0.12,(self.t-self.crossed_at) as f32);
        if self.seam_guide>0.01 || arrival>0.0 {
            let (center,along)=match dock {
                model::Dock::Left=>(body.left_center()+Vec2::X*2.0,Vec2::Y),
                model::Dock::Right=>(body.right_center()-Vec2::X*2.0,Vec2::Y),
                model::Dock::Bottom=>(body.center_bottom()-Vec2::Y*2.0,Vec2::X),
                model::Dock::Top=>(body.center_top()+Vec2::Y*2.0,Vec2::X),
            };
            let strength=self.seam_guide.max(arrival);
            let length=lerp(6.0,20.0,strength)*(1.0-0.45*arrival);
            painter.line_segment([center-along*length,center+along*length],egui::Stroke::new(2.5,Color32::from_white_alpha((210.0*strength) as u8)));
        }
        if let Some(r)=outside_badge{
            let appear=self.messenger_appear();
            painter.rect_filled(r,r.width()/2.0,paint::alpha(self.glass_fill(),appear));
            if glass_skin {painter.rect_stroke(r,r.width()/2.0,egui::Stroke::new(1.0_f32,paint::alpha(self.glass_rim(),appear)),egui::StrokeKind::Inside);}
        }
        if render_skin==model::Skin::Fluid {
            self.fluid_origin=body.min;
            let art=self.music_artwork.as_ref().map(|(texture,_,_)|texture.id());
            if art!=self.fluid_art || self.player.now.title!=self.fluid_title {
                let tint=if self.player.now.title.is_empty(){crate::fluid::Fluid::neutral()}
                    else if let Some((_,tint,_))=&self.music_artwork{*tint}
                    else{crate::fluid::Fluid::tint_from_title(&self.player.now.title)};
                self.fluid.set_tint(tint);
                self.fluid_art=art;
                self.fluid_title.clone_from(&self.player.now.title);
            }
            self.fluid.set_cursor(env.cursor.filter(|p|body.contains(*p)).map(|p|(p.x-body.left(),p.y-body.top())));
            if !self.open || self.page!=0 || self.player.now.title.is_empty(){self.fluid.set_seek(None,0.0);}
            self.fluid.advance(env.t,dt);
        }
        // 内容坐标系的原点（页内局部点 → 屏幕）要在画岛体之前算出来：
        // 液态玻璃的「控件玻璃」是跟岛体同一个 GPU pass 画的，需要屏幕坐标。
        let origin = self.content_origin(win);
        // 内容只随形体「揭开」：不缩放，按面板裁剪，到 55% 才开始淡入。
        // 提到 paint_body 之前算：控件玻璃的入场弹簧要拿本帧的 reveal 当目标，
        // 晚一帧会让第一下弹跳「迟半拍」。
        let center_guide=self.paint_center_rim(&painter, body, panel, flare, flare_h, radius, env.screen);
        let reveal = if self.open { smoothstep(0.50, 0.97, p) } else { smoothstep(0.55, 0.92, p) };
        self.reveal = reveal;
        self.update_ctl_springs(origin, env);
        self.update_liquid_search();
        self.paint_body(&painter, body, flare, flare_h, radius, feather, origin);
        if lifted > 0.01 {self.paint_lift_halo(&painter, body, flare, flare_h, radius, lifted.min(1.0));}
        // P0 原型：叠加型材质（多彩描边/透明标等）画在「岛体底色之后、内容之前」。
        // 运行时会在 egui 形状流的这个标记处切两段：先画底色，再执行材质 pass，
        // 最后画内容——不再需要「egui 后补画」或按插件曲线猜淡出。
        if self.material_overlay() && !self.effective_skin().is_gpu_glass() {
            painter.add(crate::render::material_pass::callback(win));
        }
        let content_from=crate::skin_paint::shape_count(&ctx,layer);
        let clip = panel.intersect(win);
        let base = Card::new(ui, origin, clip);
        #[cfg(feature="sdk-js")]
        { self.plugin_form_focused=false; self.plugin_canvas_frame=None; }
        self.cursor_local = env.cursor.map(|p| base.to_local(p));

        // 侧边常驻日期：与顶栏共用同一份按宿主日期算出的内容。
        let resident_day=if self.settings.resident_date==model::ResidentDate::Off {None}else{
            chrono::NaiveDate::parse_from_str(&env.today,"%Y-%m-%d").ok()
                .and_then(|today|ResidentDay::new(self.settings.resident_date,today))
        };
        let mut top_bar_notice=None;
        let banner=!self.compact_notices()&&self.notice.is_some()&&!self.open;
        let restoring_lyrics=!self.open&&self.notice.is_none()&&self.island_lyrics_active()&&self.hud_notice.as_ref().is_some_and(|a|a.meeting.is_some()||a.source!=crate::extras::AlertSource::Internal);
        let fading_hud=!self.compact_notices()&&!self.open&&self.hud_notice.as_ref().is_some_and(|a|a.is_hud())&&(banner||self.hud_alpha>0.003);
        if fading_hud {
            let from=self.resident.target.width;let to=HUD_W+self.pet_space();
            let width_progress=if (to-from).abs()<1.0 {if banner{1.0}else{0.0}}else{((self.w.pos-from)/(to-from)).clamp(0.0,1.0)};
            let (opacity,header_opacity)=if banner {(self.hud_alpha*smoothstep(0.45,0.85,width_progress),1.0-smoothstep(0.05,0.40,width_progress))}
                else {(self.hud_alpha*smoothstep(0.20,0.60,width_progress),1.0-smoothstep(0.05,0.25,width_progress))};
            if !minimal_pill||pc>0.0 {self.resident_header(&base.faded(header_opacity),panel,cx,pc,reveal,env,resident_day.as_ref());}
            if let Some(a)=self.hud_notice.clone(){
                let clip=panel.intersect(ui.max_rect());
                let interactive=opacity>=0.85 && banner;
                let overlay=Card::new(ui,panel.min+Vec2::new(self.pet_space(),0.0),clip).faded(opacity);
                let overlay=if interactive {overlay}else{overlay.ghost()};
                if interactive && a.title=="系统音量" {top_bar_notice=Some(clip);}
                self.draw_notice(&overlay,panel,&a,&mut cmds);
            }
        }else if banner {
            if let Some(a)=self.notice.clone(){
                let clip=panel.intersect(ui.max_rect());
                top_bar_notice=Some(clip);
                self.draw_notice(&Card::new(ui,panel.min+Vec2::new(self.pet_space(),0.0),clip),panel,&a,&mut cmds);
            }
        }else if !plugin_notice_detail && (!minimal_pill || pc > 0.0) {
            self.resident_header(&base, panel, cx, if restoring_lyrics{0.0}else{pc}, reveal, env, resident_day.as_ref());
        }
        if let Some(rect)=notice_rect {
            let c=Card::new(ui,rect.min,rect.intersect(ui.max_rect()));
            if let Some(a)=self.hud_notice.clone() {
                let opacity=self.hud_alpha*smoothstep(0.45,0.95,self.notice_width.pos/44.0);
                let interactive=self.notice.is_some()&&opacity>=0.85;
                let c=c.faded(opacity);let c=if interactive {c}else{c.ghost()};
                if a.source!=crate::extras::AlertSource::Internal {
                    paint::bell(&c.scaled_static(18.0,15.0,0.85),18.0,15.0,theme::WHITE,paint::bell_swing(self.t-a.at));
                    c.circle(22.0,10.5,2.0,Color32::from_rgb(255,72,72));
                }else{crate::extras::notice_badge(&c,18.0,15.0,&a);}
                let button=crate::quota_ui::bar_tooltip(c.hit(0.0,0.0,36.0,BAR_H,"notice-badge"),format!("{}\n{}",a.display_title(),a.display_body()));
                if interactive {top_bar_notice=Some(button.interact_rect);}
                if button.clicked(){if let Some(kind)=a.health(){self.confirm_health_reminder(kind);}else{self.notice_details=!self.notice_details;}}
            }else if let Some(at)=self.notification_bell() {
                paint::bell(&c.scaled_static(20.0,14.0,1.2),20.0,14.0,theme::WHITE,paint::bell_swing(self.t-at));
                c.circle(24.0,9.5,2.0,Color32::from_rgb(255,72,72));
                if self.module_on(MAIL_PAGE) {
                    let button=c.hit(6.0,0.0,28.0,30.0,"bell-mail");
                    top_bar_notice=Some(button.interact_rect);
                    if button.clicked(){self.show_page(MAIL_PAGE);}
                }
            }
        }
        if let Some(rect)=messenger_rect {
            let from=crate::skin_paint::shape_count(&ctx,layer);
            let c=Card::new(ui,rect.min,rect.intersect(ui.max_rect()));
            if outside_badge.is_some() {
                let c=c.scaled(0.0,0.0,appear);
                self.draw_unread_capsule(&ctx,&c,rect,env.cursor,&mut cmds);
            }else{
                let horizontal=!(self.side() && self.notice.is_none());
                let scale=self.messenger_stack_appear();
                self.draw_unread_stack(&c.scaled(0.0,0.0,scale).faded(scale),horizontal,&mut cmds);
            }
            keep_colors.push((from,crate::skin_paint::shape_count(&ctx,layer)));
        }
        let notice_details=self.notice_details_rect(notice_rect);
        if let Some(rect)=notice_details {
            let radius=if self.hud_notice.as_ref().is_some_and(|a|a.meeting.is_some()){14.0}else{10.0};
            let from=crate::skin_paint::shape_count(&ctx,layer);
            shape::shadow(&painter,rect,0.0,0.0,radius,0.5*shadow_k);
            painter.rect_filled(rect,radius,self.glass_fill());
            if glass_skin {
                painter.rect_stroke(rect,radius,egui::Stroke::new(1.0_f32,self.glass_rim()),egui::StrokeKind::Inside);
            }
            keep_colors.push((from,crate::skin_paint::shape_count(&ctx,layer)));
            self.draw_notice(&Card::new(ui,rect.min,rect.intersect(ui.max_rect())),rect,&self.hud_notice.clone().unwrap(),&mut cmds);
            if ctx.input(|i|i.pointer.any_pressed()&&i.pointer.interact_pos().is_some_and(|p|!rect.contains(p)&&!notice_rect.is_some_and(|r|r.contains(p)))){self.notice_details=false;}
        }
        let pet_alpha=self.pet_a*(1.0-smoothstep(0.0,0.3,pc));
        if pet_alpha>0.004 && !minimal_pill {
            let y=(h.min(self.base_size().1)-BAR_H).max(0.0)/2.0;
            // 吉祥物跟随皮肤换色：浅色底上变成深色版本，保持清晰。
            let fit=if self.island_lyrics_active()||self.notice.is_some(){1.0}else{self.resident_fit()};
            self.pet.draw(&base.scaled(cx-origin.x,15.0,fit).shifted(0.0,y).faded(pet_alpha),cx-origin.x+self.resident.position(bar::PET),self.pet_anim_t,self.skin_palette());
        }
        // 上游 v0.6.70：插件通知详情展开时独占面板，不再绘制普通页面内容。
        #[cfg(windows)]
        if plugin_notice_detail && self.open && reveal > 0.6 {
            self.draw_plugin_notice_detail(&base, &mut cmds);
        }
        self.todo_input_rect = None;
        if !plugin_notice_detail && reveal > 0.004 && !banner && !restoring_lyrics {
            // 「内容上浮 5px」只属于从胶囊展开那一段（面板还没到基础高度）。
            // 以前直接挂在 reveal 上：切页会改 expanded_height，progress 一回落
            // reveal 就跟着掉，整页内容跟着下滑 5px 再弹回来——这就是切页「上下抖」。
            let bar_h = self.base_size().1;
            let unveil = if self.open && self.h.pos < PH {
                smoothstep(0.50, 0.97, ((self.h.pos - bar_h) / (PH - bar_h).max(1.0)).clamp(0.0, 1.0))
            } else { 1.0 };
            let c = base.shifted(0.0, (1.0 - unveil) * -5.0).faded(reveal);
            let c = if reveal < 0.6 { c.ghost() } else { c };
            if self.calendar.draft.is_some(){self.draw_calendar_editor(&c);}else if self.task_dialog.is_some(){self.draw_task_editor(&c);}else{self.panel_body(&c, env, &mut cmds);}
            if !self.notifications_open && !self.approval_open {
                self.draw_hold_open(&c);
                if !self.toast_below {self.toast_layer(&c,106.0);}
            }
        }
        // 岛下的确认提示使用独立裁剪区域，收起时跟随岛体下沿。
        let floating_toast=if self.toast_below && self.toast.is_some() {
            // 侧边停靠：提示出现在胶囊正下方，靠边时向内挪，保证完整显示。
            let toast_origin=if side {
                let center=if dock==model::Dock::Left {panel.center().x.max(win.left()+90.0)} else {panel.center().x.min(win.right()-90.0)};
                Pos2::new(center-PW/2.0,panel.top())
            } else {origin};
            self.toast_layer(&Card::new(ui,toast_origin,win),h+8.0)
        }else{None};
        if !plugin_notice_detail && reveal > 0.9 && self.page == 4 && self.page_e() > 0.25 {
            if let Some(rect) = self.todo_input_rect {
                self.input_field(ui, rect, &mut cmds);
            } else if self.editing.is_some() {
                self.todo_input_focused = false;
            }
        }

        if !plugin_notice_detail && self.task_dialog.is_some() && reveal>0.9 {self.task_editor_inputs(ui,origin,&mut cmds);}
        if !plugin_notice_detail && self.calendar.draft.is_some() && reveal>0.9 {self.calendar_editor_inputs(ui,origin,&mut cmds);}

        // ---------- 湖面水波：点击空白处落水 ----------
        // 点中任何可交互控件时 egui 的 interaction snapshot 会记下 clicked；
        // 只有没人认领、且落在岛体面板内的主键点击，才从点击处扩散一圈涟漪。
        let ripple_skin = render_skin.spec().shader == crate::skin_spec::ShaderKind::Ripple;
        if !ripple_skin || !self.open || reveal < 0.55 || !crate::bar_layout::animations_enabled() {
            // 切走皮肤 / 收起 / 动效关闭时清空落水，避免残留涟漪下次出现。
            crate::gpu_glass::clear_ripple_drops();
        } else {
            let clicked = ctx.input(|i| i.pointer.primary_clicked());
            let pos = ctx.input(|i| i.pointer.interact_pos());
            let consumed = ctx.interaction_snapshot(|i| i.clicked.is_some());
            if clicked && !consumed {
                if let Some(p) = pos.filter(|p| panel.contains(*p)) {
                    // 传给着色器的局部坐标：相对岛体中心、y 向上（与 shader 的 local 一致）。
                    crate::gpu_glass::push_ripple_drop(
                        p.x - panel.center().x,
                        panel.center().y - p.y,
                        self.t as f32,
                        1.0,
                    );
                    ctx.request_repaint();
                }
            }
        }

        // ---------- 输出 ----------
        let rel = |r: Rect| r.translate(-win.min.to_vec2());
        let mut region = if side {
            // 侧边：面板从边缘滑出，区域包含肩部（沿边缘上下）与外侧阴影，并一直延伸到屏幕边缘。
            let r=if p > 0.02 || self.open {
                let height=self.expanded_height().max(self.h.pos)*1.08+FLARE*2.0+24.0;
                self.island_rect(win,PW+20.0,height).union(panel.expand(20.0))
            } else {
                let (bw,bh)=self.base_size();
                // 同上：侧边停靠收缩时也要按动画中的尺寸取大，避免两端被裁。
                self.island_rect(win,bw.max(self.w.pos)*SWELL.1+14.0,bh.max(self.h.pos)*SWELL.0+FLARE+16.0).union(panel.expand(12.0))
            };
            if dock==model::Dock::Left {Rect::from_min_max(Pos2::new(win.left(),r.top()),r.max)} else {Rect::from_min_max(r.min,Pos2::new(win.right(),r.bottom()))}
        } else if p > 0.02 || self.open {
            let height=self.expanded_height().max(self.h.pos)*1.08+16.0;
            // 常驻条比展开面板宽时（超长常驻岛），展开开头/收起末尾岛仍比面板宽；
            // 窗口区域按当前岛宽取大，否则两侧会被系统按面板宽度直接切掉（上游 21fe022）。
            Rect::from_center_size(Pos2::new(cx, top + height/2.0), Vec2::new(PW.max(self.w.pos) + FLARE * 2.0 + 56.0, height))
        } else {
            let (bw, bh) = self.base_size();
            // 宽度/高度弹簧还在从旧形态收回时，body 仍按动画中的 w.pos/h.pos 画；
            // 窗口区域若只按新目标 base_size 算，超长常驻条变短的开头几帧
            // 岛体两端会被系统直接裁掉，等弹簧缩到位才恢复。
            // 取「目标与当前」的较大值，保证整个过渡期区域都包住玻璃。
            let width = bw.max(self.w.pos) * SWELL.0 + 24.0;
            let height = bh.max(self.h.pos) * SWELL.1 + 12.0;
            Rect::from_center_size(Pos2::new(cx, top + height / 2.0), Vec2::new(width, height))
        };
        region=orient(region);
        // 拿起放大、辅助线、通知与贴边留白都要并进窗口区域，否则阴影/内容会被裁。
        region=crate::core::frame::extend_window_region(
            region,self.drag_lift.pos,self.drag_stretch.pos,panel,center_guide,messenger_rect,
            notice_shape,notice_details,pill,side,dock,win,
        );
        // 浅色皮肤：把这一帧岛体内容统一换成皮肤配色。
        if let Some(palette)=palette {
            let end=crate::skin_paint::shape_count(&ctx,layer);
            let mut ranges=Vec::new();let mut at=content_from;
            keep_colors.sort();
            for (from,to) in keep_colors {if from>at {ranges.push((at,from));} at=at.max(to);}
            if end>at {ranges.push((at,end));}
            crate::skin_paint::recolor_layer(&ctx,layer,&ranges,&palette);
        }
        // 原生裁剪还需包含悬停提示；只扩大绘制区域，保持桌面点击穿透。
        let mut tooltips=Vec::new();
        ctx.memory(|memory|{
            for layer in memory.areas().visible_layer_ids() {
                if layer.order==egui::Order::Tooltip {
                    if let Some(rect)=memory.area_rect(layer.id){region=region.union(rect.expand(12.0));tooltips.push(rect);}
                }
            }
        });
        // 毛玻璃：窗口区域只取岛体与浮层的真实轮廓，系统模糊不会溢出到透明画布上。
        let glass_region=(glass_skin && self.settings.glass_blur || env.opaque_surface).then(||{
            let outline=|r:Rect,flare:f32,flare_h:f32,radius:f32| if pill {GlassShape::Round(rel(r),radius.min(r.height().min(r.width())*0.5))}
                else if side {GlassShape::Docked{rect:rel(r),dock,flare,flare_h,radius}} else {GlassShape::Notch{rect:rel(r),flare,flare_h,radius}};
            let mut shapes=vec![outline(body,flare,flare_h,radius)];
            if let Some(r)=outside_badge{shapes.push(GlassShape::Round(rel(r),r.width()/2.0));}
            if let Some(r)=notice_details {
                let radius=if self.hud_notice.as_ref().is_some_and(|a|a.meeting.is_some()){14.0}else{10.0};
                shapes.push(GlassShape::Round(rel(r),radius));
            }
            if let Some(r)=floating_toast {shapes.push(GlassShape::Round(rel(r),11.0));}
            shapes.extend(tooltips.iter().map(|r|GlassShape::Round(rel(*r),6.0)));
            shapes
        });
        self.update_position_drag(&ctx,env,dt);
        let transitioning = (self.hold_slot>0.0 && self.hold_slot<1.0) || !self.page_height.settled(self.expanded_height())
            || self.position_drag.is_some() || self.drag_glide.is_some() || !self.drag_lift.settled(1.0) || !self.drag_stretch.settled(1.0) || !self.w.settled(PW)
            || self.center_guide>0.002 || self.center_lock_a>0.002 || self.t-self.center_lock_at<CENTER_SWEEP
            || !self.h.settled(self.expanded_height())
            || self.page_e() < 0.7
            || self.dots.iter().any(|d| !d.settled(16.0))
            || self.hover_since.is_some() && !self.open
            || self.leave_since.is_some()
            || (self.drag_a > 0.001 && self.drag_a < 0.999)
            || self.drag_hot
            || (self.pet_a > 0.001 && self.pet_a < 0.999)
            || !self.resident.settled()
            || self.open && self.page==3 && self.shelf_x.values().any(|s| !s.settled(68.0))
            || self.open && self.page==2 && (!self.water_ring.settled(1.0)
                || self.water_view_t.target != self.water_view as f32 || !self.water_view_t.settled(1.0)
                || !self.sit_view_t.settled(1.0) || !self.sit_t.settled(1.0))
            || self.toast.is_some()
            || self.notification_bell().is_some_and(|at|self.t-at<0.95)
            || self.notice.as_ref().is_some_and(|a|a.source!=crate::extras::AlertSource::Internal&&self.t-a.at<0.95)
            || self.hud_alpha > 0.003 && self.hud_alpha < 0.997
            || !self.notice_width.settled(1.0);
        let pet_visible=self.pet_a>0.01 && !self.open && !minimal_pill;
        // 星雨/深海的粒子与波纹需要持续重绘；悬浮云沿用自带 animating 判断。
        let render_skin=self.effective_skin();
        let ambient=(render_skin==model::Skin::Fluid && self.fluid.animating() || render_skin.animates()) || self.pomo.running && (self.open && self.page==1 || !self.open && !minimal_pill && self.notice.is_none() && bar::animations_enabled())
            || self.player.now.playing && (self.open && self.page==0 || !self.open && !minimal_pill && self.notice.is_none() && self.player.now.is_island_media())
            || self.notice.as_ref().is_some_and(|notice|notice.meeting.is_some())
            || self.wireless_animating();
        // 长歌词滚动时必须持续重绘；暂停时也要——人正是这时候才想读完一整句。
        let lyric_scrolling=self.island_lyric_scroll.is_some();
        #[cfg(feature="sdk-js")]
        let (canvas_animating, canvas_scroll, canvas_repaint) = self.plugin_canvas_frame.as_ref().map_or(
            (false,None,None),
            |(_, frame)| (frame.canvas_animating,frame.canvas_scroll,frame.canvas_repaint),
        );
        #[cfg(not(feature="sdk-js"))]
        let (canvas_animating, canvas_scroll, canvas_repaint) = (false,None,None);
        #[cfg(feature="sdk-js")]
        let (pinned_repaint, pinned_animating, _pinned_animation_ended) = {
            let active = self.pinned_frame.animating;
            let ended = std::mem::replace(&mut self.pinned_was_animating, active) && !active;
            (self.pinned_frame.repaint_after, active, ended)
        };
        #[cfg(not(feature="sdk-js"))]
        let (pinned_repaint, pinned_animating, pinned_animation_ended) = (None,false,false);
        let animating=transitioning || ambient || canvas_animating || pinned_animating || lyric_scrolling || pet_visible && self.pet.state!=PetState::Sleeping;
        // 交互形变保持 60 帧，媒体/歌词滚动 30 帧；小表情 20 帧，睡眠 10 帧，静态界面每秒核对提醒。
        // 液态玻璃有自己的档位：1=60fps（动画/悬停/拖动，玻璃要跟手）、2=30fps（静止）。
        // 它必须有别于其它皮肤的「静止 1 秒」——玻璃背景靠持续抓屏刷新，停 1 秒会冻住。
        // 静止档（3=静止刷新率）：无任何动画/环境动效/歌词滚动时降到设置项
        // liquid_idle_fps（默认 15fps），有动静回升 30fps。
        if self.glass_tick==3 && (animating||ambient||lyric_scrolling) {self.glass_tick=2;}
        let cursor_far=!env.cursor.is_some_and(|p|win.expand(24.0).contains(p));
        // 收起深度休眠（设置项可关）：收起 + 无动画 + 鼠标不在岛上（留 24px 余量）
        // + 无通知/吐司 + 无媒体播放，持续 2 分钟 → 整条管线降到 1Hz
        // （抓屏/玻璃/时钟文字都够用）。实测它只省电不省内存——内存大头在
        // 抓屏管线本身，所以留了开关。任何输入事件都会让 egui 立即重绘，
        // 悬停/点击的唤醒是即时的；媒体/通知状态变化最多 1 秒内被发现并回升到 30/60fps。
        let pill_still=pill_still(PillStillInput{
            liquid:self.needs_glass_pass(),
            open:self.open, cursor_far, transitioning, ambient, lyric_scrolling,
            toast:self.toast.is_some(), media:self.player.now.playing,
            notice:self.notice.is_some(), hud:self.hud_notice.is_none(),
        });
        self.pill_still_since=crate::core::frame::advance_since(pill_still,self.pill_still_since,self.t);
        let deep_sleep=pill_still && self.settings.liquid_deep_sleep && self.pill_still_since.is_some_and(|s|self.t-s>=120.0);
        self.deep_sleep=deep_sleep;
        if !deep_sleep {self.pet_anim_t=self.t;}
        // 收起后的工作集回收：**不**等那 2 分钟的深休眠，也不因为「正在放歌」而永远不回收。
        // 只挡真正会让页面立刻被碰回来的情况：展开中、形变过渡、歌词滚动、吐司/通知。
        // 播放音乐/番茄钟算常驻状态，挡掉它就等于这台机器永远不回收——实测收起 90 秒
        // 内存还挂在 230MB（基线 198MB），用户感知就是「一直不落」。
        let workset_quiet=!self.open && cursor_far && !transitioning && !lyric_scrolling
            && self.toast.is_none() && self.notice.is_none();
        self.workset_quiet_since=crate::core::frame::advance_since(workset_quiet,self.workset_quiet_since,self.t);
        if workset_quiet && self.workset_quiet_since.is_some_and(|s|self.t-s>=WORKSET_IDLE) {
            if self.t>=self.workset_trim_at {
                self.workset_trim_at=self.t+300.0;
                crate::resources::trim_working_set();
            }
        }else{
            self.workset_trim_at=self.t;
        }
        let repaint_after=crate::core::frame::repaint_interval(
            self.glass_tick,deep_sleep,transitioning,ambient,lyric_scrolling,pet_visible,
            self.pet.state==PetState::Sleeping,self.settings.liquid_idle_fps,
            env.interaction_interval,canvas_repaint,pinned_repaint,
        );
        // 注意：上游 v0.6.72 的通用档位曾被合并到此处，和上面的 glass_tick 档位
        // 同名遮蔽——液态玻璃展开动画一结束就掉到 1fps。只保留上面那次计算。
        #[cfg(feature="sdk-js")]
        let repaint_after=if pet_visible {
            repaint_after.min(self.pet.body_frame_delay().unwrap_or(std::time::Duration::MAX))
        } else { repaint_after };
        #[cfg(feature="sdk-js")]
        if page_before!=self.page || !self.open || self.page<PAGE_NAMES.len()
            || self.status_values_blocked(env) {
            crate::plugin_status_ui::clear_sensitive_reveal(&ctx);
        }
        cmds.append(&mut self.pending);
        // 上游 v0.6.72 的命中区需要按窗口偏移 translate(offset)；合并时本地旧版
        // 同名绑定落在后面把它遮蔽了，侧边停靠时 hit/page_scroll_area 会错位。
        let next_hit=if side {self.side_hit_rect(win,self.progress(),self.page_height.pos).translate(offset)} else {orient(self.hit_rect(cx,top,self.progress()))};
        // 翻到较矮页面时，把旧页命中区沿缩短一侧保留一条续滚带（与新页重叠 8px 防抖），
        // 这样鼠标停在旧页区域仍能继续滚轮翻页，也不会因命中区缩小而误收起。
        // 续滚带按最终页高算（上游 v0.6.72），点击区仍跟随当前动画帧。
        if page_before!=self.page && self.open {
            let previous=self.page_scroll_area.map_or(hit,|area|hit.union(area));
            let band_hit=if side {self.side_hit_rect(win,self.progress(),self.expanded_height()).translate(offset)}else{next_hit};
            self.page_scroll_area=env.cursor.filter(|&c|previous.contains(c)).and_then(|c|{
                let mut band=previous;
                if previous.bottom()>band_hit.bottom() && c.y>=band_hit.bottom()-PAGE_EDGE_OVERLAP {
                    band.min.y=band_hit.bottom()-PAGE_EDGE_OVERLAP;
                } else if previous.top()<band_hit.top() && c.y<=band_hit.top()+PAGE_EDGE_OVERLAP {
                    band.max.y=band_hit.top()+PAGE_EDGE_OVERLAP;
                } else { return None; }
                Some(band)
            });
        }
        // 上游 v0.6.72 的 geometry_transitioning/page_transition 只服务于它没有合并进来的
        // FrameOut 字段；本地合并后这里是死代码，删掉避免误以为仍在参与动画判定。
        let editing = self.is_editing();
        #[cfg(feature="sdk-js")]
        let editing = editing || self.plugin_keyboard.is_some() && self.open;
        let shelf_drop_zone = || self.settings.visible_pages[3].then(||rel(if side {self.island_rect(win,PW,self.expanded_height()).translate(offset)} else {orient(Rect::from_min_size(Pos2::new(cx-PW/2.0,top),Vec2::new(PW,96.0)))}));
        #[cfg(all(windows, feature="sdk-js"))]
        let file_drop_zone = self.active_file_drop(env).map(|_| rel(panel.intersect(win))).or_else(shelf_drop_zone);
        #[cfg(not(all(windows, feature="sdk-js")))]
        let file_drop_zone = shelf_drop_zone();
        FrameOut {
            region: rel(floating_toast.into_iter().chain(self.shelf_menu_rect.map(|r|r.union(r + ctx.style_of(egui::Theme::Dark).visuals.popup_shadow.margin()).expand(1.0 / ctx.pixels_per_point()))).fold(region,Rect::union).intersect(ui.max_rect())),
            glass: glass_region,
            hit: rel(next_hit),
            // 极简收起且无通知时点击穿透；strip_rect 就是细条本身的精确矩形。
            watch_outside_hover:opening_area_hovered && !inside,
            click_through: minimal_strip && !self.open && self.position_drag.is_none(),
            strip_rect: (minimal_strip && !self.open && self.position_drag.is_none()).then(|| rel(next_hit)),
            page_scroll_area:self.page_scroll_area.or(canvas_scroll).map(rel),
            notice_hit:notice_shape.into_iter().chain(notice_details).chain(messenger_rect).chain(self.shelf_menu_rect).reduce(|a,b|a.union(b)).map(rel),
            top_bar_notice:top_bar_notice.into_iter().chain(notice_details.map(|r|r.intersect(ui.max_rect()))).filter(|r|r.is_positive()).reduce(|a,b|a.union(b)).map(rel),
            // 合并时上方新增的 file_drop_zone 变量被内联旧表达式遮蔽，插件拖入区被丢弃。
            file_drop_zone,
            expanded: self.open,
            editing,
            animating,
            repaint_after,
            cmds,
        }
    }
    pub(super) fn hit_rect(&self, cx: f32, top: f32, p: f32) -> Rect {
        let r=self.hit_rect_base(cx,top,p);
        // 胶囊离屏幕顶边有一段空隙：把光标推到屏幕最顶端也要能唤出岛。
        if self.settings.island_shape==model::IslandShape::Pill {Rect::from_min_max(Pos2::new(r.left(),r.top()-PILL_GAP),r.max)} else {r}
    }
    pub(super) fn hit_rect_base(&self, cx: f32, top: f32, p: f32) -> Rect {
        if self.effective_minimal() && !self.open {
            let (width,height)=self.base_size();
            let width=self.w.pos.min(width);
            let height=self.h.pos.min(height);
            Rect::from_min_size(Pos2::new(cx-width/2.0,top),Vec2::new(width,height))
        } else if self.notice.is_some()&&!self.compact_notices()&&!self.open {
            let (w,h)=self.base_size();Rect::from_min_size(Pos2::new(cx-(w+8.0)/2.0,top),Vec2::new(w+8.0,h+6.0))
        } else if p > 0.04 || self.open {
            Rect::from_min_size(Pos2::new(cx - PW / 2.0 - 4.0, top), Vec2::new(PW + 8.0, self.expanded_height() + 2.0))
        } else {
            let (bw,bh)=self.base_size();
            let (hit_w,hit_h)=(bw+12.0,bh+4.0);
            Rect::from_min_size(Pos2::new(cx-hit_w/2.0,top),Vec2::new(hit_w,hit_h))
        }
    }
    /// 展开后未读胶囊的出现程度：面板基本展开后从面板旁淡入。
    pub(crate) fn messenger_appear(&self)->f32 {
        if self.calendar.draft.is_some() || self.task_dialog.is_some(){return 0.0;}
        smoothstep(0.0,1.0,anim::clamp01((self.progress()-0.7)/0.3))
    }
    pub(super) fn messenger_stack_appear(&self)->f32 {1.0-smoothstep(0.04,0.30,self.progress())}
    /// 同一来源有多个账号时给图标编号（1、2…）；只有一个账号不编号。
    pub(crate) fn unread_tag(&self,i:usize)->Option<usize>{
        let unread=self.pending_messengers.get(i)?;let source=unread.source;
        if unread.unidentified(){return None;}
        let known=|u:&&Unread|u.source==source && (!source.adapter().keep_unidentified || u.pid!=0);
        let same=self.pending_messengers.iter().filter(known).count();
        (same>1).then(||self.pending_messengers[..=i].iter().filter(known).count())
    }
    pub(super) fn unread_id(&self,i:usize)->String{
        let name=self.pending_messengers[i].source.name();
        let n=self.pending_messengers[..=i].iter().filter(|u|u.source==self.pending_messengers[i].source).count();
        if n>1{format!("{name}{n}")}else{name.to_string()}
    }
    /// 展开胶囊高度：一个是圆，两个是短胶囊，三个及以上与面板等高（多出的滚动）。
    pub(super) fn unread_capsule_height(&self,panel_h:f32)->f32 {
        let n=self.unread_count();
        if n>=3 {panel_h} else {4.0+UNREAD_SLOT*n as f32}
    }
    pub(crate) fn unread_top_inset(&self)->f32 {if self.dock()==model::Dock::Top {UNREAD_GAP}else{0.0}}
    pub(super) fn unread_slot(&self,height:f32)->f32 {
        if self.unread_count()>=3 {(height-4.0)/3.0} else {UNREAD_SLOT}
    }
    pub(super) fn unread_count(&self)->usize {
        let count=self.pending_messengers.len()+self.health_badges().len();
        #[cfg(windows)]
        let count=count+self.plugin_notice_ui.item_count();
        count + usize::from(self.focus_completion_visible())
    }
    /// 收起时叠放的来源图标，每个客户端各占一个。
    pub(super) fn unread_sources(&self)->Vec<Messenger>{
        let mut sources=Vec::new();
        for u in &self.pending_messengers {if !sources.contains(&u.source){sources.push(u.source);}}
        sources
    }
    /// 收起时叠放区沿胶囊方向的长度。
    pub(super) fn unread_stack_len(&self,horizontal:bool)->f32 {
        let icons=self.unread_sources().len()+self.health_badges().len();
        #[cfg(windows)]
        let icons=icons+self.plugin_notice_ui.collapsed_count();
        let icons=icons+usize::from(self.focus_completion_visible());
        let icons=icons as f32;
        if icons==0.0 {0.0}else{32.0+unread_step(horizontal)*(icons-1.0)}
    }
    /// 常驻区沿停靠方向能占的最大长度（扣掉未读叠放区）。
    pub(crate) fn resident_limit(&self)->f32 {
        let limit=if self.side() {
            crate::side_dock::SIDE_H-24.0
        }else{
            self.screen.map_or(WIN_W,|screen|screen.width().min(WIN_W))-32.0
        };
        (limit-self.unread_stack_len(!self.side())).max(1.0)
    }
    /// 上游 v0.6.70：并入岛体的图标与主内容共用停靠中线；展开后独立显示的胶囊自行定位。
    pub(super) fn bar_parts(&self,win:Rect,panel:Rect)->(Vec2,Option<Rect>,Option<Rect>) {
        let badge=self.messenger_badge_rect(win,panel);
        let notice=self.notice_rect(panel);
        let merged=badge.filter(|_|self.messenger_appear()<=0.02).into_iter().chain(notice);
        let body=merged.fold(panel,Rect::union);
        let bounds=self.screen.map_or(win,|screen|screen.intersect(win));
        let along=|center:f32,mid:f32,low:f32,high:f32|{
            let shift=center-mid;
            if low<=high {shift.clamp(low,high)}else{shift}
        };
        let offset=if self.side(){
            // 高面板展开时避开屏幕上下边缘，同时给肩部和阴影留空间。
            let margin=FLARE+4.0;
            let low=bounds.top()+margin-body.top();
            let high=bounds.bottom()-margin-body.bottom();
            let shift=if low<=high {along(win.center().y,body.center().y,low,high)}
                else {bounds.center().y-body.center().y};
            Vec2::new(0.0,shift)
        }else if body==panel{
            Vec2::ZERO
        }else{
            Vec2::new(along(win.center().x,body.center().x,bounds.left()-body.left(),bounds.right()-body.right()),0.0)
        };
        (offset,badge.map(|r|r.translate(offset)),notice.map(|r|r.translate(offset)))
    }
    /// 展开后的未读胶囊：每个账号一个图标，点击跳到对应窗口；超过三个时滚轮翻看。
    pub(super) fn draw_unread_capsule(&mut self,ctx:&egui::Context,c:&Card,rect:Rect,cursor:Option<Pos2>,cmds:&mut Vec<Cmd>){
        let n=self.unread_count();
        let height=rect.height()/c.s;
        let slot=self.unread_slot(height);
        let max_scroll=(n as f32-3.0).max(0.0)*slot;
        if max_scroll>0.0 && cursor.is_some_and(|p|rect.contains(p)) {
            let delta=raw_scroll_y(ctx);
            self.messenger_scroll-=delta*0.5;
        }
        self.messenger_scroll=self.messenger_scroll.clamp(0.0,max_scroll);
        let c=c.faded(self.messenger_appear());
        let inner=c.clipped(0.0,2.0,UNREAD_W,height-4.0);
        let x=UNREAD_W/2.0;
        for i in 0..self.pending_messengers.len() {
            let u=self.pending_messengers[i];
            let cy=2.0+slot*(i as f32+0.5)-self.messenger_scroll;
            if cy< -slot || cy>height+slot {continue;}
            let scale=u.source.adapter().icon_scale;
            crate::extras::messenger_icon(&inner.scaled(x,cy,scale),x,cy,u.source);
            inner.circle(x+10.0,cy-9.0,2.6,Color32::from_rgb(255,72,72));
            let tag=self.unread_tag(i).map(|tag|tag.to_string()).or_else(||(u.unidentified()).then(||"?".to_string()));
            if let Some(tag)=tag{
                inner.circle(x+10.0,cy+8.5,6.0,Color32::from_gray(238));
                inner.centered_text(x+10.0,cy+8.5,&tag,8.5,W::Bold,Color32::from_gray(28),H::Center);
            }
            let name=if u.unidentified(){crate::t!("app.account_unconfirmed", arg0 = u.source.name())}
                else{match self.unread_tag(i){Some(n)=>crate::t!("app.account_n", arg0 = u.source.name(), n = n),None=>u.source.name().to_string()}};
            let button=inner.hit(0.0,cy-slot/2.0,UNREAD_W,slot,self.unread_id(i)).on_hover_text(crate::t!("app.open_name", name = name));
            if button.clicked(){cmds.push(Cmd::ViewMessenger(u));}
        }
        // 上游 v0.6.70：插件通知与消息、额度徽标共用同一条滚动胶囊。
        let health=self.health_badges();
        let health_offset=self.pending_messengers.len();
        #[cfg(windows)]
        let health_len=health.len();
        self.draw_plugin_notice_capsule(&inner,health_offset+health_len,slot,height,self.messenger_scroll,UNREAD_W,cmds);
        for (i,kind) in health.into_iter().enumerate() {
            let cy=2.0+slot*((health_offset+i) as f32+0.5)-self.messenger_scroll;
            if cy< -slot || cy>height+slot {continue;}
            kind.icon(&inner,x,cy,0.8);
            inner.circle(x+10.0,cy-9.0,2.6,Color32::from_rgb(255,59,48));
            let button=crate::quota_ui::bar_tooltip(inner.hit(0.0,cy-slot/2.0,UNREAD_W,slot,kind.id().to_string()),crate::t!("app.click_to_acknowledge_and_reset", arg0 = kind.label()));
            if button.clicked(){self.confirm_health_reminder(kind);}
        }
        // 专注/休息完成提醒：未确认前持续占用一个徽标位，点击确认。
        if self.focus_completion_visible() {
            let k=health_offset+health_len;
            let cy=2.0+slot*((k as f32)+0.5)-self.messenger_scroll;
            if cy>=-slot && cy<=height+slot {
                let label=if self.pomo.phase==Phase::Rest {crate::t!("app.focus_break_done_ack")}else{crate::t!("app.focus_done_ack")};
                inner.circle(x,cy,7.0,Color32::from_rgb(255,59,48));
                inner.centered_text(x,cy,"!",10.0,W::Bold,Color32::WHITE,H::Center);
                let button=crate::quota_ui::bar_tooltip(inner.hit(0.0,cy-slot/2.0,UNREAD_W,slot,"focus-completion"),label.to_string());
                if button.clicked(){self.confirm_focus_completion();}
            }
        }
        if max_scroll>0.0 {
            // 还有没露出的图标：上下边缘各一条淡淡的指示。
            let ink=paint::alpha(theme::WHITE,0.35);
            if self.messenger_scroll>0.5 {c.fill(x-6.0,4.0,12.0,2.0,1.0,ink);}
            if self.messenger_scroll<max_scroll-0.5 {c.fill(x-6.0,height-6.0,12.0,2.0,1.0,ink);}
        }
    }
    /// 收起时的未读入口：每个来源一个图标加小红点（同一来源多个账号合成一个）。只有一条时点它直接跳转，多条时展开面板挑选。
    pub(super) fn draw_unread_stack(&mut self,c:&Card,horizontal:bool,cmds:&mut Vec<Cmd>){
        let sources=self.unread_sources();
        let health=self.health_badges();
        let count=self.pending_messengers.len();
        let icons=sources.len()+health.len();
        #[cfg(windows)]
        let icons=icons+self.plugin_notice_ui.collapsed_count();
        let focus_pending=self.focus_completion_visible();
        let icons=icons+usize::from(focus_pending);
        let step=unread_step(horizontal);
        let at=|k:usize|if horizontal {(16.0+step*k as f32,14.0)}else{(16.0,14.0+step*k as f32)};
        for k in 0..sources.len() {
            let (x,y)=at(k);
            let scale=sources[k].adapter().collapsed_icon_scale;
            crate::extras::messenger_icon(&c.scaled(x,y,scale),x,y,sources[k]);
        }
        for (i,kind) in health.iter().enumerate(){let (x,y)=at(sources.len()+i);kind.icon(c,x,y,0.7);}
        // 每个来源图标右上角一个小红点，不显示数字；插件徽标自带状态点。
        for k in 0..sources.len()+health.len() {let (x,y)=at(k);c.circle(x+8.0,y-7.0,2.6,Color32::from_rgb(255,59,48));}
        let length=self.unread_stack_len(horizontal);
        let messenger_length=if icons==sources.len(){length}else{sources.len() as f32*step+if horizontal{5.0}else{3.0}};
        let (w,h)=if horizontal {(messenger_length,BAR_H)}else{(32.0,messenger_length)};
        if count==1 {
            let u=self.pending_messengers[0];
            let button=c.hit(0.0,0.0,w,h,u.source.name()).on_hover_text(crate::t!("app.open", arg0 = u.source.name()));
            if button.clicked(){cmds.push(Cmd::ViewMessenger(u));}
        }else if count>1 {
            let button=c.hit(0.0,0.0,w,h,"messenger-stack").on_hover_text(crate::t!("app.unread_count_expand_to_choose", count = count));
            if button.clicked(){self.reveal_unread();}
        }
        // 上游 v0.6.70：插件通知的收起徽标接着消息/额度图标排布，各自可点开。
        let health_len=health.len();
        #[cfg(windows)]
        self.draw_plugin_notice_stack(c,horizontal,sources.len()+health_len,step,length,cmds);
        for (i,kind) in health.into_iter().enumerate() {
            let k=sources.len()+i;
            let (x,y)=at(k);
            let start=if k==0{0.0}else{(if horizontal{x}else{y})-step/2.0};
            let end=if k+1==icons{length}else{(if horizontal{x}else{y})+step/2.0};
            let button=if horizontal{c.hit(start,0.0,end-start,BAR_H,kind.id().to_string())}else{c.hit(0.0,start,32.0,end-start,kind.id().to_string())};
            if crate::quota_ui::bar_tooltip(button,crate::t!("app.click_to_acknowledge_and_reset", arg0 = kind.label())).clicked(){self.confirm_health_reminder(kind);}
        }
        if focus_pending {
            let k=sources.len()+health_len;
            let (x,y)=at(k);
            let start=if k==0{0.0}else{(if horizontal{x}else{y})-step/2.0};
            let end=if k+1==icons{length}else{(if horizontal{x}else{y})+step/2.0};
            c.circle(x,y,7.0,Color32::from_rgb(255,59,48));
            c.centered_text(x,y,"!",10.0,W::Bold,Color32::WHITE,H::Center);
            let button=if horizontal{c.hit(start,0.0,end-start,BAR_H,"focus-completion")}else{c.hit(0.0,start,32.0,end-start,"focus-completion")};
            if crate::quota_ui::bar_tooltip(button,crate::t!("app.focus_done_ack").to_string()).clicked(){self.confirm_focus_completion();}
        }
    }
    /// 展开面板，让旁边的未读胶囊露出来。
    pub(crate) fn reveal_unread(&mut self){
        self.notice=None;
        self.open=true; self.forced_open_until=self.t+4.0;
        let target_h=self.expanded_height();
        self.tune_open(PW,target_h);
    }
    /// 拖动中和落位期间窗口使用的位置（-1 … 1，不取整）；其余时候就是保存的位置。
    pub fn placement_offset(&self)->f32 {
        let limit=model::ISLAND_OFFSET_MAX as f32;
        self.drag_glide.map_or(self.settings.island_offset_ratio(),|g|(g.pos/limit).clamp(-1.0,1.0))
    }
    /// 拿起与速度拉伸带来的外形缩放：(宽, 高)。
    pub(super) fn drag_scale(&self)->(f32,f32) {
        let lift=self.drag_lift.pos.max(0.0);let stretch=self.drag_stretch.pos.max(0.0);
        let along=1.0+LIFT_SCALE.0*lift+stretch;
        let arrival=1.0-smoothstep(0.0,0.12,(self.t-self.crossed_at) as f32);
        let across=1.0+LIFT_SCALE.1*lift-stretch*0.5+0.06*arrival;
        if self.side() {(across,along)}else{(along,across)}
    }
}
