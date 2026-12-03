//! 设置页通用 UI 原语。
//!
//! 这些函数只依赖 egui / 主题色 / i18n，不依赖 `App`；
//! 从 6260 行的 `extras.rs` 搬出，降低设置页对 extras 的反向依赖。
use crate::page_registry::{
    BLUETOOTH_PAGE, CALENDAR_PAGE, FOCUS_PAGE, MAIL_PAGE, MUSIC_PAGE, PERFORMANCE_PAGE, QUOTA_PAGE,
    SHELF_PAGE, TODO_PAGE, WATER_PAGE, WEATHER_PAGE,
};
use crate::settings_theme::color as settings_color;
use eframe::egui::{self, Color32};

/// 不可用的设置行：开关置灰、点击无效。
/// 用于「本机没装对应组件」的情况（例如没有「手机连接」时的手机电量）。
pub(crate) fn setting_row_locked(ui: &mut egui::Ui, title: &str, description: &str, value: bool) {
    let ctx = &ui.ctx().clone();
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        let text_w = (ui.available_width() - SETTINGS_SWITCH_W - SETTINGS_ROW_GAP).max(120.0);
        ui.vertical(|ui| {
            ui.set_width(text_w);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add(
                egui::Label::new(egui::RichText::new(title).size(13.5).color(settings_color(
                    ctx,
                    Color32::from_gray(130),
                    Color32::from_gray(140),
                )))
                .wrap(),
            );
            if !description.is_empty() {
                ui.add(
                    egui::Label::new(egui::RichText::new(description).size(12.0).color(
                        settings_color(ctx, Color32::from_gray(118), Color32::from_gray(132)),
                    ))
                    .wrap(),
                );
            }
        });
        ui.add_space(
            (ui.available_width() - SETTINGS_SWITCH_W - ui.spacing().item_spacing.x).max(0.0),
        );
        let (rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 20.0), egui::Sense::hover());
        ui.painter().rect_filled(
            rect,
            10.0,
            settings_color(
                ctx,
                Color32::from_gray(58),
                Color32::from_rgb(226, 229, 234),
            ),
        );
        let x = if value {
            rect.right() - 10.0
        } else {
            rect.left() + 10.0
        };
        ui.painter().circle_filled(
            egui::pos2(x, rect.center().y + 0.5),
            7.5,
            Color32::from_black_alpha(20),
        );
        ui.painter().circle_filled(
            egui::pos2(x, rect.center().y),
            7.0,
            settings_color(ctx, Color32::from_gray(150), Color32::WHITE),
        );
    });
}

pub(crate) fn switch(ui: &mut egui::Ui, value: &mut bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(34.0, 20.0), egui::Sense::click());
    if response.clicked() {
        *value = !*value;
    }
    let fill = if *value {
        Color32::from_rgb(48, 184, 92)
    } else {
        settings_color(
            &ui.ctx().clone(),
            Color32::from_rgb(82, 82, 87),
            Color32::from_rgb(203, 207, 214),
        )
    };
    ui.painter().rect_filled(rect, 10.0, fill);
    let x = if *value {
        rect.right() - 10.0
    } else {
        rect.left() + 10.0
    };
    ui.painter().circle_filled(
        egui::pos2(x, rect.center().y + 0.5),
        7.5,
        Color32::from_black_alpha(35),
    );
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), 7.0, Color32::WHITE);
    response.clicked()
}

/// 设置页版式常量。
pub(crate) const SETTINGS_LABEL_W: f32 = 80.0;

pub(crate) const SETTINGS_SWITCH_W: f32 = 34.0;

const SETTINGS_ROW_GAP: f32 = 16.0;

pub(crate) fn setting_row_text(ui:&mut egui::Ui,title:&str,description:&str,width:f32){
    let ctx=&ui.ctx().clone();
    ui.vertical(|ui|{
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y=2.0;
        ui.add(egui::Label::new(egui::RichText::new(title).size(13.0).color(settings_color(ctx,Color32::WHITE,Color32::from_rgb(30,34,41)))).wrap());
        if !description.is_empty(){ui.add(egui::Label::new(egui::RichText::new(description).size(11.5).color(settings_color(ctx,Color32::from_gray(185),Color32::from_gray(82)))).wrap());}
    });
}

