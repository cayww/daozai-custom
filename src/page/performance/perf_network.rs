//! page/performance 的 network 相关方法。
use super::*;

impl App {
    pub(super) fn performance_network(&self, c: &Card, r: &Reading, color: Color32) {
        // 环是对数刻度的速度表（1 KB/s 到 1 GB/s），平常的几十 KB/s 也看得出起伏；中心直接写下载速度。
        let dial = r.network[0].map(|rate| (rate.max(1e3) / 1e3).log10() / 6. * 100.);
        let busy = r
            .link_speed
            .zip(r.network[0].into_iter().chain(r.network[1]).reduce(f32::max))
            .map(|(link, rate)| (rate * 800. / link as f32).min(100.));
        let (big, unit) = speed_parts(r.network[0]);
        self.hero(c, "network", dial, &big, &crate::t!("performance_ui.unit_download", unit = unit), color);
        self.hero_rows(c, [
            (crate::t!("performance.upload"), speed(r.network[1]), INK),
            (crate::t!("performance_ui.link"), r.link_speed.map_or_else(|| "—".into(), link), INK),
            (crate::t!("performance_ui.link_usage"), percent(busy), INK),
            (crate::t!("performance_ui.peak_1_min"), speed(self.peak(|s| s.network[0], 60.)), INK),
        ]);
        let max = self.throughput_scale(|s| s.network, 64e3);
        self.section(c, VIZ_Y - 7., crate::t!("performance_ui.download_upload"), &crate::t!("performance_ui.scale", arg0 = speed(Some(max))), FAINT);
        self.mirror(c, |s| s.network, max, color, VIZ_H);
        self.section(c, LIST_Y, crate::t!("performance_ui.since_adapter_started"), "", FAINT);
        let both = r.net_total.map(|t| t[0] + t[1]);
        for (i, (label, amount, tint)) in [(crate::t!("performance_ui.received"), r.net_total.map(|t| t[0]), color), (crate::t!("performance_ui.sent"), r.net_total.map(|t| t[1]), secondary(color)), (crate::t!("performance_ui.total_2"), both, FAINT)]
            .into_iter()
            .enumerate()
        {
            let base = LIST_Y + 20. + i as f32 * ROW;
            c.fill(COL_X, base - 8., 3., 9., 1.5, tint);
            c.text(COL_X + 9., base, label, 10., W::Regular, INK, H::Left);
            c.text(RIGHT, base, &amount.map_or_else(|| "—".into(), bytes), 10., W::Bold, INK, H::Right);
        }
    }
}
