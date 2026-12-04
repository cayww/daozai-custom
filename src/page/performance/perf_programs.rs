//! page/performance 的 programs 相关方法。
use super::*;

impl App {
    /// 总览底部的程序区：「CPU 最高」和「内存最多」并排，每栏前四名。
    /// 每行背后一条淡淡的液位条，长度是它占本栏第一名的比例；不需要排序，也不跳转。
    pub(super) fn programs_table(&self, c: &Card, r: &Reading) {
        let [x, y, w, h] = APP_CARD;
        c.fill(x, y, w, h, 11., SURFACE);
        c.stroke(x + 0.5, y + 0.5, w - 1., h - 1., 10.5, 1., alpha(INK, 0.06));
        let half = (w - 1.) / 2.;
        c.seg((x + half + 0.5, y + 12.), (x + half + 0.5, y + h - 12.), 0.8, GRID);
        let columns: [(&str, View, &[Process], Box<dyn Fn(&Process) -> (f32, String)>); 2] = [
            (crate::t!("performance_ui.top_cpu"), View::Cpu, &r.by_cpu, Box::new(|p: &Process| (p.cpu, format!("{:.1}%", p.cpu)))),
            (crate::t!("performance_ui.top_memory"), View::Memory, &r.by_memory, Box::new(|p: &Process| (p.memory as f32, bytes(p.memory)))),
        ];
        for (k, (title, view, list, value)) in columns.into_iter().enumerate() {
            let color = view_color(view);
            let left = x + k as f32 * (half + 1.) + 10.;
            let right = left + half - 20.;
            c.circle(left + 2.5, y + 13., 2.4, color);
            c.centered_text(left + 9., y + 13., title, 9., W::Regular, MUTED, H::Left);
            if list.is_empty() {
                c.text(left, y + 44., crate::t!("performance_ui.collecting_data"), 9.5, W::Regular, FAINT, H::Left);
                continue;
            }
            let top = value(&list[0]).0.max(0.001);
            for (i, program) in list.iter().take(4).enumerate() {
                let row_y = y + 24. + i as f32 * 21.;
                let (amount, text) = value(program);
                let share = (amount / top).clamp(0.04, 1.);
                // 液位条：从左边长出来，越靠后的名次越淡。
                let k = 1. - i as f32 * 0.16;
                let lw = (right - left + 6.) * share;
                c.fill(left - 3., row_y, lw, 18., 5., alpha(color, 0.12 * k));
                c.seg((left - 3. + lw - 0.7, row_y + 4.), (left - 3. + lw - 0.7, row_y + 14.), 1.2, alpha(mix(color, Color32::WHITE, 0.4), 0.8 * k));
                let base = row_y + 13.;
                program_icon(c, left, base - 10.5, 13., program, color);
                let tw = c.text_w(&text, 9.5, W::Bold);
                c.text(left + 18., base, &c.fit(&program.name, 9.5, W::Regular, right - left - 24. - tw), 9.5, W::Regular, INK, H::Left);
                c.text(right, base, &text, 9.5, W::Bold, INK, H::Right);
            }
        }
    }
}