pub(crate) const PAGE_VISIBILITY_ACTION_WIDTH: f32 = 92.0;

pub(crate) fn page_visibility_action(ui:&mut egui::Ui,on:bool,hidden:bool,can_disable:bool)->bool{
    let label=if hidden {crate::t!("extras.show")} else if on {crate::t!("extras.off_hide")} else {crate::t!("extras.hide")};
    let response=ui.add_enabled_ui(can_disable,|ui|{
        ui.add_sized([PAGE_VISIBILITY_ACTION_WIDTH,26.0],egui::Button::new(egui::RichText::new(label).size(12.0)).frame(false))
    }).inner.on_disabled_hover_text(crate::t!("extras.keep_at_least_one_page"));
    if response.clicked() {ui.ctx().request_repaint();}
    response.clicked()
}

/// 开关行：左侧标题 + 说明（宽度固定、自动换行），右侧开关，长说明也不会把开关挤出卡片。
/// [daozai-custom] 对齐上游：功能页关闭时禁用开关并显示「功能页已关闭」。
pub(crate) fn resident_setting_row(ui: &mut egui::Ui, title: &str, description: &str, module_on: bool, value: &mut bool) {
    ui.add_enabled_ui(module_on, |ui| {
        setting_row(ui, title, if module_on { description } else { crate::t!("extras.feature_page_is_off") }, value);
    });
}

pub(crate) fn setting_row(ui: &mut egui::Ui, title: &str, description: &str, value: &mut bool) {
    let ctx = &ui.ctx().clone();
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        let text_w = (ui.available_width() - SETTINGS_SWITCH_W - SETTINGS_ROW_GAP).max(120.0);
        ui.vertical(|ui| {
            ui.set_width(text_w);
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.add(
                egui::Label::new(egui::RichText::new(title).size(13.5).color(settings_color(
                    ctx,
                    Color32::from_rgb(238, 240, 244),
                    Color32::from_rgb(24, 27, 32),
                )))
                .wrap(),
            );
            if !description.is_empty() {
                ui.add(
                    egui::Label::new(egui::RichText::new(description).size(12.0).color(
                        settings_color(
                            ctx,
                            Color32::from_gray(158),
                            Color32::from_rgb(96, 101, 110),
                        ),
                    ))
                    .wrap(),
                );
            }
        });
        // add_space 之后还会再插入一次 item_spacing.x，这里一并扣掉，开关才不会每行往外挤一点。
        ui.add_space(
            (ui.available_width() - SETTINGS_SWITCH_W - ui.spacing().item_spacing.x).max(0.0),
        );
        switch(ui, value);
    });
    ui.add_space(2.0);
}

