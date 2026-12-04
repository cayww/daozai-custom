//! page/performance 的 widgets 相关方法。
use super::*;

impl App {
    /// 列表滚过的行数，按名次一行一行地滑过去。各详情页各记各的动画，换页时不会从别的页的位置滑过来。
    pub(super) fn list_offset(&self, c: &Card, view: View, len: usize) -> f32 {
        let first = self.performance.list_first.min(len.saturating_sub(LIST_ROWS)) as f32;
        c.ui.ctx().animate_value_with_time(egui::Id::unique(("performance-list-offset", view.key())), first, 0.16)
    }
    /// 最近 `seconds` 秒内某项读数的峰值。
    pub(super) fn peak(&self, value: impl Fn(&Reading) -> Option<f32>, seconds: f32) -> Option<f32> {
        let now = Instant::now();
        self.performance
            .history
            .iter()
            .filter(|(at, _)| now.saturating_duration_since(*at).as_secs_f32() <= seconds)
            .filter_map(|(_, r)| value(r))
            .reduce(f32::max)
    }
    /// 把最近 `seconds` 秒的读数投到矩形里；采样断档超过 2.5 秒就断开成几段。
    /// `down` 时自上沿向下长（镜像图的下半）。
    pub(super) fn runs(&self, value: impl Fn(&Reading) -> Option<f32>, rect: [f32; 4], seconds: f32, max: f32, down: bool) -> Vec<Vec<(f32, f32)>> {
        let [x, y, w, h] = rect;
        let now = Instant::now();
        let mut runs: Vec<Vec<(f32, f32)>> = Vec::new();
        let mut last: Option<Instant> = None;
        for (at, sample) in &self.performance.history {
            let age = now.saturating_duration_since(*at).as_secs_f32();
            if age > seconds {
                continue;
            }
            let Some(v) = value(sample) else {
                last = None;
                continue;
            };
            let f = (v / max).clamp(0., 1.);
            let p = (x + w * (1. - age / seconds), if down { y + h * f } else { y + h * (1. - f) });
            match last.filter(|t| at.saturating_duration_since(*t).as_secs_f32() < 2.5) {
                Some(_) => runs.last_mut().unwrap().push(p),
                None => runs.push(vec![p]),
            }
            last = Some(*at);
        }
        runs
    }
    /// 没有上限的读数（网速、磁盘）按最近一分钟的峰值定刻度，并留下限，空闲时曲线贴底。
    pub(super) fn throughput_scale(&self, value: impl Fn(&Reading) -> [Option<f32>; 2], floor: f32) -> f32 {
        let a = self.peak(|r| value(r)[0], 60.).unwrap_or(0.);
        let b = self.peak(|r| value(r)[1], 60.).unwrap_or(0.);
        (a.max(b) * 1.15).max(floor)
    }
    /// 逐核：每个逻辑处理器一根柱。`rich` 时每根是一只小玻璃液位，否则是简洁的渐变柱（常驻用）。
    /// 核数太多时相邻的核合并成一根（取平均）。
    pub(super) fn core_bars(&self, c: &Card, rect: [f32; 4], max_cols: usize, rich: Option<f64>) {
        let [x, y, w, h] = rect;
        let loads = &self.performance.latest.cores;
        let group = loads.len().div_ceil(max_cols).max(1);
        let cols: Vec<f32> = if loads.is_empty() {
            vec![0.; 8]
        } else {
            loads.chunks(group).map(|g| g.iter().sum::<f32>() / g.len() as f32).collect()
        };
        let slot = w / cols.len() as f32;
        let bar = (slot * 0.62).max(1.5);
        let ctx = c.ui.ctx().clone();
        // 每根柱最近 10 秒的峰值，画成柱里的一道短横线，看得出刚才冲到过多高。
        let peaks: Vec<f32> = if rich.is_some() {
            let now = Instant::now();
            let mut peaks = vec![0f32; cols.len()];
            for (at, sample) in &self.performance.history {
                if now.saturating_duration_since(*at).as_secs_f32() > 10. || sample.cores.len() != loads.len() {
                    continue;
                }
                for (i, g) in sample.cores.chunks(group).enumerate().take(peaks.len()) {
                    peaks[i] = peaks[i].max(g.iter().sum::<f32>() / g.len() as f32);
                }
            }
            peaks
        } else {
            Vec::new()
        };
        for (i, load) in cols.iter().enumerate() {
            let bx = x + slot * i as f32 + (slot - bar) / 2.;
            match rich {
                Some(t) => {
                    let shown = if c.live { ctx.animate_value_with_time(egui::Id::unique(("performance-core", i)), *load, 0.4) } else { *load };
                    let color = if shown >= 85. { mix(CPU_COLOR, HOT, ((shown - 85.) / 15.).clamp(0., 1.)) } else { CPU_COLOR };
                    tank(c, [bx, y, bar, h], Some(shown), color, t, 11 + i as u32 * 7);
                    let peak = peaks.get(i).copied().unwrap_or(0.).max(shown);
                    if peak - shown > 3. && h > 12. {
                        let py = y + h - (h * peak / 100.).clamp(1.5, h - 1.5);
                        c.seg((bx + 1.2, py), (bx + bar - 1.2, py), 1.2, alpha(mix(color, Color32::WHITE, 0.5), 0.75));
                    }
                }
                None => {
                    let f = (load / 100.).clamp(0., 1.);
                    c.fill(bx, y, bar, h, bar / 2., Color32::from_rgb(30, 38, 40));
                    if f > 0.01 {
                        let lh = (h * f).max(bar);
                        c.vgrad(bx, y + h - lh, bar, lh, bar / 2., mix(CPU_COLOR, Color32::WHITE, 0.35), alpha(CPU_COLOR, 0.55));
                    }
                }
            }
        }
    }
    /// 左列大环：环表示占用，中心是数字和一行小字；数值变化时环平滑过渡。
    pub(super) fn hero(&self, c: &Card, key: &str, value: Option<f32>, big: &str, unit: &str, color: Color32) {
        let ctx = c.ui.ctx().clone();
        let shown = value.map(|v| if c.live { ctx.animate_value_with_time(egui::Id::unique(("performance-hero", key)), v, 0.45) } else { v });
        gauge(c, HERO_X, HERO_Y, HERO_R, 7., shown, color, true);
        let size = if big.chars().count() > 4 { 17. } else { 22. };
        c.centered_text(HERO_X, HERO_Y - 4., big, size, W::Bold, if value.is_some() { INK } else { FAINT }, H::Center);
        c.centered_text(HERO_X, HERO_Y + 15., unit, 9., W::Regular, MUTED, H::Center);
    }
    /// 右列小节标题：左侧名称，右侧补充说明。
    pub(super) fn section(&self, c: &Card, y: f32, title: &str, note: &str, note_color: Color32) {
        c.text(COL_X, y, title, 9., W::Semibold, MUTED, H::Left);
        if !note.is_empty() {
            c.text(RIGHT, y, &c.fit(note, 9., W::Regular, COL_W - c.text_w(title, 9., W::Semibold) - 12.), 9., W::Regular, note_color, H::Right);
        }
    }
    /// 程序排行：图标、名称、发光细条和数值；悬停的行有一层底色。还没有数据时显示一行灰字。
    #[allow(clippy::too_many_arguments)]
    /// `scroll` 为 `Some(滚过的行数)` 时整张列表都画出来、裁在 `limit` 行的窗口里，右边一条细滚动条；否则只画前 `limit` 名。
    pub(super) fn program_rows(&self, c: &Card, y: f32, limit: usize, programs: &[Process], scroll: Option<f32>, color: Color32, value: impl Fn(&Process) -> (f32, String)) {
        if programs.is_empty() {
            c.text(COL_X, y + 20., crate::t!("performance_ui.collecting_data"), 10., W::Regular, FAINT, H::Left);
            return;
        }
        let offset = scroll.unwrap_or(0.);
        let total = if scroll.is_some() { programs.len() } else { programs.len().min(limit) };
        let hovered = row_hover(c, y, limit, offset, total);
        let top = programs.first().map_or(1., |p| value(p).0.max(0.001));
        let outer = c;
        let window = c.clipped(COL_X - 6., y + 7., RIGHT - COL_X + 12., limit as f32 * ROW);
        let c = &window;
        for (i, program) in programs.iter().take(total).enumerate() {
            let base = y + 20. + (i as f32 - offset) * ROW;
            if base < y + 20. - ROW || base > y + 20. + limit as f32 * ROW {
                continue;
            }
            if hovered == Some(i) {
                c.fill(COL_X - 5., base - 13., COL_W + 10., 17., 5., RAISED);
            }
            let (amount, text) = value(program);
            let tint = mix(color, SURFACE, (i as f32 * 0.14).min(0.56));
            program_icon(c, COL_X, base - 10.5, 13., program, color);
            c.text(COL_X + 19., base, &c.fit(&program.name, 10., W::Regular, 94.), 10., W::Regular, INK, H::Left);
            let bar_x = COL_X + 118.;
            let len = (50. * amount / top).clamp(2., 50.);
            c.fill(bar_x, base - 5., 50., 3., 1.5, alpha(color, 0.12));
            c.fill(bar_x, base - 5.5, len, 4., 2., alpha(tint, 0.25));
            c.fill(bar_x, base - 5., len, 3., 1.5, tint);
            c.circle(bar_x + len - 1.5, base - 3.5, 1.4, mix(tint, Color32::WHITE, 0.5));
            c.text(RIGHT, base, &text, 10., W::Bold, INK, H::Right);
        }
        // 细滚动条：轨道是窗口的高度，滑块长度是可见行占全部的比例。
        if scroll.is_some() && total > limit {
            let (track_y, track_h) = (y + 9., limit as f32 * ROW - 4.);
            let thumb = (track_h * limit as f32 / total as f32).max(12.);
            let at = track_y + (track_h - thumb) * (offset / (total - limit) as f32).clamp(0., 1.);
            let k = if hovered.is_some() { 0.75 } else { 0.4 };
            outer.fill(RIGHT + 7., track_y, 2., track_h, 1., alpha(INK, 0.06));
            outer.fill(RIGHT + 7., at, 2., thumb, 1., alpha(color, k));
        }
    }
    /// 60 秒霓虹面积图，带 50% 参考线和「现在」光点。
    pub(super) fn trend(&self, c: &Card, value: impl Fn(&Reading) -> Option<f32>, max: f32, color: Color32, rect: [f32; 4]) {
        let [x, y, w, h] = rect;
        c.seg((x, y + h / 2.), (x + w, y + h / 2.), 0.6, GRID);
        c.seg((x, y + h), (x + w, y + h), 1., GRID);
        if let Some((x, y)) = self.plot(c, value, rect, 60., max, color, 1.5, 0.3, false, true) {
            c.glow(x, y, 9., alpha(color, 0.5));
            c.circle(x, y, 2.6, mix(color, Color32::WHITE, 0.3));
        }
    }
    /// 上下镜像图：上半是主读数（下载 / 读取），下半是次读数（上传 / 写入），共用一个刻度。
    pub(super) fn mirror(&self, c: &Card, value: impl Fn(&Reading) -> [Option<f32>; 2] + Copy, max: f32, color: Color32, height: f32) {
        let half = height / 2.;
        let mid = VIZ_Y + half;
        self.plot(c, move |s| value(s)[0], [COL_X, VIZ_Y, COL_W, half - 1.], 60., max, color, 1.3, 0.32, false, true);
        self.plot(c, move |s| value(s)[1], [COL_X, mid + 1., COL_W, half - 1.], 60., max, secondary(color), 1.1, 0.22, true, true);
        c.seg((COL_X, mid), (RIGHT, mid), 1., GRID);
    }
}
