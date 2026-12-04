//! page/performance 的 disk 相关方法。
use super::*;

impl App {
    pub(super) fn performance_disk(&self, c: &Card, r: &Reading, color: Color32, t: f64) {
        self.hero(c, "disk", r.disk_active, &percent(r.disk_active), crate::t!("performance_ui.active_time"), color);
        self.hero_rows(c, [
            (crate::t!("performance_ui.read_2"), speed(r.disk[0]), INK),
            (crate::t!("performance_ui.write_2"), speed(r.disk[1]), INK),
            (crate::t!("performance_ui.total_2"), speed(sum2(r.disk)), INK),
            (crate::t!("performance_ui.peak_1_min"), speed(self.peak(|s| sum2(s.disk), 60.)), INK),
        ]);
        let max = self.throughput_scale(|s| s.disk, 1e6);
        self.section(c, VIZ_Y - 7., crate::t!("performance_ui.read_write"), &crate::t!("performance_ui.scale", arg0 = speed(Some(max))), FAINT);
        self.mirror(c, |s| s.disk, max, color, 56.);
        let more = r.volumes.len().saturating_sub(3);
        self.section(c, 180., crate::t!("performance_ui.local_volumes"), &if more > 0 { crate::t!("performance_ui.more_more_volumes", more = more) } else { String::new() }, FAINT);
        if r.volumes.is_empty() {
            c.text(COL_X, 198., crate::t!("performance_ui.collecting_data"), 10., W::Regular, FAINT, H::Left);
        }
        let energy = r.disk_active.unwrap_or(0.) / 100.;
        for (i, volume) in r.volumes.iter().take(3).enumerate() {
            let base = 198. + i as f32 * ROW;
            let used = volume.used as f32 / volume.total.max(1) as f32;
            let tint = if used >= 0.9 { HOT } else { color };
            c.text(COL_X, base, &format!("{}:", volume.letter), 10., W::Bold, INK, H::Left);
            glass_bar(c, [COL_X + 20., base - 11., 112., 14.], &[(used, tint)], None, energy, t, 23 + i as u32, &format!("volume-{}", volume.letter));
            c.text(RIGHT, base, &capacity(Some((volume.used, volume.total))), 10., W::Bold, INK, H::Right);
        }
        // 读写最多的程序：按进程的读写字节数（含文件、管道等全部读写），和任务管理器的「磁盘」列口径不完全一样。
        let list_y = 198. + r.volumes.len().clamp(1, 3) as f32 * ROW + 6.;
        let limit = (((BODY_BOTTOM - 10. - (list_y + 20.)) / ROW).floor() as usize + 1).min(5);
        self.section(c, list_y, crate::t!("performance_ui.top_apps_by_disk_i_o"), "", FAINT);
        self.program_rows(c, list_y, limit, &r.by_io, None, color, |p| (p.io, speed(Some(p.io))));
    }
}