/// 设置页统一的分段选择器（灰色底框 + 选中块）。返回值为是否发生了切换。
pub(crate) fn settings_segmented<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, &str)],
    item_w: f32,
) -> bool {
    let ctx = &ui.ctx().clone();
    let mut changed = false;
    egui::Frame::new()
        .fill(settings_color(
            ctx,
            Color32::from_rgb(28, 28, 30),
            Color32::from_rgb(230, 233, 238),
        ))
        .corner_radius(8.0)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (option, label) in options {
                    let selected = *value == *option;
                    let text_color = if selected {
                        settings_color(ctx, Color32::WHITE, Color32::from_rgb(30, 34, 41))
                    } else {
                        settings_color(ctx, Color32::from_gray(200), Color32::from_gray(70))
                    };
                    // 用可见字形中心对齐控件：中英文混排时字形高度不同（上游 314dba2）。
                    let text = ui.painter().layout_no_wrap(
                        (*label).to_owned(), egui::FontId::proportional(12.0), text_color,
                    );
                    let button = egui::Button::new("")
                        .fill(if selected {
                            settings_color(ctx, Color32::from_rgb(72, 72, 76), Color32::WHITE)
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(6.0);
                    let width = item_w.max(text.size().x + 20.0);
                    let response = if selected {
                        egui::Frame::new()
                            .corner_radius(6.0)
                            .shadow(egui::Shadow {
                                offset: [0, 1], blur: 4, spread: 0,
                                color: Color32::from_black_alpha(if ui.visuals().dark_mode { 90 } else { 38 }),
                            })
                            .show(ui, |ui| ui.add_sized([width, 26.0], button)).inner
                    } else {
                        ui.add_sized([width, 26.0], button)
                    };
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, *label)
                    });
                    let center = response.rect.center();
                    let origin = egui::pos2(
                        center.x - text.size().x / 2.0,
                        center.y - text.mesh_bounds.center().y,
                    );
                    ui.painter().galley(origin, text, text_color);
                    if response.clicked() && !selected {
                        *value = *option;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// 选项行：标签列之后紧跟控件，同一卡片里所有控件左缘对齐成一条竖线。
pub(crate) fn settings_control_row_right(
    ui: &mut egui::Ui,
    title: &str,
    controls: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    settings_control_row(ui, title, SETTINGS_LABEL_W, |ui| {
        ui.horizontal(|ui| controls(ui)).response
    })
}

pub(crate) fn island_size_slider(ui: &mut egui::Ui, value: &mut u32) -> egui::Response {
    let id = ui.make_persistent_id("island-size-draft");
    let mut draft = ui.data(|d| d.get_temp::<u32>(id)).unwrap_or(*value);
    let response = ui.add(
        egui::Slider::new(
            &mut draft,
            crate::model::ISLAND_SIZE_MIN..=crate::model::ISLAND_SIZE_MAX,
        )
        .step_by(crate::model::ISLAND_SIZE_STEP as f64)
        .suffix("%"),
    );
    if ui.input(|i| i.pointer.primary_down()) {
        if response.changed() {
            ui.data_mut(|d| d.insert_temp(id, draft));
        }
    } else {
        *value = crate::model::island_size_value(draft);
        ui.data_mut(|d| d.remove::<u32>(id));
    }
    response
}

pub(crate) fn settings_hint(ui: &mut egui::Ui, text: &str) {
    let ctx = &ui.ctx().clone();
    ui.add(
        egui::Label::new(egui::RichText::new(text).size(12.0).color(settings_color(
            ctx,
            Color32::from_gray(148),
            Color32::from_rgb(100, 106, 115),
        )))
        .wrap(),
    );
}

pub(crate) fn settings_card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let ctx = &ui.ctx().clone();
    egui::Frame::new()
        .fill(settings_color(
            ctx,
            Color32::from_rgb(35, 35, 38),
            Color32::from_rgb(255, 255, 255),
        ))
        .stroke(egui::Stroke::new(
            1.0_f32,
            settings_color(
                ctx,
                Color32::from_rgb(56, 57, 62),
                Color32::from_rgb(228, 231, 236),
            ),
        ))
        .corner_radius(12.0)
        .inner_margin(egui::Margin::symmetric(16, 13))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            // 卡内分隔线压淡：8px 行距已经够分隔，硬线太密会让卡片显得碎。
            ui.style_mut().visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(
                1.0_f32,
                settings_color(
                    ctx,
                    Color32::from_rgb(48, 49, 54),
                    Color32::from_rgb(238, 240, 244),
                ),
            );
            add(ui);
        });
}

