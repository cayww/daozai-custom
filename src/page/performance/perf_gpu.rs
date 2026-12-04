//! page/performance 的 gpu 相关方法。
use super::*;

impl App {
    pub(super) fn performance_gpu(&self, c: &Card, r: &Reading, color: Color32, t: f64) {
        self.hero(c, "gpu", r.gpu, &percent(r.gpu), crate::t!("performance_ui.usage"), color);
        let temperature_row = self.settings.performance_temperature
            .then(|| (crate::t!("performance_ui.temperature"), temperature(r.gpu_temp), temperature_color(r.gpu_temp)));
        let power_row = r.gpu_watts.map(|w| {
            use crate::performance::GpuPowerKind::*;
            let label = match r.gpu_power_kind {
                Some(Board) => crate::t!("performance_ui.board_power"),
                Some(Package) => crate::t!("performance_ui.gpu_package_power"),
                Some(Core) => crate::t!("performance_ui.graphics_core_power"),
                None => crate::t!("performance.gpu_power"),
            };
            (label, format!("{w:.1} W"), INK)
        });
        self.hero_rows(c, temperature_row.into_iter().chain(power_row).chain([
            (crate::t!("performance_ui.dedicated_gpu_memory"), r.video_memory.map_or_else(|| "—".into(), |(used, _)| bytes(used)), INK),
            (crate::t!("performance_ui.shared_gpu_memory"), r.shared_memory.map_or_else(|| "—".into(), |(used, _)| bytes(used)), INK),
            (crate::t!("performance_ui.peak_1_min"), percent(self.peak(|s| s.gpu, 60.)), INK),
        ]));
        let peak = self.peak(|s| s.gpu, 60.).map(|p| crate::t!("performance_ui.peak_p_0", p = p : {:.0})).unwrap_or_default();
        self.section(c, VIZ_Y - 7., crate::t!("performance_ui.last_minute"), &peak, FAINT);
        self.trend(c, |s| s.gpu, 100., color, [COL_X, VIZ_Y, COL_W, 56.]);
        // 引擎：3D、视频解码、视频编码、复制……各一行，同类取最忙的那个。
        let bar_x = COL_X + 50.;
        self.section(c, 180., crate::t!("performance_ui.engines"), "", FAINT);
        let engines: Vec<_> = r.gpu_engines.iter().take(4).collect();
        if engines.is_empty() {
            c.text(COL_X, 198., crate::t!("performance_ui.your_gpu_driver_provides_no_engine_data"), 9.5, W::Regular, FAINT, H::Left);
        }
        for (i, (label, load)) in engines.iter().enumerate() {
            let base = 198. + i as f32 * ROW;
            c.text(COL_X, base, label, 9.5, W::Regular, MUTED, H::Left);
            glass_bar(c, [bar_x, base - 10., RIGHT - 40. - bar_x, 12.], &[(load / 100., color)], None, load / 100., t, 41 + i as u32, &format!("gpu-engine-{label}"));
            c.text(RIGHT, base, &percent(Some(*load)), 9.5, W::Bold, INK, H::Right);
        }
        // 显存：专用（显卡自带）和共享（借用系统内存，核显主要用它）。
        let top = 198. + engines.len().max(1) as f32 * ROW + 8.;
        let name = if r.gpu_name.is_empty() { crate::t!("performance_ui.unknown_gpu_model") } else { &r.gpu_name };
        c.text(COL_X, top, &c.fit(name, 9., W::Semibold, COL_W - 40.), 9., W::Semibold, color, H::Left);
        c.text(RIGHT, top, crate::t!("performance_ui.gpu_memory"), 9., W::Regular, FAINT, H::Right);
        for (i, (label, memory)) in [(crate::t!("performance_ui.dedicated"), r.video_memory), (crate::t!("performance_ui.shared"), r.shared_memory)].into_iter().enumerate() {
            let base = top + 20. + i as f32 * ROW;
            c.text(COL_X, base, label, 9.5, W::Regular, MUTED, H::Left);
            glass_bar(c, [bar_x, base - 10., RIGHT - 78. - bar_x, 12.], &[(share(memory).unwrap_or(0.), color)], None, r.gpu.unwrap_or(0.) / 100., t, 5 + i as u32, ["vram", "shared-vram"][i]);
            c.text(RIGHT, base, &capacity(memory), 9.5, W::Bold, INK, H::Right);
        }
    }
}
