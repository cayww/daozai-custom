//! page/performance 的 page 相关方法。
use super::*;

impl App {
    /// 当前详情页的程序列表还能往下滚几行；不是 CPU、内存详情或列表不满一屏时为 0。
    pub(crate) fn performance_list_max(&self) -> usize {
        let r = &self.performance.latest;
        let len = match self.performance_view() {
            View::Cpu => r.by_cpu.len(),
            View::Memory => r.by_memory.len(),
            _ => return 0,
        };
        len.saturating_sub(LIST_ROWS)
    }
    pub(crate) fn page_performance(&mut self, c: &Card) {
        let ctx = c.ui.ctx().clone();
        let t = ctx.input(|i| i.time);
        // 颗粒闪烁按固定节奏重绘，只在页面真正显示时。
        if c.live {
            ctx.request_repaint_after(SHIMMER);
        }
        let view = self.performance_view();
        // 换到别的详情页时程序列表回到顶部；同一页收起再展开还停在原处。
        if view != self.performance.list_view {
            self.performance.list_view = view;
            self.performance.list_first = 0;
        }
        self.performance.list_first = self.performance.list_first.min(self.performance_list_max());
        // 总览 ↔ 详情切换时整页交叉淡入，并有一点缩放，像推进去 / 退出来。
        // 动画状态不区分可交互与否：展开到一半（只画不交互）和展开完成共用一份，重新展开时不会从旧值再跳一次。
        let depth = ctx.animate_bool_with_time(egui::Id::unique("performance-depth"), view != View::Overview, 0.26);
        let r = self.performance.latest.clone();
        if depth < 1. {
            let k = 1. - depth;
            let layer = c.faded(k * k).scaled(209.5, PAGE_H / 2., 1. + 0.04 * depth);
            let layer = if view == View::Overview { layer } else { layer.ghost() };
            self.performance_overview(&layer, &r, t);
        }
        if depth > 0. {
            let layer = c.faded(depth * depth).scaled(209.5, PAGE_H / 2., 0.96 + 0.04 * depth);
            let layer = if view == View::Overview { layer.ghost() } else { layer };
            // 退回总览的途中仍然画上一个详情页。
            let shown = if view == View::Overview { self.performance.last_detail } else { view };
            self.performance_detail(&layer, shown, &r, t);
        }
        if view != View::Overview {
            self.performance.last_detail = view;
        }
    }
    pub(super) fn performance_overview(&mut self, c: &Card, r: &Reading, t: f64) {
        let ctx = c.ui.ctx().clone();
        // ---- CPU、显卡、内存：大数字 + 读数柱 + 一分钟曲线，底部一条各自的「构成」 ----
        let monitor_temperature = self.settings.performance_temperature;
        let cpu_temp = r.cpu_temp.filter(|_| monitor_temperature);
        let gpu_temp = r.gpu_temp.filter(|_| monitor_temperature);
        let cpu_sub = match (cpu_temp, r.cpu_mhz) {
            (Some(temp), Some(mhz)) => format!("{temp:.0}°C · {:.1} GHz", mhz / 1000.),
            (Some(temp), None) => temperature(Some(temp)),
            (None, Some(mhz)) => format!("{:.2} GHz", mhz / 1000.),
            (None, None) => String::new(),
        };
        let subs = [
            cpu_sub,
            gpu_temp.map(|v| format!("{v:.0} °C")).unwrap_or_else(|| r.gpu_name.replace("(R)", "").replace("Intel ", "").replace("NVIDIA ", "").replace("AMD ", "")),
            capacity(r.memory),
        ];
        let (parts, _) = memory_parts(r);
        let (used, total) = r.memory.unwrap_or((0, 0));
        // 核显几乎没有专用显存（几十到一两百 MB），这时总览改看共享显存。
        let integrated = r.shared_memory.is_some() && r.video_memory.is_none_or(|(_, total)| total < 512 * 1048576);
        let vram = if integrated { r.shared_memory } else { r.video_memory };
        let rows = [
            (crate::t!("performance_ui.logical_cpus"), if r.cores.is_empty() { "—".to_string() } else { r.cores.len().to_string() }),
            (if integrated { crate::t!("performance_ui.shared_gpu_memory") } else { crate::t!("performance_ui.dedicated_gpu_memory") }, capacity(vram)),
            (crate::t!("performance_ui.available"), r.memory.map_or_else(|| "—".into(), |_| bytes(total.saturating_sub(used)))),
        ];
        for (i, view) in [View::Cpu, View::Gpu, View::Memory].into_iter().enumerate() {
            let [x, y, w, _] = top_card(i);
            let color = COLORS[i];
            let value = metric(r, i);
            let hover = self.overview_card_frame(c, overview_card(view), view, view.key(), color);
            c.circle(x + 12., y + 15., 2.4, color);
            c.centered_text(x + 19., y + 15., view.label(), 10., W::Regular, mix(MUTED, INK, hover), H::Left);
            if let Some(p) = self.peak(|s| metric(s, i), 60.) {
                c.centered_text(x + w - 10., y + 15., &crate::t!("performance_ui.peak_p_0", p = p : {:.0}), 8.5, W::Regular, FAINT, H::Right);
            }
            let shown = value.map(|v| if c.live { ctx.animate_value_with_time(egui::Id::unique(("performance-top", i)), v, 0.45) } else { v });
            match shown {
                Some(v) => {
                    let nw = c.text(x + 11., y + 54., &format!("{v:.0}"), 26., W::Bold, INK, H::Left);
                    c.text(x + 12.5 + nw, y + 54., "%", 11., W::Semibold, MUTED, H::Left);
                }
                None => {
                    c.text(x + 11., y + 54., "—", 26., W::Bold, FAINT, H::Left);
                }
            }
            let sub_color = temperature_color([cpu_temp, gpu_temp, None][i]);
            let sub_color = if sub_color == INK { MUTED } else { sub_color };
            let sub_w = w - if i == 0 { 43. } else { 50. };
            c.text(x + 11., y + 69., &c.fit(&subs[i], 9.5, W::Regular, sub_w), 9.5, W::Regular, sub_color, H::Left);
            self.plot(c, |s| metric(s, i), [x + 10., y + 74., w - 50., 16.], 60., 100., color, 1.1, 0.22, false, true);
            tank(c, [x + w - 29., y + 25., 19., 65.], shown, color, t, 3 + i as u32 * 131);
            let (label, amount) = &rows[i];
            c.text(x + 11., y + 104., label, 8.5, W::Regular, MUTED, H::Left);
            c.text(x + w - 10., y + 104., &c.fit(amount, 8.5, W::Bold, w - 60.), 8.5, W::Bold, INK, H::Right);
            let strip = [x + 10., y + 109., w - 20., 16.];
            match i {
                0 => self.core_bars(c, strip, 16, Some(t)),
                1 => glass_bar(c, strip, &[(share(vram).unwrap_or(0.), color)], None, r.gpu.unwrap_or(0.) / 100., t, 5, "overview-vram"),
                _ => {
                    let whole = total.max(1) as f32;
                    glass_bar(c, strip, &parts.map(|(_, n, col)| (n as f32 / whole, col)), None, r.ram().unwrap_or(0.) / 100., t, 17, "overview-memory");
                }
            }
        }
        // ---- 磁盘、网络：窄条，两项读数一行，背后垫一层淡淡的一分钟曲线 ----
        for (j, view) in [View::Disk, View::Network].into_iter().enumerate() {
            let [x, y, w, h] = io_card(j);
            let color = view_color(view);
            let hover = self.overview_card_frame(c, overview_card(view), view, view.key(), color);
            let read = move |s: &Reading| if j == 0 { s.disk } else { s.network };
            let (labels, note, floor) = if j == 0 {
                ([crate::t!("performance_ui.read"), crate::t!("performance_ui.write")], r.disk_active.map(|a| crate::t!("performance_ui.active_a_0", a = a : {:.0})), 1e6)
            } else {
                (["↓", "↑"], r.link_speed.map(link), 64e3)
            };
            let max = self.throughput_scale(read, floor);
            let chart = c.clipped(x + 1., y + 1., w - 2., h - 2.);
            self.plot(&chart, move |s| sum2(read(s)), [x + 1., y + 18., w - 2., h - 19.], 60., max * 2., alpha(color, 0.35 + 0.3 * hover), 1., 0.12, false, false);
            c.circle(x + 12., y + 14., 2.4, color);
            c.centered_text(x + 19., y + 14., view.label(), 10., W::Regular, mix(MUTED, INK, hover), H::Left);
            if let Some(note) = note {
                c.centered_text(x + w - 10., y + 14., &note, 8.5, W::Regular, FAINT, H::Right);
            }
            let values = read(r);
            for k in 0..2 {
                let left = x + 11. + k as f32 * (w - 18.) / 2.;
                let tint = if k == 0 { color } else { secondary(color) };
                let lw = c.text(left, y + 36., labels[k], 9.5, W::Bold, tint, H::Left);
                c.text(left + lw + 5., y + 36., &speed(values[k]), 11., W::Bold, if values[k].is_some() { INK } else { FAINT }, H::Left);
            }
        }
        // ---- 程序：左右两栏，一栏看谁最占 CPU、一栏看谁最占内存，各自只有一个读数 ----
        self.programs_table(c, r);
    }
    /// 总览卡片的底板与交互：悬停时浮起、描上主色并在底边亮起一道光；点击进入对应详情。返回悬停程度。
    pub(super) fn overview_card_frame(&mut self, c: &Card, rect: [f32; 4], view: View, key: &str, color: Color32) -> f32 {
        let [x, y, w, h] = rect;
        let response = c.hit(x, y, w, h, ("performance-card", key)).on_hover_cursor(egui::CursorIcon::PointingHand);
        let (hover, press) = c.hover_t(&response);
        c.fill(x, y, w, h, 11., mix(SURFACE, RAISED, hover * 0.8));
        c.vgrad(x, y, w, h, 11., alpha(color, 0.), alpha(color, 0.035 + 0.03 * hover));
        c.stroke(x + 0.5, y + 0.5, w - 1., h - 1., 10.5, 1., alpha(color, 0.12 + 0.45 * hover));
        if hover > 0. {
            c.glow(x + w / 2., y + h, w * 0.55, alpha(color, 0.18 * hover));
            c.seg((x + 14., y + h - 0.8), (x + w - 14., y + h - 0.8), 1.2, alpha(color, 0.7 * hover));
        }
        if press > 0. {
            c.fill(x, y, w, h, 11., Color32::from_white_alpha((press * 10.) as u8));
        }
        if response.clicked() {
            self.performance.view = Some(view);
        }
        hover
    }
    pub(super) fn performance_detail(&mut self, c: &Card, view: View, r: &Reading, t: f64) {
        let fade = self.performance_tabs(c, view);
        self.performance_back(c);
        let body = c.faded(fade);
        let color = view_color(view);
        body.seg((151., 92.), (151., BODY_BOTTOM), 0.8, GRID);
        match view {
            View::Cpu | View::Overview => self.performance_cpu(&body, r, color, t),
            View::Gpu => self.performance_gpu(&body, r, color, t),
            View::Memory => self.performance_memory(&body, r, color, t),
            View::Disk => self.performance_disk(&body, r, color, t),
            View::Network => self.performance_network(&body, r, color),
        }
    }
    /// 标题后的返回胶囊：回到总览。
    pub(super) fn performance_back(&mut self, c: &Card) {
        let [x, y, w, h] = BACK;
        let response = c.hit(x, y - 3., w, h + 6., "performance-back").on_hover_text(crate::t!("performance_ui.back_to_overview"));
        let (hover, _) = c.hover_t(&response);
        c.fill(x, y, w, h, h / 2., mix(Color32::from_rgb(30, 30, 33), RAISED, hover));
        let ink = mix(Color32::from_gray(150), INK, hover);
        let (cx, cy) = (x + w / 2. - 0.5, y + h / 2.);
        c.path(&[(cx + 2., cy - 4.), (cx - 2., cy), (cx + 2., cy + 4.)], 1.6, ink);
        if response.clicked() {
            self.performance.view = Some(View::Overview);
        }
    }
    /// 页签条：五个页签，每个带名称、读数和一分钟迷你曲线；选中底板随页签滑动。
    pub(super) fn performance_tabs(&mut self, c: &Card, view: View) -> f32 {
        let ctx = c.ui.ctx().clone();
        let current = View::DETAILS.iter().position(|v| *v == view).unwrap_or(0);
        let slide = ctx.animate_value_with_time(egui::Id::unique("performance-tab-slide"), current as f32, 0.22);
        let r = self.performance.latest.clone();
        let w = tab_w();
        let sx = LEFT + slide * (w + TAB_GAP);
        let accent = view_color(view);
        c.fill(sx, TAB_Y, w, TAB_H, 9., RAISED);
        c.stroke(sx + 0.5, TAB_Y + 0.5, w - 1., TAB_H - 1., 8.5, 1., alpha(accent, 0.5));
        // 选中页签只在自己底边亮一道线，不往下面的大环上漏光。
        c.seg((sx + 12., TAB_Y + TAB_H - 1.), (sx + w - 12., TAB_Y + TAB_H - 1.), 1.2, alpha(accent, 0.7));
        for (i, tab) in View::DETAILS.into_iter().enumerate() {
            let x = LEFT + i as f32 * (w + TAB_GAP);
            let color = view_color(tab);
            let response = c.hit(x, TAB_Y, w, TAB_H, ("performance-view", i));
            let (hover, _) = c.hover_t(&response);
            let on = (1. - (slide - i as f32).abs()).clamp(0., 1.);
            if on < 0.99 {
                c.fill(x, TAB_Y, w, TAB_H, 9., alpha(mix(SURFACE, RAISED, hover * 0.6), 1. - on));
            }
            c.circle(x + 9., TAB_Y + 11., 2.2, color);
            c.centered_text(x + 15., TAB_Y + 11., tab.label(), 9., W::Regular, mix(MUTED, INK, on), H::Left);
            let (value, max, series): (String, f32, Box<dyn Fn(&Reading) -> Option<f32>>) = match tab {
                View::Gpu => (percent(r.gpu), 100., Box::new(|s: &Reading| s.gpu)),
                View::Memory => (percent(r.ram()), 100., Box::new(|s: &Reading| s.ram())),
                View::Disk => (speed(sum2(r.disk)), self.throughput_scale(|s| [sum2(s.disk), None], 1e6), Box::new(|s: &Reading| sum2(s.disk))),
                View::Network => (speed(r.network[0]), self.throughput_scale(|s| s.network, 64e3), Box::new(|s: &Reading| s.network[0])),
                View::Cpu | View::Overview => (percent(r.cpu), 100., Box::new(|s: &Reading| s.cpu)),
            };
            let size = if value.ends_with("/s") { 10.5 } else { 12.5 };
            c.text(x + 8., TAB_Y + 29., &c.fit(&value, size, W::Bold, w - 12.), size, W::Bold, INK, H::Left);
            self.plot(c, series, [x + 7., TAB_Y + 33., w - 14., 7.], 60., max, alpha(color, 0.5 + 0.5 * on), 1., 0.3 * on, false, false);
            if response.clicked() && i != current {
                self.performance.view = Some(tab);
            }
        }
        let fade = 1. - (slide - current as f32).abs().min(1.);
        if c.live && fade < 1. {
            ctx.request_repaint();
        }
        0.15 + 0.85 * fade
    }
}
