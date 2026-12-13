//! page/performance 的 bar 相关方法。
use super::*;

impl App {
    /// 常驻栏实际能显示的指标：勾了但本机采不到的（例如没有显卡功耗读数）自动隐藏，
    /// 免得留一格永远是「—」。
    pub(crate) fn live_performance_metrics(&self) -> u16 {
        self.performance.latest.available_resident_metrics(self.settings.performance_visible_metrics())
    }
    pub(crate) fn performance_on_bar(&self) -> bool {
        self.module_on(PERFORMANCE_PAGE) && self.settings.show_performance && !self.effective_minimal()
            && (self.settings.performance_bar != BarStyle::Custom || self.live_performance_metrics() != 0)
    }
    /// 岛内当前显示的页面：先看岛内的临时选择，没有就用设置里的。
    pub(super) fn performance_view(&self) -> View {
        self.performance.view.unwrap_or(self.settings.performance_view)
    }
    pub(crate) fn paint_performance_bar(&self, c: &Card, x: f32) {
        self.paint_performance_style(c, x, self.settings.performance_bar, &self.settings.performance_metric_order);
    }
    pub(super) fn paint_performance_style(&self, c: &Card, x: f32, style: BarStyle, order: &[Metric]) {
        let r = &self.performance.latest;
        match style {
            BarStyle::Custom => {
                let mask = if c.live { self.live_performance_metrics() } else { self.settings.performance_visible_metrics() };
                let mut left = x - style.width(mask, order) / 2.;
                for column in BarStyle::custom_columns(mask, order) {
                    let width = column.width();
                    let CustomColumn(first, second) = column;
                    if let Some(second) = second {
                        for (m, y) in [(first, 9.5), (second, 21.)] {
                            let label = m.rate_label().unwrap_or_else(|| resident_metric_label(m, r));
                            let value = resident_value(m, r);
                            let value_width = width - 9. - c.text_w(label, 8., W::Semibold);
                            let size = 9. * (value_width / c.text_w(&value, 9., W::Bold)).min(1.);
                            c.centered_text(left + 2., y, label, 8., W::Semibold, metric_color(m), H::Left);
                            c.centered_text(left + width - 4., y, &value, size, W::Bold, INK, H::Right);
                        }
                    } else {
                        let cx = left + width / 2.;
                        let value = resident_value(first, r);
                        let size = 12. * ((width - 8.) / c.text_w(&value, 12., W::Bold)).min(1.);
                        c.centered_text(cx, 8.5, resident_metric_label(first, r), 8., W::Semibold, metric_color(first), H::Center);
                        c.centered_text(cx, 20.5, &value, size, W::Bold, INK, H::Center);
                    }
                    left += width;
                }
            }
            BarStyle::Gauges | BarStyle::Dashboard => {
                let dashboard = style == BarStyle::Dashboard;
                let left_edge = x - style.width(self.settings.performance_visible_metrics(), order) / 2.;
                if dashboard {
                    self.plot(c, |s| s.cpu, [left_edge, 8., 26., 14.], 16., 100., CPU_COLOR, 1.4, 0.35, false, false);
                    for (j, rates) in Metric::RATE_PAIRS.into_iter().enumerate() {
                        let left = left_edge + 178. + j as f32 * BarStyle::RATE_WIDTH;
                        paint_rate_column(c, left, rates, r);
                    }
                }
                for i in 0..3 {
                    let left = left_edge + if dashboard { 30. } else { 1. } + i as f32 * 49.;
                    let value = metric(r, i);
                    gauge(c, left + 8., 15., 7., 2.2, value, COLORS[i], false);
                    c.centered_text(left + 8., 15., LETTERS[i], 7.5, W::Bold, COLORS[i], H::Center);
                    c.centered_text(left + 19., 15., &percent(value), 11., W::Bold, INK, H::Left);
                }
            }
            BarStyle::Cores => {
                let left = x - BarStyle::Cores.width(0, &[]) / 2.;
                c.centered_text(left + 2., 8.5, "CPU", 8., W::Semibold, CPU_COLOR, H::Left);
                c.centered_text(left + 2., 20.5, &percent(r.cpu), 12., W::Bold, INK, H::Left);
                self.core_bars(c, [left + 40., 6., 64., 18.], 16, None);
            }
            BarStyle::Pulse => {
                c.centered_text(x - 38., 8.5, "CPU", 8., W::Semibold, CPU_COLOR, H::Left);
                c.centered_text(x - 38., 20.5, &percent(r.cpu), 12., W::Bold, INK, H::Left);
                c.seg((x - 3., 22.5), (x + 37., 22.5), 1., GRID);
                if let Some(p) = self.plot(c, |s| s.cpu, [x - 3., 7., 40., 15.], 16., 100., CPU_COLOR, 1.5, 0.4, false, false) {
                    c.circle(p.0, p.1, 1.8, CPU_COLOR);
                }
            }
            BarStyle::Network => {
                for (i, (arrow, col)) in [("↓", NET), ("↑", secondary(NET))].into_iter().enumerate() {
                    let cy = 9.5 + i as f32 * 11.5;
                    c.centered_text(x - 40., cy, arrow, 11., W::Bold, col, H::Left);
                    c.centered_text(x + 40., cy, &speed(r.network[i]), 10.5, W::Bold, INK, H::Right);
                }
            }
        }
    }
    pub(crate) fn performance_bar(&mut self, c: &Card, x: f32) {
        self.paint_performance_bar(c, x);
        let width = self.settings.performance_bar.width(self.live_performance_metrics(), &self.settings.performance_metric_order);
        if crate::quota_ui::bar_tooltip(c.hit(x - width / 2., 0., width, 30., "performance-open"), crate::t!("performance_ui.open_performance").into())
            .clicked()
        {
            // 点常驻指标是重新打开：从设置里的起始页开始。
            self.performance.view = None;
            self.show_page(PERFORMANCE_PAGE);
        }
    }
    pub(crate) fn side_performance(&mut self, c: &Card, x: f32, y: f32, height: f32) {
        // 和横条用同一套元素：带字母的小圆环、CPU 标签加读数、负载曲线、彩色箭头加白色读数，只是竖着排。
        let r = self.performance.latest.clone();
        let top = y - height / 2.;
        // 一只小圆环：环里是 C / G / M，下面是百分比。
        let ring = |c: &Card, cy: f32, i: usize| {
            let value = metric(&r, i);
            gauge(c, x, cy, 7., 2.2, value, COLORS[i], false);
            c.centered_text(x, cy, LETTERS[i], 7.5, W::Bold, COLORS[i], H::Center);
            c.centered_text(x, cy + 14., &percent(value), 9., W::Bold, INK, H::Center);
        };
        // 两行读数：左边彩色标签，右边白色数值，数值放不下时缩小字号。
        let pair = |c: &Card, cy: f32, rates: [Metric; 2]| {
            for (i, m) in rates.into_iter().enumerate() {
                let row = cy + i as f32 * 11.;
                let value = resident_value(m, &r).replace("B/s", "").replace(' ', "");
                let size = 8.5 * (22. / c.text_w(&value, 8.5, W::Bold)).min(1.);
                c.centered_text(x - 15., row, m.rate_label().unwrap(), 7.5, W::Bold, metric_color(m), H::Left);
                c.centered_text(x + 16., row, &value, size, W::Bold, INK, H::Right);
            }
        };
        let cpu_label = |c: &Card, top: f32| {
            c.centered_text(x, top + 6., "CPU", 7.5, W::Semibold, CPU_COLOR, H::Center);
            c.centered_text(x, top + 17., &percent(r.cpu), 10., W::Bold, INK, H::Center);
        };
        match self.settings.performance_bar {
            BarStyle::Custom => {
                let mask = self.live_performance_metrics();
                let mut top = top;
                for CustomColumn(first, second) in BarStyle::custom_side_rows(mask, &self.settings.performance_metric_order) {
                    if let Some(second) = second {
                        pair(c, top + 6., [first, second]);
                    } else {
                        let value = resident_value(first, &r).replace(' ', "");
                        let size = 10. * (30. / c.text_w(&value, 10., W::Bold)).min(1.);
                        c.centered_text(x, top + 6., resident_metric_label(first, &r), 7.5, W::Semibold, metric_color(first), H::Center);
                        c.centered_text(x, top + 16., &value, size, W::Bold, INK, H::Center);
                    }
                    top += 23.;
                }
            }
            BarStyle::Gauges => {
                for i in 0..3 {
                    ring(c, top + 9. + i as f32 * 30., i);
                }
            }
            BarStyle::Dashboard => {
                self.plot(c, |s| s.cpu, [x - 14., top + 3., 28., 12.], 16., 100., CPU_COLOR, 1.4, 0.35, false, false);
                c.seg((x - 12., top + 19.), (x + 12., top + 19.), 1., GRID);
                for i in 0..3 {
                    ring(c, top + 31. + i as f32 * 30., i);
                }
                c.seg((x - 12., top + 112.), (x + 12., top + 112.), 1., GRID);
                pair(c, top + 120., Metric::RATE_PAIRS[0]);
                pair(c, top + 145., Metric::RATE_PAIRS[1]);
            }
            BarStyle::Cores => {
                cpu_label(c, top);
                self.core_bars(c, [x - 13., top + 27., 26., 16.], 6, None);
            }
            BarStyle::Pulse => {
                cpu_label(c, top);
                c.seg((x - 14., top + 43.), (x + 14., top + 43.), 1., GRID);
                if let Some(p) = self.plot(c, |s| s.cpu, [x - 14., top + 27., 28., 15.], 16., 100., CPU_COLOR, 1.5, 0.4, false, false) {
                    c.circle(p.0, p.1, 1.8, CPU_COLOR);
                }
            }
            BarStyle::Network => pair(c, top + 11., Metric::RATE_PAIRS[0]),
        }
        if crate::quota_ui::bar_tooltip(c.hit(x - 16., y - height / 2., 32., height, "side-performance"), crate::t!("performance_ui.open_performance").into())
            .clicked()
        {
            // 点常驻指标是重新打开：从设置里的起始页开始。
            self.performance.view = None;
            self.show_page(PERFORMANCE_PAGE);
        }
    }
    pub(super) fn performance_metric_settings(&mut self, ui: &mut egui::Ui) -> Vec<Metric> {
        const GAP: f32 = 6.;
        const CHIP_HEIGHT: f32 = 28.;
        let mut order: Vec<_> = Metric::ordered(&self.settings.performance_metric_order).collect();
        let width = ui.available_width();
        let columns = (((width + GAP) / (84. + GAP)) as usize).clamp(1, 5);
        let rows = order.len().div_ceil(columns);
        let size = egui::vec2((width + GAP) / columns as f32 - GAP, CHIP_HEIGHT);
        let stride = size + egui::vec2(GAP, GAP);
        let (grid, _) = ui.allocate_exact_size(egui::vec2(width, stride.y * rows as f32 - GAP), egui::Sense::hover());
        let slot = |index: usize| {
            let offset = egui::vec2((index % columns) as f32 * stride.x, (index / columns) as f32 * stride.y);
            egui::Rect::from_min_size(grid.min + offset, size)
        };
        let ctx = ui.ctx().clone();
        let released = ctx.drag_stopped_id().filter(|_| ui.input(|i| {
            i.pointer.button_released(egui::PointerButton::Primary) && !i.key_pressed(egui::Key::Escape)
        }));
        let dragged = ctx.dragged_id().filter(|_| ui.input(|i| i.pointer.primary_down()));
        let monitor_temperature = self.settings.performance_temperature;
        let available = |m: Metric| monitor_temperature || m.bit() & Metric::TEMPERATURE_MASK == 0;
        let source = order.iter().position(|&m| available(m) && Some(metric_chip_id(m)) == dragged.or(released));
        let mut floating = None;
        if let (Some(from), Some(pointer)) = (source.filter(|_| ui.is_enabled()), ctx.pointer_interact_pos()) {
            let metric = order[from];
            if grid.expand(GAP / 2.).intersect(ui.clip_rect()).contains(pointer) {
                let delta = pointer - grid.min + egui::vec2(GAP / 2., GAP / 2.);
                let col = ((delta.x / stride.x) as usize).min(columns - 1);
                let to = ((delta.y / stride.y) as usize * columns + col).min(order.len() - 1);
                order.remove(from);
                order.insert(to, metric);
                if released.is_some() && from != to {
                    self.settings.performance_metric_order.clone_from(&order);
                    ctx.request_repaint_of(egui::ViewportId::ROOT);
                }
            }
            if dragged.is_some() {
                let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(pointer);
                floating = Some((metric, slot(from).translate(pointer - origin)));
            }
        }
        let drag_edge = crate::settings_theme::color(&ctx, Color32::from_rgb(92, 160, 240), Color32::from_rgb(62, 132, 230));
        let mut unavailable = ui.painter().clone();
        unavailable.multiply_opacity(0.48);
        for (index, &metric) in order.iter().enumerate() {
            let rect = slot(index);
            let enabled = available(metric);
            let response = if enabled {
                ui.interact(rect, metric_chip_id(metric), egui::Sense::click_and_drag())
                    .on_hover_cursor(egui::CursorIcon::Grab)
            } else {
                ui.interact(rect, metric_chip_id(metric), egui::Sense::hover()).on_hover_text(crate::t!("performance_ui.enable_temperature_monitoring_first"))
            };
            if response.clicked() {
                self.settings.performance_metrics ^= metric.bit();
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
            let on = self.settings.performance_metrics & metric.bit() != 0;
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled() && enabled, on, metric.label()));
            if let Some((_, ghost)) = floating.filter(|(m, _)| *m == metric) {
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                ui.painter().rect_filled(rect, 14., alpha(drag_edge, 0.16));
                ui.painter().rect_stroke(rect, 14., egui::Stroke::new(1.5, drag_edge), egui::StrokeKind::Inside);
                let layer = egui::LayerId::new(egui::Order::Tooltip, metric_chip_id(metric));
                let painter = ctx.layer_painter(layer);
                paint_metric_chip(&painter, ui.visuals().dark_mode, ghost, metric, on, true);
                painter.rect_stroke(ghost, 14., egui::Stroke::new(1.5, drag_edge), egui::StrokeKind::Inside);
            } else {
                let painter = if enabled { ui.painter() } else { &unavailable };
                paint_metric_chip(painter, ui.visuals().dark_mode, rect, metric, on, enabled && response.hovered());
            }
        }
        let hint = if self.settings.performance_visible_metrics() == 0 {
            crate::t!("performance_ui.select_the_metrics_to_show_on_the_island")
        } else {
            crate::t!("performance_ui.drag_to_reorder_the_preview_shows_the_selected_m")
        };
        let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let reordered = order.as_slice() != Metric::ALL.as_slice();
            if ui.add_enabled(reordered, egui::Button::new(crate::t!("performance_ui.restore_default_order")).small()).clicked() {
                self.settings.performance_metric_order.clear();
                order.clear();
                order.extend(Metric::ALL);
                ctx.request_repaint();
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                crate::extras::settings_hint(ui, hint);
            });
        });
        order
    }
    pub(crate) fn performance_settings(&mut self, ui: &mut egui::Ui) {
        use crate::extras::{setting_row, settings_card, settings_label, settings_segmented};
        use crate::settings_theme::color as theme_color;
        let ctx = ui.ctx().clone();
        settings_card(ui, |ui| {
            let before = self.settings.performance_temperature;
            #[cfg(windows)]
            let native_available = crate::performance::NATIVE_CPU_AVAILABLE;
            #[cfg(not(windows))]
            let native_available = false;
            let hint = if native_available {
                crate::tr!("CPU 封装温度可通过 PawnIO 采集，也可读取已运行的 Core Temp。显卡温度取决于驱动支持。", "CPU package temperature is available through PawnIO or a running Core Temp instance. GPU temperature depends on driver support.")
            } else {
                crate::t!("performance_ui.cpu_temperature_comes_from_the_hottest_core_repo")
            };
            setting_row(ui, crate::t!("performance_ui.temperature_monitoring"), hint, &mut self.settings.performance_temperature);
            #[cfg(windows)]
            if native_available {
                let sampling = self.performance.latest.native_sensor_active || self.performance.latest.cpu_package_temp;
                let power_requested = self.settings.performance_metrics & crate::performance::Metric::POWER_MASK != 0;
                let label = if power_requested {
                    crate::tr!("启动 CPU 自采集与功耗", "Start native CPU and power monitoring")
                } else {
                    crate::tr!("启动 CPU 自采集", "Start native CPU monitoring")
                };
                let can_start = (self.settings.performance_temperature || power_requested) && !sampling;
                if ui.add_enabled(can_start, egui::Button::new(label)).clicked() {
                    if let Err(message) = crate::performance::start_cpu_probe() {
                        self.say(message);
                    }
                }
            }
            if before != self.settings.performance_temperature {
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
        });
        settings_label(ui, crate::t!("performance_ui.persistent_display"));
        settings_card(ui, |ui| {
            setting_row(ui, crate::t!("performance_ui.show_on_the_island"), crate::t!("performance_ui.click_a_metric_to_open_performance"), &mut self.settings.show_performance);
            ui.separator();
            ui.add_enabled_ui(self.settings.show_performance, |ui| {
                ui.spacing_mut().item_spacing.y = 6.;
                for style in BarStyle::ALL {
                    let selected = self.settings.performance_bar == style;
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 46.), egui::Sense::click());
                    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                    let fill = if selected {
                        theme_color(&ctx, Color32::from_rgb(46, 52, 62), Color32::from_rgb(232, 241, 252))
                    } else if response.hovered() {
                        theme_color(&ctx, Color32::from_rgb(44, 44, 48), Color32::from_rgb(242, 244, 247))
                    } else {
                        theme_color(&ctx, Color32::from_rgb(29, 29, 32), Color32::from_rgb(246, 247, 249))
                    };
                    ui.painter().rect_filled(rect, 9., fill);
                    if selected {
                        ui.painter().rect_stroke(
                            rect,
                            9.,
                            egui::Stroke::new(1.2, theme_color(&ctx, Color32::from_rgb(92, 160, 240), Color32::from_rgb(62, 132, 230))),
                            egui::StrokeKind::Inside,
                        );
                    }
                    let ink = theme_color(&ctx, Color32::WHITE, Color32::from_rgb(30, 34, 41));
                    let weak = theme_color(&ctx, Color32::from_gray(160), Color32::from_gray(96));
                    ui.painter().text(rect.left_top() + egui::vec2(12., 15.), egui::Align2::LEFT_CENTER, style.label(), egui::FontId::proportional(13.), ink);
                    ui.painter().text(rect.left_top() + egui::vec2(12., 32.), egui::Align2::LEFT_CENTER, style.summary(), egui::FontId::proportional(11.), weak);
                    let preview = egui::Rect::from_min_max(egui::pos2(rect.left() + 128., rect.top() + 6.), egui::pos2(rect.right() - 10., rect.bottom() - 6.));
                    if response.clicked() && !selected {
                        self.settings.performance_bar = style;
                    }
                    let order = (style == BarStyle::Custom && self.settings.performance_bar == BarStyle::Custom)
                        .then(|| self.performance_metric_settings(ui));
                    if preview.width() > 40. {
                        self.performance_style_preview(ui, style, preview, order.as_deref().unwrap_or(&self.settings.performance_metric_order));
                    }
                }
                let hint = match self.settings.performance_bar {
                    BarStyle::Custom => "",
                    BarStyle::Gauges => crate::t!("performance_ui.shows_cpu_gpu_and_memory_usage"),
                    BarStyle::Cores => crate::t!("performance_ui.shows_cpu_load_by_logical_processor_systems_with"),
                    BarStyle::Pulse => crate::t!("performance_ui.shows_cpu_usage_and_the_last_16_seconds_of_load"),
                    BarStyle::Dashboard => crate::t!("performance_ui.shows_load_history_usage_network_speed_and_disk"),
                    BarStyle::Network => crate::t!("performance_ui.shows_download_and_upload_speeds_for_the_physica"),
                };
                if !hint.is_empty() {
                    crate::extras::settings_hint(ui, hint);
                }
            });
        });
        settings_label(ui, crate::t!("performance_ui.expanded_page"));
        settings_card(ui, |ui| {
            let item_width = if crate::locale::is_english() { 56. } else { 44. };
            settings_segmented(ui, &mut self.settings.performance_view, &View::ALL.map(|v| (v, v.label())), item_width);
            crate::extras::settings_hint(ui, crate::t!("performance_ui.choose_the_page_to_open_first_click_a_card_for_d"));
            crate::extras::settings_hint(ui, crate::t!("performance_ui.app_rankings_and_volume_capacities_update_while"));
        });
    }
}