pub(crate) fn settings_label(ui: &mut egui::Ui, text: &str) {
    let ctx = &ui.ctx().clone();
    ui.add_space(13.0);
    // 分组标题：左侧补一条 3px accent 竖条当视觉锚点（不影响布局结构）。
    let response = ui.label(egui::RichText::new(text).size(12.0).color(settings_color(
        ctx,
        Color32::from_gray(168),
        Color32::from_rgb(88, 94, 104),
    )));
    let r = response.rect;
    let bar = egui::Rect::from_min_size(
        egui::pos2(r.left() - 10.0, r.top() + 1.5),
        egui::vec2(3.0, (r.height() - 3.0).max(8.0)),
    );
    ui.painter().rect_filled(
        bar,
        1.5,
        settings_color(
            ctx,
            Color32::from_rgb(96, 165, 250),
            Color32::from_rgb(37, 99, 235),
        ),
    );
    ui.add_space(4.0);
}

pub(crate) fn settings_control_row(
    ui: &mut egui::Ui,
    title: &str,
    label_width: f32,
    controls: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> egui::Response {
    ui.horizontal(|ui| {
        // 同一张卡片里的控件左缘对齐：标签列至少 SETTINGS_LABEL_W。
        let (label_rect, _) = ui.allocate_exact_size(
            egui::vec2(label_width.max(SETTINGS_LABEL_W), 30.0),
            egui::Sense::hover(),
        );
        let content = controls(ui);
        let color = ui.visuals().text_color();
        let text = ui.painter().layout_no_wrap(
            title.to_owned(), egui::TextStyle::Body.resolve(ui.style()), color,
        );
        ui.painter().galley(
            egui::pos2(label_rect.left(), content.rect.center().y - text.mesh_bounds.center().y),
            text, color,
        );
        content
    })
    .inner
}

pub(crate) fn setting_number<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    title: &str,
    value: &mut N,
    min: N,
    max: N,
    suffix: &str,
    speed: f64,
) -> bool {
    let mut changed = false;
    settings_control_row(ui, title, 80.0, |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(140.0, 30.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    changed = number_stepper(ui, value, min, max, suffix, N::from_f64(speed), 76.0);
                },
            );
        })
        .response
    });
    changed
}

pub(crate) fn number_stepper<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut N,
    min: N,
    max: N,
    suffix: &str,
    step: N,
    field_width: f32,
) -> bool {
    let ctx = &ui.ctx().clone();
    let mut changed = false;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.spacing_mut().button_padding = egui::vec2(4.0, 2.0);
        let button = |text| {
            egui::Button::new(egui::RichText::new(text).size(16.0).color(settings_color(
                ctx,
                Color32::WHITE,
                Color32::from_rgb(30, 34, 41),
            )))
            .fill(settings_color(
                ctx,
                Color32::from_rgb(48, 48, 51),
                Color32::from_rgb(229, 232, 238),
            ))
            .stroke(egui::Stroke::NONE)
            .corner_radius(13.0)
        };
        let decrease = ui
            .add_enabled(*value > min, button("−").min_size(egui::vec2(26.0, 26.0)))
            .on_hover_text("减少");
        if decrease.clicked() {
            *value = N::from_f64((value.to_f64() - step.to_f64()).max(min.to_f64()));
            changed = true;
        }
        let field = ui.add_sized(
            [field_width, 28.0],
            egui::DragValue::new(value)
                .range(min..=max)
                .speed(step.to_f64())
                .suffix(suffix)
                .fixed_decimals(if N::INTEGRAL { 0 } else { 2 }),
        );
        changed |= field.changed();
        if ui
            .add_enabled(*value < max, button("+").min_size(egui::vec2(26.0, 26.0)))
            .on_hover_text("增加")
            .clicked()
        {
            *value = N::from_f64((value.to_f64() + step.to_f64()).min(max.to_f64()));
            changed = true;
        }
    });
    changed
}

