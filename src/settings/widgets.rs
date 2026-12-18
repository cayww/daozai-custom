//! 设置页通用 UI 原语。
//!
//! 这些函数只依赖 egui / 主题色 / i18n，不依赖 `App`；
//! 从 6260 行的 `extras.rs` 搬出，降低设置页对 extras 的反向依赖。
use crate::settings_theme::color as settings_color;
use eframe::egui::{self, Color32};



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
///
/// 响应式排布（类似 CSS `repeat(auto-fit, minmax(单元宽, 1fr))`；egui 没有内置 auto-fit
/// 网格，社区通行做法就是按可用宽度自己算列数）：
/// - 选项少、一行放得下时：按各自自然宽度紧贴排成一行，外观与旧版一致；
/// - 放不下时：以「最宽选项的自然宽」为最小单元宽算出最多能放几列，格子等宽、
///   按从左到右流式排布——前面的行排满，只有最后一行可能不满；
/// - 每个选项先占好固定格子再用 `ui.put` 落位，选中态只多画一层阴影、不改格子尺寸，
///   切换任何选项都不会改变换行或格子宽度。
pub(crate) fn settings_segmented<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, &str)],
    item_w: f32,
) -> bool {
    let ctx = &ui.ctx().clone();
    let mut changed = false;
    const ROW_H: f32 = 28.0;
    const GAP: f32 = 2.0;
    const PAD: f32 = 3.0;
    let n = options.len();
    if n == 0 {
        return false;
    }
    let avail = (ui.available_width() - PAD * 2.0).max(40.0);

    // 量每个选项的自然宽度（只取文字宽度，颜色不影响宽度）。
    let probe = settings_color(ctx, Color32::WHITE, Color32::from_rgb(30, 34, 41));
    let natural: Vec<f32> = options.iter().map(|(_, label)| {
        let text = ui.painter().layout_no_wrap((*label).to_owned(), egui::FontId::proportional(12.0), probe);
        item_w.max(text.size().x + 20.0)
    }).collect();

    let single_w: f32 = natural.iter().sum::<f32>() + GAP * n.saturating_sub(1) as f32;
    let hug = single_w <= avail;
    let (cols, cell_w) = if hug {
        (n, 0.0)
    } else {
        let cell_min = natural.iter().cloned().fold(0.0_f32, f32::max);
        let cols = (((avail + GAP) / (cell_min + GAP)).floor() as usize).clamp(1, n);
        (cols, ((avail - GAP * cols.saturating_sub(1) as f32) / cols as f32).max(cell_min))
    };
    let rows = if hug { 1 } else { (n + cols - 1) / cols };
    let total_w = if hug { single_w } else { avail };
    let total_h = rows as f32 * ROW_H + rows.saturating_sub(1) as f32 * GAP;

    egui::Frame::new()
        .fill(settings_color(
            ctx,
            Color32::from_rgb(28, 28, 30),
            Color32::from_rgb(230, 233, 238),
        ))
        .corner_radius(8.0)
        .inner_margin(PAD)
        .show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(egui::vec2(total_w, total_h), egui::Sense::hover());
            for (idx, (option, label)) in options.iter().enumerate() {
                let (option, label) = (*option, *label);
                let r = idx / cols;
                let c = idx % cols;
                let (x, w) = if hug {
                    let x = area.left() + natural[..idx].iter().sum::<f32>() + GAP * idx as f32;
                    (x, natural[idx])
                } else {
                    (area.left() + c as f32 * (cell_w + GAP), cell_w)
                };
                let y = area.top() + r as f32 * (ROW_H + GAP);
                let rect = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, ROW_H));
                let selected = *value == option;
                let text_color = if selected {
                    settings_color(ctx, Color32::WHITE, Color32::from_rgb(30, 34, 41))
                } else {
                    settings_color(ctx, Color32::from_gray(200), Color32::from_gray(70))
                };
                // 选中态阴影画在按钮下层，纯绘制、不参与布局。
                if selected {
                    let shadow = egui::Shadow {
                        offset: [0, 1], blur: 4, spread: 0,
                        color: Color32::from_black_alpha(if ui.visuals().dark_mode { 90 } else { 38 }),
                    };
                    ui.painter().add(shadow.as_shape(rect, 6.0));
                }
                let button = egui::Button::new("")
                    .fill(if selected {
                        settings_color(ctx, Color32::from_rgb(72, 72, 76), Color32::WHITE)
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(egui::Stroke::NONE)
                    .corner_radius(6.0);
                let response = ui.put(rect, button);
                response.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, label)
                });
                // 用可见字形中心对齐控件：中英文混排时字形高度不同（上游 314dba2）。
                let text = ui.painter().layout_no_wrap((*label).to_owned(), egui::FontId::proportional(12.0), text_color);
                let origin = egui::pos2(
                    rect.center().x - text.size().x / 2.0,
                    rect.center().y - text.mesh_bounds.center().y,
                );
                ui.painter().galley(origin, text, text_color);
                if response.clicked() && !selected {
                    *value = option;
                    changed = true;
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Event, Pos2, Rect, Vec2};

    const SKINS: [(&str, &str); 10] = [
        ("classic", "经典"), ("cream", "奶油"), ("glass_light", "毛玻璃·浅"), ("glass", "毛玻璃·深"),
        ("fluid", "悬浮云"), ("liquid", "液态玻璃"), ("star_rain", "星雨"), ("glass_lens", "玻璃透镜"),
        ("deep_sea", "深海"), ("aurora", "极光"),
    ];

    fn render(ctx: &egui::Context, value: &mut &'static str, width: f32, events: Vec<Event>) -> Vec<egui::epaint::ClippedShape> {
        let raw = egui::RawInput {
            // CentralPanel 左右各留 8px，屏宽 = 目标可用宽 + 16。
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width + 16.0, 260.0))),
            events,
            ..Default::default()
        };
        ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 5.0);
                ui.spacing_mut().button_padding = egui::vec2(12.0, 5.0);
                ui.spacing_mut().interact_size.y = 28.0;
                let _ = settings_segmented(ui, value, &SKINS, 64.0);
            });
        }).shapes
    }

    fn text_shape(shapes: &[egui::epaint::ClippedShape], label: &str) -> (Rect, Rect) {
        let s = shapes.iter().find(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == label))
            .unwrap_or_else(|| panic!("缺少选项 {label}"));
        (s.shape.visual_bounding_rect(), s.clip_rect)
    }

    /// 分段控件里 10 个选项按钮的矩形（按 行, 列 排序）。
    fn button_rects(shapes: &[egui::epaint::ClippedShape]) -> Vec<Rect> {
        let mut rects: Vec<Rect> = shapes.iter().filter_map(|s| match &s.shape {
            // blur_width>0 是选中态的阴影形状（与按钮同尺寸），不是按钮本体。
            egui::Shape::Rect(r) if r.blur_width == 0.0 && (r.rect.height() - 28.0).abs() < 0.6 && r.rect.width() >= 20.0 => Some(r.rect),
            _ => None,
        }).collect();
        rects.sort_by(|a, b| a.top().partial_cmp(&b.top()).unwrap().then(a.left().partial_cmp(&b.left()).unwrap()));
        rects
    }

    #[test]
    fn skin_options_fit_all_items_with_a_responsive_grid() {
        for (width, expect_rows) in [(250.0f32, &[3usize, 3, 3, 1][..]), (300.0, &[4, 4, 2][..]), (520.0, &[7, 3][..])] {
            let ctx = egui::Context::default();
            let mut value = "classic";
            for _ in 0..3 { let _ = render(&ctx, &mut value, width, vec![]); }
            let shapes = render(&ctx, &mut value, width, vec![]);
            // 所有 10 个选项都完整可见：响应式排布不靠滚动藏选项。
            for (_, label) in SKINS {
                let (rect, clip) = text_shape(&shapes, label);
                assert!(clip.contains_rect(rect), "宽 {width} 时选项 {label} 应完整可见");
            }
            let rects = button_rects(&shapes);
            assert_eq!(rects.len(), SKINS.len(), "宽 {width} 时应渲染 10 个选项格子");
            let mut row_tops: Vec<f32> = Vec::new();
            for r in &rects {
                if row_tops.last().is_none_or(|y| (r.top() - y).abs() > 1.0) { row_tops.push(r.top()); }
            }
            assert_eq!(row_tops.len(), expect_rows.len(), "宽 {width} 时行数应自适应为 {} 行：{row_tops:?}", expect_rows.len());
            // 流式排布：前面的行排满，只有最后一行可能不满。
            let mut counts = vec![0usize; row_tops.len()];
            for r in &rects {
                let row = row_tops.iter().position(|y| (r.top() - y).abs() <= 1.0).unwrap();
                counts[row] += 1;
            }
            assert_eq!(counts, expect_rows, "宽 {width} 时各行数量应按列数流式排满前面的行");
            // 等宽格子：所有选项格子宽度一致（选中态不改尺寸）。
            let w0 = rects[0].width();
            assert!(rects.iter().all(|r| (r.width() - w0).abs() < 0.1), "宽 {width} 时格子应等宽（浮点累计误差 <0.1px）：{w0}");
            // 整组选项的横向跨度不超过可用宽度（可用宽 = 控件宽 - 左右内边距 6）。
            let min_left = rects.iter().map(|r| r.left()).fold(f32::INFINITY, f32::min);
            let max_right = rects.iter().map(|r| r.right()).fold(f32::NEG_INFINITY, f32::max);
            assert!(max_right - min_left <= width - 6.0 + 0.5, "宽 {width} 时选项越出可用区域：{}..{}", min_left, max_right);
        }
    }

    #[test]
    fn selection_change_does_not_move_any_option_and_clicks_work() {
        let ctx = egui::Context::default();
        let mut value = "classic";
        for _ in 0..3 { let _ = render(&ctx, &mut value, 340.0, vec![]); }
        let before = button_rects(&render(&ctx, &mut value, 340.0, vec![]));
        // 点击第二行第一个「液态玻璃」：选中的格子宽度/位置都不能变（旧版选中态包阴影 Frame 会改变换行）。
        let (rect, _) = text_shape(&render(&ctx, &mut value, 340.0, vec![]), "液态玻璃");
        let pos = rect.center();
        let _ = render(&ctx, &mut value, 340.0, vec![Event::PointerMoved(pos)]);
        let _ = render(&ctx, &mut value, 340.0, vec![Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }]);
        let _ = render(&ctx, &mut value, 340.0, vec![Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }]);
        assert_eq!(value, "liquid", "点击第二行第一个「液态玻璃」应切换选中");
        let after = button_rects(&render(&ctx, &mut value, 340.0, vec![]));
        assert_eq!(before.len(), after.len());
        for (a, b) in before.iter().zip(&after) {
            assert!((a.left() - b.left()).abs() < 0.01 && (a.top() - b.top()).abs() < 0.01 && (a.width() - b.width()).abs() < 0.01,
                "切换选中后选项位置/宽度不应变化：{a:?} -> {b:?}");
        }
        // 继续点末项「极光」也能切换。
        let (rect, _) = text_shape(&render(&ctx, &mut value, 340.0, vec![]), "极光");
        let pos = rect.center();
        let _ = render(&ctx, &mut value, 340.0, vec![Event::PointerMoved(pos)]);
        let _ = render(&ctx, &mut value, 340.0, vec![Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }]);
        let _ = render(&ctx, &mut value, 340.0, vec![Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }]);
        assert_eq!(value, "aurora", "点击末项「极光」应切换选中");
    }

    #[test]
    fn short_option_group_stays_on_one_hugging_row() {
        let ctx = egui::Context::default();
        let short: [(&str, &str); 3] = [("a", "定向"), ("b", "环绕"), ("c", "自动")];
        let mut value = "a";
        let raw = || egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(380.0, 160.0))), ..Default::default() };
        let mut shapes = Vec::new();
        for _ in 0..3 {
            shapes = ctx.run_ui(raw(), |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 5.0);
                    ui.spacing_mut().interact_size.y = 28.0;
                    ui.set_max_width(340.0);
                    let _ = settings_segmented(ui, &mut value, &short, 52.0);
                });
            }).shapes;
        }
        let rects = button_rects(&shapes);
        assert_eq!(rects.len(), 3);
        assert!(rects.iter().all(|r| (r.top() - rects[0].top()).abs() < 0.01), "短选项组应保持单行");
        let total: f32 = rects.iter().map(|r| r.width()).sum::<f32>() + 2.0 * 2.0;
        assert!(total < 300.0, "短选项组应紧贴内容宽度而不是铺满整行：{total}");
    }
}
