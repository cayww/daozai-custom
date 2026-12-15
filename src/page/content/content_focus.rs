//! page/content 的 focus 相关方法。
use super::*;

impl App {
    // ================= 专注（番茄钟） =================
    pub(crate) fn page_focus(&mut self, c: &Card, header: &Card, _env: &Env) {
        let glassy=self.glassy();
        if header.hit(90.0,8.0,42.0,21.0,"focus-settings").on_hover_text("专注设置").clicked(){self.open_settings_category(2);}
        header.text(111.0,23.0,crate::t!("local_ui.settings"),10.5,W::Regular,theme::GRAY,H::Center);        let (rx, ry, rr) = (79.0, 74.0, 32.0);
        let frac = self.ring_shown.pos.clamp(0.0, 1.0);
        let run = c.ui.ctx().animate_bool_with_time(egui::Id::unique("pomo-run"), self.pomo.running, 0.3);
        let resting=self.pomo.phase!=Phase::Focus;
        let (top,bottom)=if resting{(theme::SOFT_GREEN,mix(theme::SOFT_GREEN,Color32::BLACK,0.2))}else{(theme::RED_TOP,theme::RED)};
        // 外圈柔光；计时中缓慢呼吸
        let breathe = 0.5 + 0.5 * ((self.t * 2.2).sin() as f32);
        let glow = 0.30 + 0.25 * run * breathe;
        c.glow(rx, ry, 48.0, paint::alpha(bottom, glow * 0.55));
        c.ring(rx, ry, rr, 7.0, if resting{mix(theme::CARD,top,0.18)}else{Color32::from_rgb(58,22,26)});
        // 渐变进度环随当前阶段配色。
        if frac > 0.001 {
            let steps = (120.0 * frac).ceil().max(2.0) as usize;
            let a0 = -FRAC_PI_2;
            let mut prev = (rx + rr * a0.cos(), ry + rr * a0.sin());
            for i in 1..=steps {
                let a = a0 + TAU * frac * i as f32 / steps as f32;
                let next = (rx + rr * a.cos(), ry + rr * a.sin());
                let t = ((prev.1 + next.1) * 0.5 - (ry - rr)) / (2.0 * rr);
                c.seg(prev, next, 7.0, mix(top, bottom, t));
                prev = next;
            }
            // 圆头
            c.circle(rx, ry - rr, 3.5, top);
            c.circle(prev.0, prev.1, 3.5, mix(top, bottom, (prev.1 - (ry - rr)) / (2.0 * rr)));
        }
        let hand = if self.pomo.running { (self.t as f32 * 1.2) % TAU } else { 0.0 };
        if resting {
            let t=if self.pomo.running && crate::bar_layout::animations_enabled(){self.t as f32}else{0.0};
            crate::focus_bar::tea(&c.scaled_static(rx,ry,2.2),rx,ry,frac,t);
        }else{paint::stopwatch(c, rx, ry + 0.5, 15.5, hand * run, theme::WHITE);}

        let secs = self.pomo.remaining.max(0.0).ceil() as u32;
        c.text(264.0, 61.0, &format!("{:02}:{:02}", secs / 60, secs % 60), size::HERO + 1.0, W::Bold, if resting{theme::SOFT_GREEN}else{theme::WHITE}, H::Center);
        c.text(264.0, 79.0, self.pomo.phase.label(), size::SMALL, W::Regular, theme::GRAY, H::Center);

        // 重置：点一下图标转一圈
        let r = c.hit(317.0, 38.0, 24.0, 24.0, "f-reset");
        let (h, _) = c.hover_t(&r);
        let reset_ctl = Ctl::FocusReset;
        let rc = c.scaled(329.0, 50.0, self.ctl_scale(reset_ctl)).unsnapped();
        if glassy {
            if !self.ctl_on_gpu(reset_ctl) {
                paint::gpu_preview_disc(&rc, 329.0, 50.0, 11.0, 0.14 + h * 0.40);
            }
        } else {
            rc.circle(329.0, 50.0, 11.0, mix(Color32::from_rgb(28, 28, 30), Color32::from_rgb(50, 50, 54), h));
        }
        paint::reset(&rc, 329.0, 50.0, -self.reset_spin.pos, Color32::from_gray(230));
        if r.clicked() {
            self.pomo.remaining = self.phase_secs(self.pomo.phase);
            self.pomo.running = false;
            self.reset_spin.target += TAU;
        }

        for (phase,label,x,width,id) in [(Phase::Focus,crate::t!("extras.focus"),148.0,88.0,"f-focus"),(Phase::Rest,crate::t!("app.break"),292.0,88.0,"f-rest")] {            let selected=self.pomo.phase==phase;
            let accent=if phase==Phase::Focus{theme::RED_TOP}else{theme::SOFT_GREEN};
            let ctl=if phase==Phase::Focus {Ctl::Focus} else {Ctl::Rest};
            // 上游原仓库（upstream/main:src/pages.rs）的按钮底色：选中混强调色 22%，未选中中性 BTN。
            let background=if selected{mix(theme::BTN,accent,0.22)}else{theme::BTN};
            let hover_bg=if selected{mix(theme::BTN_HOVER,accent,0.25)}else{theme::BTN_HOVER};
            let (response,button)=if glassy {
                // 展开动画期还没有 GPU 透镜；用同一份选中底色做矢量预览，
                // 不画白色描边（GPU 接管后白边会消失，提前画只会闪一下）。
                let response=c.hit(x,94.0,width,25.0,id);
                let (hover,_)=c.hover_t(&response);
                let card=c.scaled(x+width/2.0,106.5,self.ctl_scale(ctl)).unsnapped();
                let tint=if selected{paint::alpha(accent,0.28)}else{paint::alpha(background,0.34)};
                let fill=mix(tint,Color32::from_white_alpha((12.0+16.0*hover) as u8),hover);
                let from=paint::chrome_mark(&card);
                paint::gpu_preview_chip(&card,x,94.0,width,25.0,12.5,fill);
                // 选中态红/绿强调底保留原色：材质皮肤的调色板会把低饱和深红/深绿当灰色映射。
                paint::keep_color_since(&card,from);
                (response,card)
            } else {
                let from=paint::chrome_mark(c);
                let pair=capsule(c,x,94.0,width,25.0,id,background,hover_bg);
                // 同上：选中态红/绿底不被材质调色板去色成灰。
                paint::keep_color_since(c,from);
                pair
            };
            button.text(x+width/2.0,110.0,label,size::BODY,W::Semibold,theme::WHITE,H::Center);
            if response.clicked(){self.set_phase(phase);}
        }
        let (b2, c2) = capsule(c, 246.0, 94.0, 36.0, 25.0, "f-start", theme::RED, Color32::from_rgb(255, 82, 98));
        paint::play_pause(&c2, 264.0, 106.5, 11.0, run, theme::WHITE);
        let b2=b2.on_hover_text(if self.pomo.running{crate::t!("pages.pause_timer")}else{crate::t!("pages.start_timer")});
        if b2.clicked() {
            if self.pomo.remaining <= 0.0 {
                self.pomo.remaining = self.phase_secs(self.pomo.phase);
            }
            self.pomo.running = !self.pomo.running;
        }
    }
    pub(super) fn set_phase(&mut self, ph: Phase) {
        if self.pomo.phase==ph {return;}
        self.pomo.phase = ph;
        self.pomo.remaining = self.phase_secs(ph);
        self.pomo.running = false;
    }
    /// 从现在起 secs 秒后的时钟读数（HH:MM）。
    pub(super) fn clock_after(env: &Env, secs: f64) -> String {
        let total = env.hour() as u32 * 60 + env.minute() + secs.max(0.0) as u32 / 60;
        format!("{:02}:{:02}", (total / 60) % 24, total % 60)
    }
    /// 健康页：标题「健康」后接「喝水 | 久坐」分段切换。两种模式是同一套版式——
    /// 大数字、右上开关、状态行、进度条、主按钮 + 设置、右侧进度环都在同一位置，
    /// 只换内容和主色（蓝 / 绿）。设置按钮、分隔线和开关本体不随切换闪动。
    pub(crate) fn page_water(&mut self, c: &Card, header: &Card, env: &Env) {
        let glassy=self.glassy();
        let sv = self.sit_view_t.pos.clamp(0.0, 1.0);
        self.health_tabs(header, 15.0, sv);

        // 共用的开关：位置不变，颜色和旋钮图标随模式过渡。
        let sit = self.sit_mode;
        let sw = c.hit(160.0, 35.0, 38.0, 22.0, "w-remind")
            .on_hover_text(match (sit, if sit { self.settings.sit_remind } else { self.water.remind }) {
                (false, true) => crate::t!("pages.turn_off_water_reminders"), (false, false) => crate::t!("pages.turn_on_water_reminders"),
                (true, true) => crate::t!("pages.turn_off_movement_reminders"), (true, false) => crate::t!("pages.turn_on_movement_reminders"),
            });
        let (sh, _) = c.hover_t(&sw);
        let on = lerp(self.remind_t.pos, self.sit_t.pos, sv);
        let accent = mix(theme::BLUE, theme::SIT_GREEN, sv);
        let track = mix(Color32::from_rgb(58, 58, 62), accent, on.clamp(0.0, 1.0));
        c.fill(162.0, 36.0, 34.0, 20.0, 10.0, mix(track, theme::WHITE, sh * 0.08));
        let kx = lerp(172.0, 186.0, on);
        c.circle(kx, 46.0, 8.0, theme::WHITE);
        let ink = mix(Color32::from_gray(140), accent, on.clamp(0.0, 1.0));
        paint::bell(&c.scaled_static(kx, 46.0, 0.9), kx, 46.0, ink, 0.0);
        if sw.clicked() {
            if sit {
                self.settings.sit_remind = !self.settings.sit_remind;
                self.settings.save();
                self.confirm_health_reminder(crate::extras::HealthReminder::Sit);
                self.say(if self.settings.sit_remind { crate::t!("pages.movement_reminders_on") } else { crate::t!("pages.movement_reminders_off") });
            } else {
                self.water.remind = !self.water.remind;
                self.water.save();
                self.confirm_health_reminder(crate::extras::HealthReminder::Water);
                self.say(if self.water.remind { crate::t!("pages.water_reminders_on") } else { crate::t!("pages.water_reminders_off") });
            }
        }

        let set_ctl = Ctl::HealthSettings;
        let set_s = self.ctl_scale(set_ctl);
        let (s, sc) = if glassy {
            let s = c.hit(111.0, 98.0, 66.0, 25.0, "w-set");
            let (hv, _) = c.hover_t(&s);
            let sc = c.scaled_text(144.0, 110.5, set_s, set_s).unsnapped();
            if !self.ctl_on_gpu(set_ctl) {
                paint::gpu_preview_chip(&sc, 111.0, 98.0, 66.0, 25.0, 12.5,
                    Color32::from_white_alpha((12.0 + 16.0 * hv) as u8));
            }
            (s, sc)
        } else {
            capsule(c, 111.0, 98.0, 66.0, 25.0, "w-set", theme::BTN, theme::BTN_HOVER)
        };
        // 图标 + 文字作为一组居中（此前偏左 3px）。
        let (icon_x,label_x,label_size)=if crate::locale::is_english() {(123.0,154.0,10.5)}else{(129.0,152.0,size::BODY)};
        paint::sliders(&sc, icon_x, 110.5, theme::WHITE);
        sc.text(label_x, 114.0, crate::t!("extras.settings"), label_size, W::Regular, theme::WHITE, H::Center);
        if s.clicked() { self.open_settings_category(1); }
        c.fill(208.0, 36.0, 1.0, 86.0, 0.5, Color32::from_rgb(30, 30, 33));

        // 内容原地交叉淡化，不滑动；不可见的一侧不接收点击。
        if sv < 0.99 {
            let wc = c.faded(1.0 - sv);
            self.water_body(&if sit { wc.ghost() } else { wc }, env);
        }
        if sv > 0.01 {
            let sc = c.faded(sv);
            self.sit_body(&if sit { sc } else { sc.ghost() }, env);
        }
    }
    /// 标题「健康提醒」（「提醒」随模式变蓝 / 绿）与紧跟其后的分段切换：水滴 = 喝水，椅子 = 久坐。
    /// 胶囊外框与标题字等高（11..27），读起来像标题的一部分。设置子页的标题也用它。
    pub(crate) fn health_tabs(&mut self, c: &Card, x: f32, sv: f32) {
        let accent_now = mix(theme::BLUE, theme::SIT_GREEN, sv);
        let wa = c.text(x, 25.0, crate::t!("pages.health"), size::TITLE, W::Bold, theme::WHITE, H::Left);
        let wb = c.text(x + wa + 1.5, 25.0, crate::t!("pages.reminders"), size::TITLE, W::Bold, accent_now, H::Left);
        let x0 = x + wa + 1.5 + wb + 7.0;
        let (w, y, h) = (22.0, 11.0, 16.0);
        c.fill(x0, y, w * 2.0 + 3.0, h, h / 2.0, Color32::from_rgb(30, 30, 33));
        let px = lerp(x0 + 1.5, x0 + 1.5 + w, sv);
        let pill = mix(Color32::from_rgb(22, 62, 108), Color32::from_rgb(26, 84, 54), sv);
        c.fill(px, y + 1.5, w, h - 3.0, (h - 3.0) / 2.0, pill);
        for i in 0..2 {
            let ix = x0 + 1.5 + i as f32 * w;
            let r = c.hit(ix, y - 3.0, w, h + 6.0, ("health-tab", i))
                .on_hover_text(if i == 0 { crate::t!("pages.water_reminders") } else { crate::t!("pages.movement_reminders") });
            let (hv, _) = c.hover_t(&r);
            let act = if i == 0 { 1.0 - sv } else { sv };
            let accent = if i == 0 { theme::BLUE } else { theme::SIT_GREEN };
            let icon = mix(mix(Color32::from_gray(110), Color32::from_gray(170), hv), mix(accent, theme::WHITE, 0.25), act);
            if i == 0 {
                paint::droplet(c, ix + w / 2.0, y + h / 2.0, 8.5, icon);
            } else {
                paint::chair(c, ix + w / 2.0, y + h / 2.0, 0.34, icon);
            }
            if r.clicked() { self.sit_mode = i == 1; }
        }
    }
    pub(super) fn water_body(&mut self, c: &Card, env: &Env) {
        let glassy = self.glassy();
        let pct = self.water.percent();
        let liters = self.water_ml / 1000.0;
        let pending=self.health_pending[crate::extras::HealthReminder::Water as usize];
        if pending {
            c.text(44.0,59.0,crate::t!("pages.drink_water"),24.0,W::Bold,theme::BLUE,H::Left);
        }else{
            let ww = c.text(44.0, 61.0, &format!("{liters:.1}"), size::HERO, W::Bold, theme::WHITE, H::Left);
            c.text(44.0 + ww + 5.0, 60.0, &format!("/ {:.1} L", self.water.goal_ml as f32 / 1000.0), 11.0, W::Semibold, theme::GRAY, H::Left);
        }

        // 今天 · 3% · 下次 08:07
        let mut x = 44.0;
        x += c.text(x, 77.0, crate::t!("pages.today"), size::SMALL, W::Regular, theme::GRAY, H::Left);
        x += c.text(x, 77.0, &format!("{pct:.0}%"), size::SMALL, W::Bold, theme::BLUE, H::Left);
        if pending {
            c.text(x,77.0,crate::t!("pages.pending"),size::SMALL,W::Regular,theme::BLUE,H::Left);
        } else if self.water.percent()>=100.0 {
            c.text(x,77.0,crate::t!("pages.goal_met"),size::SMALL,W::Regular,theme::GRAY,H::Left);
        } else if self.water.remind && self.lunch_now(env) {
            c.text(x, 77.0, crate::t!("pages.lunch_break"), size::SMALL, W::Regular, theme::GRAY, H::Left);
        } else if self.water.remind && self.water_hours(env.hour() as u32) {
            c.text(x, 77.0, &crate::t!("pages.next_at_next", next = self.next_hint(env)), size::SMALL, W::Regular, theme::GRAY, H::Left);
        }
        c.fill(44.0, 84.0, 151.0, 3.5, 1.75, Color32::from_rgb(34, 34, 37));
        let f = self.water_ring.pos.clamp(0.0, 1.0);
        if f > 0.0 {
            c.fill(44.0, 84.0, (151.0 * f).max(3.5), 3.5, 1.75, theme::BLUE);
        }

        let drink_ctl = Ctl::WaterDrink;
        let drink_s = self.ctl_scale(drink_ctl);
        let (d, dc) = if glassy {
            let d = c.hit(43.0, 98.0, 62.0, 25.0, "w-drink");
            let (hv, _) = c.hover_t(&d);
            let dc = c.scaled_text(74.0, 110.5, drink_s, drink_s).unsnapped();
            if !self.ctl_on_gpu(drink_ctl) {
                paint::gpu_preview_chip(&dc, 43.0, 98.0, 62.0, 25.0, 12.5,
                    mix(paint::alpha(theme::BLUE, 0.28), Color32::from_white_alpha((10.0 + 12.0 * hv) as u8), hv));
            }
            (d, dc)
        } else {
            capsule(c, 43.0, 98.0, 62.0, 25.0, "w-drink", theme::BLUE_DEEP, Color32::from_rgb(22, 92, 165))
        };
        paint::droplet(&dc, 56.0, 110.5, 11.0, Color32::from_rgb(120, 200, 255));
        dc.text(65.0, 114.0, crate::t!("pages.drink"), size::BODY, W::Semibold, Color32::from_rgb(220, 236, 255), H::Left);
        if d.clicked() { self.drink_water(); }
        if self.last_drink.is_some() {
            c.text(191.0,114.0,crate::t!("pages.undo"),10.5,W::Regular,theme::GRAY,H::Center);
            if c.hit(177.0,98.0,28.0,25.0,"water-undo").on_hover_text(crate::t!("pages.undo_the_last_water_entry")).clicked() {
                if let Some((ml,hour))=self.last_drink.take() {
                    self.water.drunk_ml=self.water.drunk_ml.saturating_sub(ml);
                    self.water.hours[hour]=self.water.hours[hour].saturating_sub(ml);
                    self.water.save(); self.say(crate::t!("pages.entry_undone"));
                }
            }
        }

        // 右侧：环形 ↔ 柱状图（点右侧区域或右上角两颗豆切换）
        let vt = self.water_view_t.pos;
        let area = c.hit(214.0, 30.0, 166.0, 96.0, "w-view");
        if area.clicked() {
            self.water_view = 1 - self.water_view;
        }
        for i in 0..2 {
            let on = if i == 0 { 1.0 - vt.clamp(0.0, 1.0) } else { vt.clamp(0.0, 1.0) };
            let w = lerp(3.0, 7.0, on);
            let x = 362.0 + i as f32 * 8.0 - w / 2.0 + if i == 0 { -1.0 * on } else { 1.0 * on };
            c.fill(x, 33.5, w, 3.0, 1.5, mix(Color32::from_gray(80), theme::WHITE, on));
        }

        let ring_a = 1.0 - smoothstep(0.0, 0.6, vt);
        if ring_a > 0.0 {
            let k = 1.0 + 0.22 * vt;
            let rc = c.faded(ring_a).scaled_text(292.0, 78.0, k, 1.0);
            Self::progress_ring(&rc, 292.0, 78.0, 33.0, 6.0, f, theme::WATER_TRACK, theme::BLUE);
            rc.text(292.0, 86.0, &format!("{pct:.0}"), 26.0, W::Bold, theme::WHITE, H::Center);
            paint::droplet(&rc, 287.0, 97.0, 7.0, theme::CYAN);
            rc.text(292.5, 100.0, "%", 10.5, W::Semibold, Color32::from_gray(217), H::Left);
        }
        let chart_a = smoothstep(0.25, 1.0, vt);
        if chart_a > 0.0 {
            self.water_chart(&c.faded(chart_a), env, vt);
        }
    }
    /// 久坐：与喝水同一版式，但只讲一件事——「还有多久该起来」。
    /// 左边大数字是倒计时，状态行补充已坐多久和几点提醒；右侧环是到下次提醒的进度，环心是椅子，
    /// 提醒后保持待处理，确认或起身后才重新计时。
    pub(super) fn sit_body(&mut self, c: &Card, env: &Env) {
        let glassy = self.glassy();
        let on = self.settings.sit_remind;
        let sat = self.sat_minutes();
        let goal = self.settings.sit_minutes.max(1);
        let focusing = self.pomo.running && self.pomo.phase == Phase::Focus;
        let lunch = self.lunch_now(env);
        let in_hours = self.remind_window(env);
        let left = ((self.sit_due() - self.t).max(0.0) / 60.0).ceil() as u32;
        let pending = on && self.health_pending[crate::extras::HealthReminder::Sit as usize];
        let counting = on && !pending && left > 0;
        // 待处理时进度停在满环，确认后从零开始。
        let frac = if on { (1.0 - (self.sit_due() - self.t) / (goal as f64 * 60.0)).clamp(0.0, 1.0) as f32 }
            else { (sat as f32 / goal as f32).clamp(0.0, 1.0) };
        let fill = theme::SIT_GREEN;

        if pending {
            c.text(44.0, 59.0, crate::t!("pages.time_to_move"), 24.0, W::Bold, fill, H::Left);
        } else if counting {
            let ww = c.text(44.0, 61.0, &left.to_string(), size::HERO, W::Bold, theme::WHITE, H::Left);
            c.text(44.0 + ww + 5.0, 60.0, crate::t!("pages.min_to_go"), 11.0, W::Semibold, theme::GRAY, H::Left);
        } else {
            c.text(44.0,59.0,if on{crate::t!("pages.waiting")}else{crate::t!("pages.off")},24.0,W::Bold,theme::GRAY,H::Left);
        }

        // 已坐 25 分钟 · 10:45 提醒
        let tail = if pending { crate::t!("pages.stand_or_confirm_to_reset").to_string() }
            else if !on { crate::t!("pages.movement_reminders_off").to_string() }
            else if lunch { crate::t!("pages.paused_during_lunch").to_string() }
            else if !in_hours { crate::t!("pages.active_start_02_00_end_02_00", start = self.settings.water_start : {:02}, end = self.settings.water_end : {:02}) }
            else if !counting && focusing { crate::t!("pages.resumes_after_focus").to_string() }
            else { crate::t!("pages.next_at_time", time = Self::clock_after(env, self.sit_due() - self.t)) };
        let mut x = 44.0;
        if !pending && counting {
            x += c.text(x, 77.0, crate::t!("pages.seated"), size::SMALL, W::Regular, theme::GRAY, H::Left);
            x += c.text(x, 77.0, &crate::t!("pages.sat_min", sat = sat), size::SMALL, W::Bold, fill, H::Left);
            x += c.text(x,77.0," · ",size::SMALL,W::Regular,theme::GRAY,H::Left);
        }
        c.text(x, 77.0, &tail, size::SMALL, W::Regular, theme::GRAY, H::Left);
        c.fill(44.0, 84.0, 151.0, 3.5, 1.75, Color32::from_rgb(34, 34, 37));
        if frac > 0.0 {
            c.fill(44.0, 84.0, (151.0 * frac).max(3.5), 3.5, 1.75, fill);
        }

        let stand_ctl = Ctl::SitStand;
        let stand_s = self.ctl_scale(stand_ctl);
        let (b, bc) = if glassy {
            let b = c.hit(43.0, 98.0, 62.0, 25.0, "sit-stand");
            let (hv, _) = c.hover_t(&b);
            let bc = c.scaled_text(74.0, 110.5, stand_s, stand_s).unsnapped();
            if !self.ctl_on_gpu(stand_ctl) {
                paint::gpu_preview_chip(&bc, 43.0, 98.0, 62.0, 25.0, 12.5,
                    mix(paint::alpha(theme::SIT_GREEN, 0.28), Color32::from_white_alpha((10.0 + 12.0 * hv) as u8), hv));
            }
            (b, bc)
        } else {
            capsule(c, 43.0, 98.0, 62.0, 25.0, "sit-stand", Color32::from_rgb(24, 84, 52), Color32::from_rgb(30, 104, 64))
        };
        paint::chair(&bc, 55.5, 110.5, 0.36, Color32::from_rgb(150, 230, 180));
        bc.text(64.0, 114.0, crate::t!("pages.stood_up"), if crate::locale::is_english() {9.0} else {size::BODY}, W::Semibold, Color32::from_rgb(220, 244, 228), H::Left);
        if b.on_hover_text(crate::t!("pages.confirm_you_stood_up_and_reset_the_timer")).clicked() { self.stood_up(); }

        // 右侧：与喝水同一个环，环心是椅子。
        Self::progress_ring(c, 292.0, 78.0, 33.0, 6.0, frac, Color32::from_rgb(16, 48, 32), if on { fill } else { Color32::from_gray(90) });
        let (label, ink) = if !on { (crate::t!("pages.off_2"), theme::GRAY) }
            else if pending { (crate::t!("pages.move"), fill) }
            else { (crate::t!("pages.seated_2"), Color32::from_gray(217)) };
        paint::chair(c, 292.0, 76.0, 0.75, if !on { theme::GRAY } else if pending { fill } else { theme::WHITE });
        c.text(292.0, 101.0, label, 10.5, W::Semibold, ink, H::Center);
    }
    /// 底部留缺口的进度环（约 276°），起点有圆头亮点。
    pub(super) fn progress_ring(c: &Card, cx: f32, cy: f32, r: f32, thick: f32, frac: f32, track: Color32, color: Color32) {
        let start = 132.0f32.to_radians();
        let sweep = 276.0f32.to_radians();
        c.arc(cx, cy, r, start, start + sweep, thick, track);
        c.circle(cx + r * start.cos(), cy + r * start.sin(), thick * 0.5, track);
        c.circle(cx + r * (start + sweep).cos(), cy + r * (start + sweep).sin(), thick * 0.5, track);
        let end = start + sweep * frac;
        if frac > 0.002 {
            c.arc(cx, cy, r, start, end, thick, color);
        }
        c.circle(cx + r * start.cos(), cy + r * start.sin(), thick * 0.55, color);
        if frac > 0.002 {
            c.circle(cx + r * end.cos(), cy + r * end.sin(), thick * 0.5, color);
        }
    }
    /// 今日分小时柱状图：12 根柱，从当前时间往前；柱子依次升起。
    pub(super) fn water_chart(&self, c: &Card, env: &Env, vt: f32) {
        let hour = env.hour();
        let first = hour.saturating_sub(8).min(12);
        let (x0, bottom, top) = (224.0, 103.0, 52.0);
        let max = self.water.hours.iter().copied().max().unwrap_or(0).max(500) as f32;
        let scale = if max > 500.0 { (max / 250.0).ceil() * 250.0 } else { 500.0 };
        for (i, label) in [(0.0, format!("{}", scale as u32)), (0.5, format!("{}", (scale / 2.0) as u32)), (1.0, "0 ml".to_string())] {
            let y = lerp(top, bottom, i);
            c.text(343.0, y + 3.0, &label, size::TINY, W::Regular, theme::DIM, H::Left);
            if i == 0.5 {
                for k in 0..28 {
                    c.fill(x0 + k as f32 * 4.0, y, 2.0, 0.8, 0.0, Color32::from_gray(48));
                }
            }
        }
        c.fill(x0 - 2.0, bottom + 1.5, 114.0, 0.8, 0.0, Color32::from_gray(48));
        for i in 0..12 {
            let hr = first + i;
            let x = x0 + i as f32 * 9.4;
            // 依次升起：每根晚 18 ms
            let rise = anim::ease_out_cubic(((vt - 0.3 - i as f32 * 0.03) / 0.5).clamp(0.0, 1.0));
            let full = bottom - top;
            c.fill(x, bottom - full * rise, 5.6, full * rise, 2.8, Color32::from_rgb(26, 26, 29));
            let v = self.water.hours.get(hr).copied().unwrap_or(0) as f32;
            if v > 0.0 {
                let hgt = (full * (v / scale)).max(5.6) * rise;
                let col = if hr == hour { theme::BLUE } else { Color32::from_rgb(40, 120, 190) };
                c.fill(x, bottom - hgt, 5.6, hgt, 2.8, col);
            } else if hr == hour {
                c.circle(x + 2.8, bottom - 2.8, 2.8 * rise, theme::BLUE);
            }
            if hr % 3 == 0 {
                c.text(x + 2.8, 117.0, &format!("{hr:02}"), size::TINY, W::Regular, theme::GRAY, H::Center);
            }
        }
    }
}