/// 时刻加减器（一天中的分钟数，15 分钟一档，跨午夜循环），中间可直接输入 12:30。
pub(crate) fn time_stepper(ui: &mut egui::Ui, value: &mut u32, id: &str) -> bool {
    let ctx = &ui.ctx().clone();
    let mut changed = false;
    ui.push_id(id, |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.spacing_mut().button_padding = egui::vec2(4.0, 2.0);
        let button = |text| {
            egui::Button::new(egui::RichText::new(text).size(16.0).color(settings_color(
                ctx,
                Color32::WHITE,
                Color32::from_rgb(30, 34, 41),
            )))
            .fill(settings_color(
                ctx,
                Color32::from_rgb(48, 48, 51),
                Color32::from_rgb(229, 232, 238),
            ))
            .stroke(egui::Stroke::NONE)
            .corner_radius(13.0)
        };
        if ui
            .add(button("−").min_size(egui::vec2(26.0, 26.0)))
            .on_hover_text("提前 15 分钟")
            .clicked()
        {
            *value = (*value + 1440 - 15) % 1440;
            changed = true;
        }
        let field = ui.add_sized(
            [56.0, 28.0],
            egui::DragValue::new(value)
                .range(0..=1439)
                .speed(1.0)
                .custom_formatter(|v, _| {
                    let m = v as u32;
                    format!("{:02}:{:02}", m / 60, m % 60)
                })
                .custom_parser(|t| {
                    let (h, m) = t.trim().split_once([':', '：'])?;
                    Some(
                        (h.parse::<u32>().ok()?.min(23) * 60 + m.parse::<u32>().ok()?.min(59))
                            as f64,
                    )
                }),
        );
        changed |= field.changed();
        if ui
            .add(button("+").min_size(egui::vec2(26.0, 26.0)))
            .on_hover_text("推后 15 分钟")
            .clicked()
        {
            *value = (*value + 15) % 1440;
            changed = true;
        }
    });
    changed
}

pub(crate) fn setting_choices(ui: &mut egui::Ui, title: &str, value: &mut u32, values: [u32; 3], unit: &str) {
    let labels = values.map(|v| format!("{v} {unit}"));
    let options: Vec<(u32, &str)> = values
        .iter()
        .zip(labels.iter())
        .map(|(v, l)| (*v, l.as_str()))
        .collect();
    settings_control_row_right(ui, title, |ui| {
        settings_segmented(ui, value, &options, 62.0);
    });
}

pub(crate) fn settings_separator(ui: &mut egui::Ui) {
    ui.separator();
}

pub(crate) fn settings_page_icon(page: usize) -> egui::ImageSource<'static> {
    use crate::page_registry::*;
    let (name, bytes): (&str, &'static [u8]) = match page {
        MUSIC_PAGE => (
            "music",
            include_bytes!("../assets/settings-icons/system/music.svg"),
        ),
        FOCUS_PAGE => (
            "focus",
            include_bytes!("../assets/settings-icons/system/focus.svg"),
        ),
        WATER_PAGE => (
            "health",
            include_bytes!("../assets/settings-icons/system/health.svg"),
        ),
        SHELF_PAGE => (
            "shelf",
            include_bytes!("../assets/settings-icons/system/shelf.svg"),
        ),
        TODO_PAGE => (
            "tasks",
            include_bytes!("../assets/settings-icons/system/tasks.svg"),
        ),
        MAIL_PAGE => (
            "mail",
            include_bytes!("../assets/settings-icons/system/mail.svg"),
        ),
        QUOTA_PAGE => (
            "quota",
            include_bytes!("../assets/settings-icons/system/quota.svg"),
        ),
        CALENDAR_PAGE => (
            "calendar",
            include_bytes!("../assets/settings-icons/system/calendar.svg"),
        ),
        // [daozai-custom] 对齐上游：这两页原来落到 `_` 分支被当成天气，页头大图标错了。
        PERFORMANCE_PAGE => (
            "performance",
            include_bytes!("../assets/settings-icons/system/performance.svg"),
        ),
        BLUETOOTH_PAGE => (
            "wireless",
            include_bytes!("../assets/device-icons/bluetooth-linear.svg"),
        ),
        _ => (
            "weather",
            include_bytes!("../assets/settings-icons/system/weather.svg"),
        ),
    };
    egui::ImageSource::Bytes {
        uri: format!("bytes://settings-header-{name}.svg").into(),
        bytes: bytes.into(),
    }
}

