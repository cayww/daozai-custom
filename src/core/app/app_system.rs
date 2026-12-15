//! App 的 system 相关方法。
use super::*;

impl App {
    pub(crate) fn window_layout(&self)->std::sync::MutexGuard<'_,crate::settings_window::State>{
        self.settings_window.lock().unwrap_or_else(|e|e.into_inner())
    }

    pub fn save_window_before_exit(&self){self.window_layout().close();}

    #[cfg(windows)]
    pub fn start_tray(&self,state:crate::tray::State)->Option<crate::tray::Tray>{
        let layout=self.settings_window.clone();
        // 自动更新后台下载完成后暂存在这里：用户从托盘退出时安装（不自动重启）。
        let update=self.updates.exit_action();
        // 原生文件选择框会占用界面线程，托盘退出时直接保存最近一次观察到的布局。
        crate::tray::Tray::start_with_exit(state,move||{
            layout.lock().unwrap_or_else(|e|e.into_inner()).close();
            update.apply();
        })
    }

    /// 剪贴板监听是否应运行：置物架模块开启且打开了「记录剪贴板」。
    pub fn clipboard_active(&self)->bool {self.module_on(SHELF_PAGE) && self.settings.clipboard_history}

    /// 常驻电量环：(本机, 手机)，None 表示该来源关闭或没有数据。
    /// 两个来源互不影响，都开就并排画两个环（本机在左）。
    pub(crate) fn battery_rings(&self)->(Option<(Option<u8>,bool)>,Option<(Option<u8>,bool)>) {
        let pc=(self.settings.show_battery&&self.resident_power.0.is_some()).then_some(self.resident_power);
        // 手机电量已迁入「无线设备」页，岛仔常驻栏只显示本机电量。
        let _ = self.phone_resident;
        (pc,None)
    }

    /// 当前要画几个电量环：0 / 1 / 2。
    pub(crate) fn battery_ring_count(&self)->usize {
        let (pc,phone)=self.battery_rings();
        pc.is_some() as usize+phone.is_some() as usize
    }

    /// 文件拖放：插件投放、文件页跳转与拖拽直达状态机；返回是否正悬停文件。
    pub(super) fn handle_file_drop(&mut self, ctx: &egui::Context, env: &Env, win: Rect, dt: f32) -> (bool, bool) {
        // ---------- 输入：拖放 ----------
        let (hovering_files, dropped) = ctx.input(|i| {
            (
                !i.raw.hovered_files.is_empty(),
                i.raw.dropped_files.iter().filter_map(|f| Some(f.path().to_path_buf())).collect::<Vec<_>>(),
            )
        });
        #[cfg(all(windows, feature="sdk-js"))]
        let (plugin_drop_hovered, dropped) = {
            self.plugin_file_drop.poll(&self.plugins);
            let target = self.active_file_drop(env).filter(|_| {
                env.cursor.is_some_and(|cursor| self.file_drop_panel(win).contains(cursor))
            });
            if let Some(id) = target.filter(|_| !dropped.is_empty()).map(str::to_owned) {
                ctx.input_mut(|input| input.raw.dropped_files.clear());
                if let Err(error) = self.plugin_file_drop.start(&self.plugins, &id, dropped, &ctx) {
                    self.messenger_unavailable(error);
                }
                (hovering_files, Vec::new())
            } else { (hovering_files && target.is_some(), dropped) }
        };
        #[cfg(not(all(windows, feature="sdk-js")))]
        let plugin_drop_hovered = false;
        let hovering_files = self.settings.visible_pages[3] && hovering_files && !plugin_drop_hovered;
        if !dropped.is_empty() && self.settings.visible_pages[3] {
            self.on_drop(dropped);
            self.show_page(3);
        } else if hovering_files && !self.drag_hot {
            self.drag_hot = true;
            self.drag_departing = false;
            if self.page != 3 {
                self.drag_saved = Some(self.page);
                self.go(3, if self.page < 3 { 1.0 } else { -1.0 });
            }
        } else if !hovering_files && self.drag_hot {
            // 拖到外面松手 / 取消：安静地退回原页
            self.drag_hot = false;
            self.drag_departing = true;
            if let Some(p) = self.drag_saved.take() {
                self.go(p, if p < 3 { -1.0 } else { 1.0 });
            }
        }
        self.drag_a = crate::core::frame::approach_flag(self.drag_a, self.drag_hot, dt);
        (hovering_files, plugin_drop_hovered)
    }

    #[cfg(all(windows, feature="sdk-js"))]
    pub(super) fn active_file_drop(&self, env: &Env) -> Option<&str> {
        if !self.open || self.reveal <= 0.95 || self.drag_hot || self.drag_departing || self.is_editing()
            || self.position_drag.is_some() || self.drag_glide.is_some()
            || self.plugin_notice_detail_open() || env.screen_locked || env.fullscreen_hidden
            || self.page_from != self.page && self.page_e() < PAGE_TURN_DURATION
        {
            return None;
        }
        let (id, _) = self.status_pages.get(self.page.checked_sub(PAGE_NAMES.len())?)?;
        self.plugins.file_drop_spec(id).map(|_| id.as_str())
    }

    #[cfg(all(windows, feature="sdk-js"))]
    pub(super) fn file_drop_panel(&self, win: Rect) -> Rect {
        let panel = self.island_rect(win, self.w.pos, self.h.pos);
        panel.translate(self.bar_parts(win, panel).0).intersect(win)
    }

    /// 控件弹簧：入场跟着 `reveal` 走（带过冲，就是「弹出来」），按压给 300/0.5 的果冻回弹。
    /// 顺带算好本帧哪些控件真的交给了 GPU —— 画图标的那一边要据此跳过矢量玻璃片。
    pub(super) fn update_ctl_springs(&mut self,origin:Pos2,env:&Env){
        let dt=self.dt.clamp(0.0,0.05);
        // 「弹簧强度」设置：刚度 × 倍率（阻尼比不变，果冻形状一致，只是更快/更慢）。
        // 每帧 tune 很便宜（两次乘法），拖滑杆立即生效，不用重启。
        let sk=self.settings.liquid_spring.clamp(0.2,3.0);
        let zt=self.settings.liquid_zeta.clamp(0.1,1.0);
        self.seek_drag.tune(1000.0*sk,1.0);
        self.mail_tab.tune(300.0*sk,zt);
        let ready=self.ctl_glass_ready_for_controls();
        for ctl in Ctl::ALL {
            let i=ctl.idx();
            let Some((rect,_))=self.ctl_geom(ctl) else {
                self.ctl_appear[i].snap(0.0);self.ctl_press[i].snap(0.0);self.ctl_hover[i].snap(0.0);self.ctl_gpu[i]=false;continue;
            };
            // 悬停弹簧：材质 Frame.ctl_shape.z 用；鼠标在控件热区内目标 1，否则 0。
            let hovered=env.cursor.is_some_and(|p|rect.translate(origin.to_vec2()).contains(p));
            self.ctl_hover[i].target=if hovered {1.0}else{0.0};
            self.ctl_hover[i].tune(300.0*sk,1.0);
            self.ctl_hover[i].step(dt);
            // 进度条圆钮：按在整条进度条上都算按下（滑块上下 40px 内都算，否则几像素很难按中），
            // 否则只有几像素的圆钮很难按中，拖动时放大镜效果出不来。
            let down=if ctl==Ctl::Seek {
                let (bx,bw,by)=self.seek_bar_geom();
                let bar=Rect::from_min_size(Pos2::new(bx-4.0,by-7.0),Vec2::new(bw+8.0,14.0));
                self.pointer_down_on(bar.translate(origin.to_vec2()),env)
            }else{
                self.pointer_down_on(rect.translate(origin.to_vec2()),env)
            };
            self.ctl_press[i].target=if down {1.0}else{0.0};
            // 按压是效果型动效：固定临界阻尼，不跟用户设置的阻尼比走（那个只给入场）。
            self.ctl_press[i].tune(CTL_PRESS.0*sk,CTL_PRESS.1);
            self.ctl_press[i].step(dt);
            self.ctl_appear[i].target=self.reveal;
            self.ctl_appear[i].tune(CTL_APPEAR.0*sk,zt);
            self.ctl_appear[i].step(dt);
            if ctl==Ctl::MailTab {
                // 指示器滑到当前筛选段（0=全部，1=未读）。
                self.mail_tab.target=if self.mail.manage.unread_only {1.0}else{0.0};
                self.mail_tab.step(dt);
            }
            // 圆钮的拖动放大弹簧：按在进度条上就进入放大镜态（尺寸与 mag 同步 ×1.9）。
            // 圆钮的拖动放大弹簧：target 直接用 pages.rs 写入的 egui 真实拖动状态
            // （music_seek_drag 有值 ⇔ 正在拖进度条）。不用自算的 pointer_down_on：
            // 它的热区只有 14 逻辑点高，鼠标略偏出（实测 y 差 2.7）就判成未按下，
            // 而 egui 的 drag 捕获指针后持续跟手 —— 实测拖动中自算 down=false，
            // 放大镜出不来。press 档 k=1000 ζ=1（），干脆不过冲。
            if ctl==Ctl::Seek {
                self.seek_drag.target=if self.music_seek_drag.is_some() {1.0}else{0.0};
                self.seek_drag.step(dt);
            }
            self.ctl_gpu[i]=ready;
        }
    }

    /// 液态玻璃水滴搜索框：每帧推进七个弹簧 + 状态机。
    ///  MetaballSearchRunner 移植：ω=11(k=121) ζ=0.72，半隐式欧拉，
    /// 松手保留速度 → 带过冲冲向胶囊/缩回目标。指针目标由 pages.rs 的拖拽写入
    /// `liquid_search_ptr`，这里只做「按状态设目标 + 积分 + 缩回完成判定」。
    pub(super) fn update_liquid_search(&mut self) {
        let dt = self.dt.clamp(0.0, 1.0 / 30.0);
        match self.liquid_search_state {
            1 => {
                // DRAG：中心跟手（cy 有下限 13，防止拉出面板顶），半宽半高按速度拉伸（+22 上限）。
                let vx = (self.liquid_search_ptr.x - self.liquid_search_last_ptr.x).abs();
                let vy = (self.liquid_search_ptr.y - self.liquid_search_last_ptr.y).abs();
                self.ls_cx.target = self.liquid_search_ptr.x;
                self.ls_cy.target = self.liquid_search_ptr.y.max(13.0);
                let stretch_x = 2.0 + vx.min(26.0);
                let stretch_y = 2.0 + vy.min(26.0);
                self.ls_bx.target = 6.0 + stretch_x;
                self.ls_by.target = 6.0 + stretch_y;
                self.ls_k.target = 64.0;
                self.ls_cont.target = 0.0;
                self.liquid_search_last_ptr = self.liquid_search_ptr;
            }
            2 => {
                // CAPSULE 成形：默认弹簧 ω=11(k=121) ζ=0.72，约 0.3s 快速成形。
                // 保留两阶段"先球后摊"的形态变化，但阈值降低让它快速跨过。
                self.ls_cx.tune(121.0, 0.72);
                self.ls_cy.tune(121.0, 0.72);
                self.ls_bx.tune(100.0, 0.72);
                self.ls_by.tune(121.0, 0.72);
                self.ls_k.tune(121.0, 0.72);
                self.ls_cont.tune(121.0, 0.72);
                self.ls_cx.target = 209.5;
                // 阶段A(圆球下落)：cy 先到 34，bx/by 维持圆球(r≈11)。
                // 阶段B(摊开)：cy 过了 22 后，bx 摊到 163.5、by 收到 10。
                if self.ls_cy.pos < 22.0 {
                    self.ls_cy.target = 34.0;
                    self.ls_bx.target = 11.0;
                    self.ls_by.target = 11.0;
                    self.ls_k.target = 64.0;
                } else {
                    self.ls_cy.target = 42.0;
                    self.ls_bx.target = 163.5;
                    self.ls_by.target = 10.0;
                    self.ls_k.target = 10.0;
                }
                self.ls_cont.target = 0.5;
            }
            3 => {
                // RETRACT：展开的逆过程，原路返回（同样用 ω=11 快速收起）。
                // 阶段A(收回圆球)：扁胶囊 bx 163.5→11、by 10→11、cy 42→34。
                // 阶段B(升回岛顶)：圆球 cy 34→8、bx/by→1，回到岛顶中间消失。
                self.ls_cx.tune(121.0, 0.72);
                self.ls_cy.tune(121.0, 0.72);
                self.ls_bx.tune(100.0, 0.72);
                self.ls_by.tune(121.0, 0.72);
                self.ls_k.tune(121.0, 0.72);
                self.ls_cont.tune(121.0, 0.72);
                self.ls_cx.target = 209.5;
                if self.ls_bx.pos > 20.0 {
                    // 还没收成圆球：先收回圆球态（展开阶段B的逆）。
                    self.ls_cy.target = 34.0;
                    self.ls_bx.target = 11.0;
                    self.ls_by.target = 11.0;
                    self.ls_k.target = 64.0;
                } else {
                    // 已成圆球：升回岛顶并收成小点（展开阶段A的逆）。
                    self.ls_cy.target = 8.0;
                    self.ls_bx.target = 1.0;
                    self.ls_by.target = 1.0;
                    self.ls_k.target = 64.0;
                }
                self.ls_cont.target = 0.0;
                // 半高弹簧降到 2.5 以下 → 回 IDLE（ retract 判定）。
                if self.ls_by.pos < 2.5 {
                    self.liquid_search_state = 0;
                }
            }
            _ => {}
        }
        for s in [&mut self.ls_cx, &mut self.ls_cy, &mut self.ls_bx, &mut self.ls_by,
                  &mut self.ls_k, &mut self.ls_cont] {
            s.step(dt);
        }
    }

    pub(super) fn update_pet(&mut self, env: &Env, cx: f32) {
        let cx=cx+self.resident.position(bar::PET);
        let idle = self.idle_for();
        if self.pet.last_idle >= self.opts.pet_idle && idle < 1.0
            && matches!(self.pet.state, PetState::Dozing | PetState::Sleeping) {
            self.pet.waking_until = self.t + 2.2;
        }
        self.pet.last_idle = idle;
        self.pet.hovered = env.cursor.is_some_and(|p| (p.x-cx).abs() <= BAR_W/2.0+24.0 && (0.0..70.0).contains(&p.y));
        // 宠物担心表情只看本机电量（手机电量已迁入无线设备页）。
        let low_battery=self.battery_rings().0.is_some_and(|(pct,charging)|pct.is_some_and(|v|v<=20)&&!charging);
        self.pet.worried = low_battery || env.network == Some(false);
        let allowed = self.pet_enabled();
        if !allowed { self.pet.reaction = None; self.pet.waking_until = 0.0; self.pet.expressions.clear(); }
        let available = allowed && !self.open && !self.drag_hot;
        let shown = available;
        self.pet_a = anim::approach(self.pet_a, if shown {1.0}else{0.0}, 9.0, self.dt);
        let visible = available && self.pet_a > 0.7 && self.progress() < 0.1;
        self.pet.advance(self.dt, visible);
        let state = self.pet_state();
        // 上游 v0.6.76/77：环境道具（低电电池 / 发热风扇 / 夜间被子）与拖动回弹。
        let temperatures = if allowed && self.settings.performance_temperature && self.module_on(PERFORMANCE_PAGE) {
            [self.performance.latest.cpu_temp, self.performance.latest.gpu_temp]
        } else { [None, None] };
        self.pet.environment(low_battery, temperatures, self.current_hour);
        let speed = self.drag_glide.filter(|_| available && crate::bar_layout::animations_enabled())
            .map_or(0.0, |glide| glide.vel / crate::model::ISLAND_OFFSET_MAX as f32);
        self.pet.follow_drag(speed, self.dt);
        let gaze = env.cursor.map(|p| crate::pet::pointer_gaze(p.x - cx, p.y - 15.0))
            .unwrap_or([(self.t as f32 * 0.35).sin()*0.8, 0.0]);
        if !self.deep_sleep {self.pet.step(state, self.t, self.dt, gaze, visible);}
    }
}
