//! page/performance 的 cpu 相关方法。
use super::*;

impl App {
    pub(super) fn performance_cpu(&self, c: &Card, r: &Reading, color: Color32, t: f64) {
        self.hero(c, "cpu", r.cpu, &percent(r.cpu), crate::t!("performance_ui.usage"), color);
        let user = r.cpu.zip(r.cpu_kernel).map(|(all, kernel)| (all - kernel).max(0.));
        let temperature_row = self.settings.performance_temperature
            .then(|| (crate::t!("performance_ui.temperature"), temperature(r.cpu_temp), temperature_color(r.cpu_temp)));
        self.hero_rows(c, temperature_row.into_iter().chain([
            (crate::t!("performance_ui.clock"), r.cpu_mhz.map_or_else(|| "—".into(), |m| format!("{:.2} GHz", m / 1000.)), INK),
            (crate::t!("performance_ui.user"), percent(user), INK),
            (crate::t!("performance_ui.kernel_2"), percent(r.cpu_kernel), INK),
            // 上游 v0.6.73：这一行换成封装功耗，一分钟峰值改由下面的小节标题承载。
            (crate::t!("performance_ui.package_power"), resident_value(Metric::CpuPower, r), INK),
        ]));
        let user_peak = self.peak(|s| s.cpu, 60.).map(|p| crate::t!("performance_ui.peak_p_0", p = p : {:.0})).unwrap_or_default();
        self.section(c, VIZ_Y - 7., crate::t!("performance_ui.last_minute"), &user_peak, FAINT);
        self.trend(c, |s| s.cpu, 100., color, [COL_X, VIZ_Y, COL_W, 56.]);
        // 逐核只是一条窄窄的参考，不抢主图。
        let busiest = r.cores.iter().copied().reduce(f32::max).map(|v| crate::t!("performance_ui.busiest_core_v_0", v = v : {:.0})).unwrap_or_default();
        let title = if r.cores.is_empty() { crate::t!("performance_ui.logical_cpus").to_string() } else { crate::t!("performance_ui.logical_cpus_2", arg0 = r.cores.len()) };
        self.section(c, 180., &title, &busiest, FAINT);
        self.core_bars(c, [COL_X, 186., COL_W, 26.], 32, Some(t));
        self.section(c, LIST_Y, crate::t!("performance_ui.top_apps_by_cpu"), "", FAINT);
        let offset = self.list_offset(c, View::Cpu, r.by_cpu.len());
        self.program_rows(c, LIST_Y, LIST_ROWS, &r.by_cpu, Some(offset), color, |p| (p.cpu, format!("{:.1}%", p.cpu)));
    }
}