pub(crate) fn settings_state_chip(ui: &mut egui::Ui, on: bool) {
    let ctx = &ui.ctx().clone();
    let (text, fg, bg) = if on {
        (
            "已开启",
            settings_color(
                ctx,
                Color32::from_rgb(127, 214, 155),
                Color32::from_rgb(29, 122, 60),
            ),
            settings_color(
                ctx,
                Color32::from_rgb(28, 51, 36),
                Color32::from_rgb(227, 244, 232),
            ),
        )
    } else {
        (
            "已关闭",
            settings_color(ctx, Color32::from_gray(160), Color32::from_gray(105)),
            settings_color(
                ctx,
                Color32::from_rgb(44, 44, 48),
                Color32::from_rgb(232, 235, 240),
            ),
        )
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.into(), egui::FontId::proportional(11.5), fg);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(galley.size().x + 16.0, 20.0),
        egui::Sense::hover(),
    );
    ui.painter().rect_filled(rect, 10.0, bg);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, fg);
}

pub(crate) const TIME_RANGE_HOURS_W: f32 = (26.0 + 6.0 + 48.0 + 6.0 + 26.0) * 2.0 + 8.0 + 13.0 + 8.0;

pub(crate) const TIME_RANGE_CLOCK_W: f32 = (26.0 + 6.0 + 56.0 + 6.0 + 26.0) * 2.0 + 8.0 + 13.0 + 8.0;

pub(crate) fn settings_advanced(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    let ctx = &ui.ctx().clone();
    let state = egui::Id::unique(("settings-advanced", id));
    let mut open = ctx.data(|d| d.get_temp::<bool>(state)).unwrap_or(false);
    ui.add_space(2.0);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(
            rect.expand2(egui::vec2(6.0, 0.0)),
            7.0,
            settings_color(
                ctx,
                Color32::from_rgb(44, 44, 48),
                Color32::from_rgb(242, 244, 247),
            ),
        );
    }
    let fg = settings_color(ctx, Color32::from_gray(205), Color32::from_gray(60));
    ui.painter().text(
        egui::pos2(rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        "高级",
        egui::FontId::proportional(13.0),
        fg,
    );
    // 右侧箭头：收起朝右，展开朝下。
    let c = egui::pos2(rect.right() - 10.0, rect.center().y);
    let pts = if open {
        vec![
            c + egui::vec2(-4.5, -2.0),
            c + egui::vec2(0.0, 2.5),
            c + egui::vec2(4.5, -2.0),
        ]
    } else {
        vec![
            c + egui::vec2(-2.0, -4.5),
            c + egui::vec2(2.5, 0.0),
            c + egui::vec2(-2.0, 4.5),
        ]
    };
    ui.painter()
        .add(egui::Shape::line(pts, egui::Stroke::new(1.6, fg)));
    if response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        open = !open;
        ctx.data_mut(|d| d.insert_temp(state, open));
    }
    if open {
        ui.spacing_mut().item_spacing.y = 8.0;
        add(ui);
    }
}

pub(crate) fn settings_apply_style(ui: &mut egui::Ui) {
    let ctx = &ui.ctx().clone();
    // 分割线：浅色模式用很淡的灰，深色模式略亮于卡片，不再是系统默认的粗灰线。
    ui.visuals_mut().widgets.noninteractive.bg_stroke = egui::Stroke::new(
        1.0,
        settings_color(
            ctx,
            Color32::from_rgb(52, 52, 57),
            Color32::from_rgb(233, 235, 240),
        ),
    );
    ui.spacing_mut().item_spacing.y = ui.spacing().item_spacing.y.max(5.0);
    ui.spacing_mut().item_spacing = egui::vec2(8.0, 5.0);
    ui.spacing_mut().button_padding = egui::vec2(10.0, 6.0);
    ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
    ui.visuals_mut().override_text_color = Some(settings_color(
        ctx,
        Color32::WHITE,
        Color32::from_rgb(30, 34, 41),
    ));
    ui.visuals_mut().extreme_bg_color = settings_color(
        ctx,
        Color32::from_rgb(25, 25, 28),
        Color32::from_rgb(244, 246, 249),
    );
    ui.visuals_mut().widgets.inactive.bg_fill = settings_color(
        ctx,
        Color32::from_rgb(50, 50, 54),
        Color32::from_rgb(228, 231, 236),
    );
    ui.visuals_mut().widgets.hovered.bg_fill = settings_color(
        ctx,
        Color32::from_rgb(65, 65, 71),
        Color32::from_rgb(216, 222, 231),
    );
    // 统一按钮：高度 28、圆角 7、内边距 12×5，无描边；默认按钮也套用这套样式。
    ui.spacing_mut().button_padding = egui::vec2(12.0, 5.0);
    ui.spacing_mut().interact_size.y = 28.0;
    {
        let fill = settings_color(
            ctx,
            Color32::from_rgb(50, 50, 54),
            Color32::from_rgb(228, 231, 236),
        );
        let hover = settings_color(
            ctx,
            Color32::from_rgb(65, 65, 71),
            Color32::from_rgb(216, 222, 231),
        );
        let widgets = &mut ui.visuals_mut().widgets;
        for (w, f) in [
            (&mut widgets.inactive, fill),
            (&mut widgets.hovered, hover),
            (&mut widgets.active, hover),
        ] {
            w.corner_radius = egui::CornerRadius::same(7);
            w.weak_bg_fill = f;
            w.bg_stroke = egui::Stroke::NONE;
        }
    }
    ui.visuals_mut().selection.bg_fill = settings_color(
        ctx,
        Color32::from_rgb(45, 105, 165),
        Color32::from_rgb(209, 226, 248),
    );
}

pub(crate) fn settings_modal_frame(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::new()
        .fill(settings_color(
            ctx,
            Color32::from_rgb(36, 36, 40),
            Color32::WHITE,
        ))
        .corner_radius(14.0)
        .inner_margin(egui::Margin::same(20))
        .stroke(egui::Stroke::new(
            1.0,
            settings_color(
                ctx,
                Color32::from_rgb(58, 58, 64),
                Color32::from_rgb(222, 225, 231),
            ),
        ))
        .shadow(egui::Shadow {
            offset: [0, 8],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(90),
        })
}

pub(crate) fn settings_modal_title(ui: &mut egui::Ui, title: &str) -> bool {
    let ctx = &ui.ctx().clone();
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .size(16.0)
                .strong()
                .color(settings_color(
                    ctx,
                    Color32::WHITE,
                    Color32::from_rgb(30, 34, 41),
                )),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            close = ui
                .add(egui::Button::new(egui::RichText::new("×").size(18.0)).frame(false))
                .on_hover_text("关闭")
                .clicked();
        });
    });
    ui.add_space(4.0);
    settings_separator(ui);
    ui.add_space(6.0);
    close
}

pub(crate) fn settings_toggle_chip(ui: &mut egui::Ui, text: &str, on: bool) -> egui::Response {
    let ctx = &ui.ctx().clone();
    let label = text.to_string();
    let fg = if on {
        settings_color(
            ctx,
            Color32::from_rgb(127, 214, 155),
            Color32::from_rgb(29, 122, 60),
        )
    } else {
        settings_color(ctx, Color32::from_gray(185), Color32::from_gray(80))
    };
    let fill = if on {
        settings_color(
            ctx,
            Color32::from_rgb(28, 51, 36),
            Color32::from_rgb(227, 244, 232),
        )
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if on {
        egui::Stroke::NONE
    } else {
        egui::Stroke::new(
            1.0,
            settings_color(
                ctx,
                Color32::from_rgb(60, 60, 66),
                Color32::from_rgb(214, 218, 225),
            ),
        )
    };
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(12.0).color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(13.0)
            .min_size(egui::vec2(0.0, 26.0)),
    )
}
