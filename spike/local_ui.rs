#[cfg(windows)]
use super::market_state::{MarketStatus, MarketView};
use super::*;
use crate::{
    extras::{
        page_visibility_action, settings_apply_style, settings_card, settings_control_row,
        settings_hint, settings_label, PAGE_VISIBILITY_ACTION_WIDTH, SETTINGS_SWITCH_W,
    },
    paint::{self, Card, H},
    settings_theme::color,
    theme::{self, W},
};
use eframe::egui::{self, Color32};
#[cfg(windows)]
use std::sync::Arc;

#[cfg(windows)]
#[path = "market_browse_model.rs"]
mod market_browse_model;
#[cfg(windows)]
#[path = "market_browse_ui.rs"]
mod market_browse_ui;
#[cfg(windows)]
#[path = "plugin_author_ui.rs"]
mod plugin_author_ui;
#[cfg(windows)]
#[path = "plugin_guide_ui.rs"]
mod plugin_guide_ui;
#[path = "plugin_feedback_ui.rs"]
mod plugin_feedback_ui;
use plugin_feedback_ui::{plugin_feedback, request_plugin_feedback};
#[path = "script_settings_ui.rs"]
mod script_settings_ui;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SettingsNavigation {
    Tab(usize),
    Plugin(String),
    OpenStatus(String),
}

const COVERS: &str = "settings-plugin-covers";
type CoverCache = std::collections::VecDeque<(egui::Id, Option<egui::TextureHandle>)>;

#[cfg(windows)]
#[derive(Clone)]
struct SourceDialog {
    plugin: String,
    url: String,
    network: Option<source_https::Network>,
    secrets: BTreeMap<String, SecretInput>,
    error: String,
    result: Option<&'static str>,
}

#[cfg(windows)]
#[derive(Clone, Default)]
struct SecretInput {
    value: String,
    stored: bool,
    clear: bool,
}

#[cfg(windows)]
impl SourceDialog {
    fn load_secrets(&mut self, authorized: bool) {
        self.secrets.clear();
        for (slot, _) in self.network.iter().flat_map(source_https::Network::credential_slots) {
            let mut input = SecretInput::default();
            if authorized {
                match source_https::load_secret(&source_https::secret_key(&self.plugin, slot)) {
                    Ok(value) => input.stored = value.is_some(),
                    Err(error) => self.error = error.to_string(),
                }
            }
            self.secrets.insert(slot.to_owned(), input);
        }
    }

    fn changes(&self) -> source_secrets::Changes {
        self.secrets.iter().filter_map(|(slot, input)| {
            if input.clear {
                Some((slot.clone(), None))
            } else if !input.value.is_empty() {
                Some((slot.clone(), Some(input.value.clone())))
            } else {
                None
            }
        }).collect()
    }
}

#[cfg(windows)]
fn source_destination(ui: &mut egui::Ui, source: &source_https::NetworkSource) {
    let host = url::Url::parse(&source.url).ok().and_then(|url| url.host_str().map(str::to_owned));
    let target = format!("{} · {}", host.as_deref().unwrap_or(&source.url), source.key);
    ui.add(egui::Label::new(target).truncate()).on_hover_text(&source.url);
    for (header, value) in &source.headers {
        let text = format!("{header}: {value}");
        ui.add(egui::Label::new(&text).truncate()).on_hover_text(&text);
    }
}

#[cfg(windows)]
fn source_credentials_ui(ui: &mut egui::Ui, network: &source_https::Network, dialog: &mut SourceDialog) {
    let sources = network.sources.as_deref().unwrap_or_default();
    if network.credential.is_none() {
        for source in sources.iter().filter(|source| source.credential.is_none()) {
            source_destination(ui, source);
        }
    }
    for (slot, credential) in network.credential_slots() {
        let input = dialog.secrets.entry(slot.to_owned()).or_default();
        ui.separator();
        ui.label(egui::RichText::new(&credential.label).strong());
        for source in sources.iter().filter(|source| slot.is_empty() || source.credential.as_deref() == Some(slot)) {
            source_destination(ui, source);
        }
        settings_hint(ui, &crate::t!("local_ui.credential_header", arg0 = &credential.header));
        if let Some(url) = credential.exchange_url() {
            settings_hint(ui, crate::t!("local_ui.the_api_key_is_exchanged_for_an_access_token"));
            ui.add(egui::Label::new(url).truncate()).on_hover_text(url);
        }
        let hint = if input.stored && !slot.is_empty() { crate::t!("local_ui.saved_enter_a_new_value_to_replace_it") }
            else if !slot.is_empty() { crate::t!("local_ui.not_configured_you_can_add_it_later") }
            else { crate::t!("local_ui.enter_key") };
        ui.add_enabled(!input.clear, egui::TextEdit::singleline(&mut input.value)
            .id(egui::Id::unique(("source-credential", &dialog.plugin, slot)))
            .password(true).char_limit(2048).desired_width(365.0).hint_text(hint));
        if input.stored && !slot.is_empty() {
            ui.checkbox(&mut input.clear, crate::t!("local_ui.clear_this_credential"));
        }
    }
}

#[cfg(windows)]
const SOURCE_DIALOG: &str = "plugin-source-dialog";

fn forget_covers(ui: &egui::Ui) {
    ui.data_mut(|data| data.remove::<CoverCache>(egui::Id::unique(COVERS)));
}

/// 插件封面，按 16:9 居中裁切。`muted` 用于已停用的插件：去色后淡化到 45%，
/// 不同风格的封面停用后都会往卡片底色靠，看起来是同一种褪掉的样子。
fn plugin_cover(
    ui: &mut egui::Ui,
    key: egui::Id,
    width: f32,
    radius: egui::CornerRadius,
    placeholder: &str,
    muted: bool,
    load: impl FnOnce() -> Option<std::result::Result<Vec<u8>, ()>>,
) -> bool {
    let key = if muted { key.with("muted") } else { key };
    let size = egui::vec2(width, width * 9.0 / 16.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let cache_id = egui::Id::unique(COVERS);
    let cached = ui.data_mut(|data| {
        let cache = data.get_temp_mut_or_default::<CoverCache>(cache_id);
        let index = cache.iter().position(|(id, _)| *id == key)?;
        let entry = cache.remove(index)?;
        let texture = entry.1.clone();
        cache.push_front(entry);
        Some(texture)
    });
    if !ui.is_rect_visible(rect) {
        return cached.is_some_and(|texture| texture.is_some());
    }
    let frame = ui.ctx().cumulative_pass_nr();
    let queued = cached.is_none()
        && !ui.data_mut(|data| {
            let budget = data.get_temp_mut_or_default::<(u64, u8)>(cache_id.with("decode"));
            if budget.0 != frame {
                *budget = (frame, 0);
            }
            if budget.1 == 2 {
                return false;
            }
            budget.1 += 1;
            true
        });
    let mut pending = queued;
    let texture = if queued {
        ui.ctx().request_repaint();
        None
    } else {
        cached.unwrap_or_else(|| {
            let Some(result) = load() else {
                // 封面数据还没下载好：不要缓存 None，否则这辈子都不会再重试。
                pending = true;
                ui.ctx().request_repaint();
                return None;
            };
            let result = match result {
                Ok(v) => Some(v),
                Err(()) => { None },
            };
            let texture = result.and_then(|png| {
                let image =
                    image::load_from_memory_with_format(&png, image::ImageFormat::Png).ok()?;
                let (w, h) = (image.width(), image.height());
                let crop_w = w.min((h * 16 / 9).max(1));
                let crop_h = h.min((w * 9 / 16).max(1));
                let mut pixels = image
                    .crop_imm((w - crop_w) / 2, (h - crop_h) / 2, crop_w, crop_h)
                    .thumbnail(768, 432)
                    .to_rgba8();
                if muted {
                    for pixel in pixels.pixels_mut() {
                        let [r, g, b, _] = pixel.0;
                        let gray = (0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b))
                            .round() as u8;
                        pixel.0[..3].fill(gray);
                    }
                }
                let size = [pixels.width() as usize, pixels.height() as usize];
                let image = egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_raw());
                // egui 0.37 下同名纹理会互相覆盖：每个封面用独立名字。
                let tex_name = format!("plugin-cover-{:?}", key);
                Some(ui.ctx().load_texture(tex_name, image, egui::TextureOptions::LINEAR))
            });
            ui.data_mut(|data| {
                let cache = data.get_temp_mut_or_default::<CoverCache>(cache_id);
                cache.push_front((key, texture.clone()));
                cache.truncate(32);
            });
            // 纹理是这一帧才创建的：必须再请求一次重绘，否则界面停留在占位图。
            if texture.is_some() { ui.ctx().request_repaint(); }
            texture
        })
    };
    if texture.is_none() || !muted {
        ui.painter().rect_filled(
            rect,
            radius,
            color(
                ui.ctx(),
                Color32::from_rgb(45, 45, 50),
                Color32::from_rgb(233, 236, 241),
            ),
        );
    }
    if let Some(texture) = texture {
        let image = egui::Image::new(&texture).corner_radius(radius);
        let image = if muted {
            image.tint(Color32::from_white_alpha(115))
        } else {
            image
        };
        image.paint_at(ui, rect);
        true
    } else {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            if pending {
                crate::t!("local_ui.loading_cover")
            } else {
                placeholder
            },
            egui::FontId::proportional(if width < 100.0 { 10.0 } else { 11.5 }),
            color(ui.ctx(), Color32::from_gray(170), Color32::from_gray(92)),
        );
        false
    }
}

fn plugin_accent(ui: &egui::Ui) -> Color32 {
    color(
        ui.ctx(),
        Color32::from_rgb(140, 127, 208),
        Color32::from_rgb(91, 80, 140),
    )
}

fn muted_color(ui: &egui::Ui) -> Color32 {
    color(ui.ctx(), Color32::from_gray(160), Color32::from_rgb(92, 101, 117))
}

fn line_color(ui: &egui::Ui) -> Color32 {
    color(
        ui.ctx(),
        Color32::from_rgb(58, 58, 63),
        Color32::from_rgb(224, 227, 234),
    )
}

fn card_color(ui: &egui::Ui) -> Color32 {
    color(ui.ctx(), Color32::from_rgb(35, 35, 38), Color32::WHITE)
}

fn warn_color(ui: &egui::Ui) -> Color32 {
    color(
        ui.ctx(),
        Color32::from_rgb(238, 181, 91),
        Color32::from_rgb(139, 88, 12),
    )
}

#[cfg(windows)]
fn ok_color(ui: &egui::Ui) -> Color32 {
    color(
        ui.ctx(),
        Color32::from_rgb(127, 214, 155),
        Color32::from_rgb(29, 122, 60),
    )
}

/// 插件提供的设置项，不论落在哪个设置页（待办、日程、外观材质……），标题旁都用它标出来源。
/// 新增插件设置入口时也调用这里，不单独画。
pub(crate) fn plugin_tag(ui: &mut egui::Ui) {
    small_tag(ui, crate::t!("local_ui.plugin"));
}

/// 侧栏插件行右端固定的「插件」标签：不占布局宽度，只裁掉同名文本的右边界。
/// 对齐上游 `settings_sidebar_row(..., plugin: Some(id), ...)`。
pub(crate) fn sidebar_plugin_tag(ui: &egui::Ui, row: egui::Rect) {
    let (galley, fg, bg) = tag_style(ui, crate::t!("local_ui.plugin"));
    let size = galley.size() + egui::vec2(12.0, 2.0);
    let center = egui::pos2(row.right() - 7.0 - size.x / 2.0, row.center().y);
    paint_tag(ui, egui::Rect::from_center_size(center, size), galley, fg, bg);
}

/// 名称旁的小标签，例如「官方」「验收样例」「插件」。高度贴着文字，不撑高标题行。
fn small_tag(ui: &mut egui::Ui, label: &str) {
    let (galley, fg, bg) = tag_style(ui, label);
    let size = galley.size() + egui::vec2(12.0, 2.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    paint_tag(ui, rect, galley, fg, bg);
}

fn tag_style(ui: &egui::Ui, label: &str) -> (std::sync::Arc<egui::Galley>, Color32, Color32) {
    let ctx = ui.ctx().clone();
    let fg = color(&ctx, Color32::from_rgb(215, 201, 252), Color32::from_rgb(91, 80, 140));
    let bg = color(&ctx, Color32::from_rgb(57, 49, 81), Color32::from_rgb(237, 232, 249));
    let galley = ui.fonts_mut(|fonts| {
        fonts.layout_no_wrap(label.to_owned(), egui::FontId::proportional(10.5), fg)
    });
    (galley, fg, bg)
}

fn paint_tag(
    ui: &egui::Ui, rect: egui::Rect, galley: std::sync::Arc<egui::Galley>, fg: Color32, bg: Color32,
) {
    ui.painter().rect_filled(rect, 4.0, bg);
    let pos = rect.min + egui::vec2(6.0, 1.0);
    ui.painter().galley(pos, galley.clone(), fg);
    ui.painter().galley(pos + egui::vec2(0.3, 0.0), galley, fg);
}

/// 最多显示 `rows` 行的说明文字，固定占满这些行的高度，同一排卡片底部对齐。
#[cfg(windows)]
fn clamped_text(ui: &mut egui::Ui, text: &str, size: f32, rows: usize, tint: Color32) {
    let width = ui.available_width();
    let mut job = egui::text::LayoutJob::simple(
        text.to_owned(),
        egui::FontId::proportional(size),
        tint,
        width,
    );
    job.wrap.max_rows = rows;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let height = ui.fonts_mut(|fonts| fonts.row_height(&egui::FontId::proportional(size))) * rows as f32;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let clipped = galley.elided;
    ui.painter().galley(rect.min, galley, tint);
    if clipped {
        response.on_hover_text(text);
    }
}

/// 两段或多段的切换条。返回被点中的序号。`dots` 为真的一段右上角带一个紫点。
fn segmented(
    ui: &mut egui::Ui,
    id: &str,
    options: &[String],
    selected: usize,
    dots: &[bool],
    size: f32,
) -> Option<usize> {
    segmented_counts(ui, id, options, &[], selected, dots, size)
}

/// 切换条，`counts` 里的数字用小一号的弱化颜色跟在名字后面。
fn segmented_counts(
    ui: &mut egui::Ui,
    id: &str,
    options: &[String],
    counts: &[Option<usize>],
    selected: usize,
    dots: &[bool],
    size: f32,
) -> Option<usize> {
    let ctx = ui.ctx().clone();
    let mut chosen = None;
    egui::Frame::new()
        .fill(color(&ctx, Color32::from_rgb(26, 26, 30), Color32::from_rgb(240, 241, 245)))
        .stroke(egui::Stroke::new(1.0, color(&ctx, Color32::from_rgb(46, 46, 52), Color32::from_rgb(230, 232, 238))))
        .corner_radius(9.0)
        .inner_margin(egui::Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                // 放在右对齐的标题行时，egui 会从右往左排；倒着画，保证第一项始终在左边。
                let mut order: Vec<_> = options.iter().enumerate().collect();
                if ui.layout().prefer_right_to_left() {
                    order.reverse();
                }
                for (index, option) in order {
                    let on = index == selected;
                    let font = egui::FontId::proportional(size);
                    let text_color = if on {
                        color(&ctx, Color32::WHITE, Color32::from_rgb(29, 34, 48))
                    } else {
                        muted_color(ui)
                    };
                    let galley = ui.fonts_mut(|fonts| fonts.layout_no_wrap(option.clone(), font, text_color));
                    let count_color = muted_color(ui);
                    let count = counts.get(index).copied().flatten().map(|count| {
                        ui.fonts_mut(|fonts| {
                            fonts.layout_no_wrap(
                                count.to_string(),
                                egui::FontId::proportional(size - 2.0),
                                count_color,
                            )
                        })
                    });
                    let dot = dots.get(index).copied().unwrap_or(false);
                    let count_w = count.as_ref().map_or(0.0, |count| count.size().x + 5.0);
                    let extra = if dot { 10.0 } else { 0.0 } + count_w;
                    let pad = if size < 13.0 { 10.0 } else { 14.0 };
                    let height = if size < 13.0 { 22.0 } else { 26.0 };
                    let desired = egui::vec2(galley.size().x + pad * 2.0 + extra, height);
                    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
                    let response = ui.interact(rect, egui::Id::unique((id, index)), egui::Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, true, on, option)
                    });
                    if on {
                        ui.painter().rect_filled(
                            rect.translate(egui::vec2(0.0, 1.0)),
                            7.0,
                            Color32::from_black_alpha(18),
                        );
                        ui.painter().rect_filled(
                            rect,
                            7.0,
                            color(&ctx, Color32::from_rgb(56, 56, 63), Color32::WHITE),
                        );
                    } else if response.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            7.0,
                            color(&ctx, Color32::from_rgb(38, 38, 44), Color32::from_rgb(232, 234, 239)),
                        );
                    }
                    if response.has_focus() {
                        ui.painter().rect_stroke(
                            rect,
                            7.0,
                            egui::Stroke::new(1.0, plugin_accent(ui)),
                            egui::StrokeKind::Inside,
                        );
                    }
                    let text_pos = egui::pos2(rect.left() + pad, rect.center().y - galley.size().y / 2.0);
                    if on {
                        // 选中项加粗：同一行文字叠一像素绘制，宽度不跳动。
                        ui.painter().galley(text_pos + egui::vec2(0.35, 0.0), galley.clone(), text_color);
                    }
                    let text_w = galley.size().x;
                    ui.painter().galley(text_pos, galley, text_color);
                    if let Some(count) = count {
                        let pos = egui::pos2(
                            text_pos.x + text_w + 5.0,
                            rect.center().y - count.size().y / 2.0,
                        );
                        ui.painter().galley(pos, count, muted_color(ui));
                    }
                    if dot {
                        ui.painter().circle_filled(
                            egui::pos2(rect.right() - pad - 3.0, rect.center().y),
                            3.5,
                            plugin_accent(ui),
                        );
                    }
                    if response.clicked() {
                        chosen = Some(index);
                    }
                }
            });
        });
    chosen.filter(|&index| index != selected)
}

const PLUGIN_SWITCH_WIDTH: f32 = 38.0;

/// 插件开关统一用紫色表示开启、灰色表示关闭。
fn plugin_switch(ui: &mut egui::Ui, id: &str, on: bool, label: &str) -> bool {
    plugin_switch_sized(ui, id, on, label, egui::vec2(PLUGIN_SWITCH_WIDTH, 22.0))
}

fn plugin_switch_sized(ui: &mut egui::Ui, id: &str, on: bool, label: &str, size: egui::Vec2) -> bool {
    let (_, rect) = ui.allocate_space(size);
    let radius = size.y / 2.0;
    let response = ui.interact(
        rect,
        egui::Id::unique(("settings-plugin-switch", id)),
        egui::Sense::click(),
    );
    // egui 0.37 移除了 WidgetType::Checkbox，跳过无障碍元数据。
    let _ = label;
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("t"), on, 0.15);
    let off = color(
        ui.ctx(),
        Color32::from_gray(86),
        Color32::from_rgb(203, 207, 214),
    );
    ui.painter()
        .rect_filled(rect, radius, paint::mix(off, plugin_accent(ui), t));
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            radius + 2.0,
            egui::Stroke::new(1.0, plugin_accent(ui)),
            egui::StrokeKind::Outside,
        );
    }
    let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), radius - 3.0, Color32::WHITE);
    response.on_hover_text(label).clicked()
}

fn plugin_setting_switch_row(
    ui: &mut egui::Ui,
    id: &str,
    title: &str,
    description: &str,
    on: bool,
    tagged: bool,
) -> bool {
    ui.horizontal(|ui| {
        let text_width =
            (ui.available_width() - PLUGIN_SWITCH_WIDTH - ui.spacing().item_spacing.x).max(0.0);
        ui.vertical(|ui| {
            ui.set_max_width(text_width);
            ui.horizontal(|ui| {
                ui.scope(|ui| {
                    if tagged {
                        ui.set_max_width((ui.available_width() - 44.0).max(0.0));
                    }
                    ui.add(egui::Label::new(title).truncate()).on_hover_text(title);
                });
                if tagged { plugin_tag(ui); }
            });
            settings_hint(ui, description);
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            plugin_switch(ui, id, on, title)
        })
        .inner
    })
    .inner
}

/// 已安装列表里的「路径」：显示设置归属，点一下就是前往设置。
fn path_button(ui: &mut egui::Ui, text: &str, warn: bool, tip: &str) -> bool {
    let base = if warn { warn_color(ui) } else { muted_color(ui) };
    let id = ui.scope_id().with(("plugin-path", text));
    let hovered = ui.ctx().animate_bool_with_time(id, ui.ctx().read_response(id).is_some_and(|r| r.hovered()), 0.1);
    let tint = paint::mix(base, plugin_accent(ui), if warn { 0.0 } else { hovered });
    let galley = ui.fonts_mut(|fonts| {
        fonts.layout_no_wrap(text.to_owned(), egui::FontId::proportional(12.0), tint)
    });
    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    let response = ui
        .interact(rect, id, egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, text));
    ui.painter().galley(rect.min, galley, tint);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            3.0,
            egui::Stroke::new(1.0, plugin_accent(ui)),
            egui::StrokeKind::Outside,
        );
    }
    response.on_hover_text(tip).clicked()
}

#[cfg(windows)]
fn market_button(ui: &egui::Ui, text: &str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text).color(Color32::WHITE))
        .fill(plugin_accent(ui))
        .corner_radius(6.0)
}

/// 弹窗里的大号选项：粗体标题加一行后果说明，整块可点。
fn option_card(ui: &mut egui::Ui, title: &str, detail: &str, danger: bool) -> bool {
    let ctx = ui.ctx().clone();
    let id = ui.scope_id().with(("plugin-option", title));
    let hovered = ctx.read_response(id).is_some_and(|r| r.hovered());
    let frame = egui::Frame::new()
        .fill(card_color(ui))
        .stroke(egui::Stroke::new(
            1.0,
            if hovered { plugin_accent(ui) } else { line_color(ui) },
        ))
        .corner_radius(9.0)
        .inner_margin(egui::Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            let title_color = if danger {
                color(&ctx, Color32::from_rgb(240, 138, 128), Color32::from_rgb(180, 55, 44))
            } else {
                ui.visuals().strong_text_color()
            };
            ui.add(
                egui::Label::new(egui::RichText::new(title).strong().color(title_color))
                    .selectable(false),
            );
            ui.add(
                egui::Label::new(egui::RichText::new(detail).size(12.0).color(muted_color(ui)))
                    .selectable(false)
                    .wrap(),
            );
        });
    let response = ui
        .interact(frame.response.rect, id, egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    response.clicked()
}

#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum PluginPage {
    Market(MarketView),
    Mine,
}

#[cfg(windows)]
fn last_market_view(ui: &egui::Ui) -> MarketView {
    ui.data(|data| data.get_temp::<MarketView>(egui::Id::unique("settings-plugins-market-view")))
        .filter(|view| view.is_read_only())
        .unwrap_or(MarketView::Online)
}

/// 「开发者工具」入口：代码图标加正常字色，悬停变紫并出现下划线，一看就能点。
#[cfg(windows)]
fn developer_link(ui: &mut egui::Ui) -> bool {
    let text = crate::t!("local_ui.developer_tools");
    let id = egui::Id::unique("plugin-developer-link");    let hovered = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
    let tint = if hovered {
        plugin_accent(ui)
    } else {
        ui.visuals().strong_text_color()
    };
    let galley = ui.fonts_mut(|fonts| {
        fonts.layout_no_wrap(text.to_owned(), egui::FontId::proportional(12.5), tint)
    });
    let size = egui::vec2(18.0 + galley.size().x, galley.size().y.max(18.0));
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let response = ui
        .interact(rect, id, egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    let c = egui::pos2(rect.left() + 6.0, rect.center().y);
    let stroke = egui::Stroke::new(1.4, tint);
    let painter = ui.painter();
    painter.line_segment([c + egui::vec2(-1.0, -4.0), c + egui::vec2(-5.0, 0.0)], stroke);
    painter.line_segment([c + egui::vec2(-5.0, 0.0), c + egui::vec2(-1.0, 4.0)], stroke);
    painter.line_segment([c + egui::vec2(3.0, -4.0), c + egui::vec2(7.0, 0.0)], stroke);
    painter.line_segment([c + egui::vec2(7.0, 0.0), c + egui::vec2(3.0, 4.0)], stroke);
    let text_pos = egui::pos2(rect.left() + 18.0, rect.center().y - galley.size().y / 2.0);
    let text_w = galley.size().x;
    painter.galley(text_pos, galley, tint);
    if hovered {
        let y = text_pos.y + 17.0;
        painter.hline(text_pos.x..=text_pos.x + text_w, y, egui::Stroke::new(1.0, tint));
    }
    if response.has_focus() {
        painter.rect_stroke(rect.expand(2.0), 4.0, egui::Stroke::new(1.0, plugin_accent(ui)), egui::StrokeKind::Outside);
    }
    response.clicked()
}

/// 设置归属在界面上的名字，顺序与设置侧栏一致。
fn owners() -> [(&'static str, &'static str); 8] {[
    ("appearance", crate::t!("local_ui.appearance")),
    ("pages", crate::t!("local_ui.pages")),
    ("status", crate::t!("local_ui.standalone_features")),
    ("calendar", crate::t!("local_ui.calendar")),
    ("tasks", crate::t!("local_ui.tasks_and_shelf")),
    ("quota", crate::t!("local_ui.ai_quota")),
    ("wireless", crate::t!("local_ui.wireless")),
    ("mail", crate::t!("local_ui.mail")),
]}

fn owner_label(owner: &str) -> Option<&'static str> {
    owners()
        .iter()
        .find(|(key, _)| *key == owner)
        .map(|(_, label)| *label)
}

fn owner_settings_tab(owner: &str) -> usize {
    match owner {
        "calendar" => crate::app::PAGE_SETTINGS_TABS[crate::app::CALENDAR_PAGE],
        "quota" => crate::app::PAGE_SETTINGS_TABS[crate::app::QUOTA_PAGE],
        "mail" => crate::app::PAGE_SETTINGS_TABS[crate::app::MAIL_PAGE],
        "pages" | "status" => crate::extras::SETTINGS_TAB_PAGES,
        "wireless" => crate::extras::SETTINGS_TAB_WIRELESS,
        "appearance" => crate::extras::SETTINGS_TAB_APPEARANCE,
        _ => crate::app::PAGE_SETTINGS_TABS[crate::app::TODO_PAGE],
    }
}

fn standalone_settings_page(manifest: &Manifest) -> bool {
    manifest.owner == "status" && manifest.is_status_page()
        && (manifest.has_settings_content() || manifest.source_kind().is_some() || manifest.has_capability("codex.tasks")
            || manifest.events.as_ref().is_some_and(|events| events.contains(&EventName::DeviceUse)))
}

// 官方面板按实际用途分组。其他清单字段保持原来的显示顺序。
fn settings_section(id: &str, key: &str) -> (u8, &'static str) {
    match (id, key) {
        ("daozai.gold", "unit" | "range" | "up_color") => (1, crate::t!("local_ui.quotes")),
        ("daozai.gold", "alert_usd" | "alert_cny") => (2, crate::t!("local_ui.price_alerts")),
        ("daozai.live-pay", "salary" | "days" | "start" | "end") => (1, crate::t!("local_ui.pay_and_shifts")),
        ("daozai.live-pay", "breaks") => (2, crate::t!("local_ui.breaks")),
        ("daozai.world-clock", "cities") => (1, crate::t!("local_ui.cities")),
        ("daozai.days", "days") => (1, crate::t!("local_ui.my_dates")),
        ("daozai.days", "show_holidays") => (2, crate::t!("local_ui.display")),
        ("daozai.notes", "pin_mode")
        | ("daozai.live-pay", "pinned_show")
        | ("daozai.world-clock", "pinned_city")
        | ("daozai.days", "pinned_day") => (3, crate::t!("local_ui.pinned_content")),
        _ => (0, crate::t!("local_ui.settings")),
    }
}

/// 已安装分组的小标题，例如「外观 · 每类外观同时选用一个」。
fn group_header(ui: &mut egui::Ui, title: &str, note: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(egui::RichText::new(title).size(12.0).strong().color(muted_color(ui)));
        if !note.is_empty() {
            ui.label(egui::RichText::new(note).size(11.5).color(muted_color(ui)));
        }
    });
    ui.add_space(2.0);
}

/// 一组插件共用一张卡片，行与行之间用细线分开。
fn plugin_list(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(card_color(ui))
        .stroke(egui::Stroke::new(1.0, line_color(ui)))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui);
        });
}

fn row_separator(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    let y = ui.cursor().top();
    let line = color(ui.ctx(), Color32::from_rgb(46, 46, 52), Color32::from_rgb(236, 238, 243));
    ui.painter()
        .hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, line));
    ui.add_space(5.0);
}

#[cfg(windows)]
const CAPTURE_PERMISSION: &str = "读取岛体背后一小块屏幕画面，只在本机用于绘制材质，不保存、不上传；插件本身没有网络和文件权限。";
#[cfg(windows)]
/// 材质选择处的浅绿说明：定制版已内置 WGSL→D3D11 转译，无需任何额外开关。
fn material_translation_hint(ui: &mut egui::Ui) {
    let ctx = ui.ctx();
    let ink = color(
        ctx,
        Color32::from_rgb(127, 214, 155),
        Color32::from_rgb(29, 122, 60),
    );
    ui.add(
        egui::Label::new(
            egui::RichText::new(crate::t!("local_ui.material_translation_hint"))
                .size(11.5)
                .color(ink),
        )
        .wrap(),
    );
}

fn material_name(ui: &egui::Ui, name: &str, selected: bool, active: bool) -> egui::RichText {
    let title = egui::RichText::new(name);
    if !selected {
        return title;
    }
    let ctx = ui.ctx();
    let color = if active {
        color(
            ctx,
            Color32::from_rgb(127, 214, 155),
            Color32::from_rgb(29, 122, 60),
        )
    } else if crate::bar_layout::animations_enabled() {
        let time = ui.input(|input| input.time);
        let phase = (0.5 + 0.5 * (time * std::f64::consts::TAU * 0.8).sin()) as f32;
        ctx.request_repaint_after(Duration::from_millis(80));
        crate::paint::mix(
            color(
                ctx,
                Color32::from_rgb(216, 162, 86),
                Color32::from_rgb(139, 88, 12),
            ),
            color(
                ctx,
                Color32::from_rgb(250, 204, 135),
                Color32::from_rgb(165, 111, 27),
            ),
            phase,
        )
    } else {
        color(
            ctx,
            Color32::from_rgb(238, 181, 91),
            Color32::from_rgb(139, 88, 12),
        )
    };
    title.color(color)
}

#[cfg(windows)]
fn material_changed(ui: &egui::Ui, result: Result<()>) -> bool {
    let id = egui::Id::unique("settings-material-error");
    match result {
        Ok(()) => {
            ui.data_mut(|data| data.remove::<String>(id));
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            true
        }
        Err(error) => {
            ui.data_mut(|data| data.insert_temp(id, error.to_string()));
            false
        }
    }
}

#[cfg(windows)]
fn material_error(ui: &mut egui::Ui) {
    if let Some(error) =
        ui.data(|data| data.get_temp::<String>(egui::Id::unique("settings-material-error")))
    {
        crate::extras::settings_hint(ui, &error);
    }
}

impl LocalPlugins {
    pub(crate) fn page_shortcut_settings(&self, ui: &mut egui::Ui, show: &mut bool, hide_arrows: &mut bool) -> bool {
        if self.active_page_shortcut_colors().is_none() {
            return false;
        }
        let display_changed = plugin_setting_switch_row(
            ui,
            "page-shortcuts-display",
            crate::t!("local_ui.page_shortcut_icons"),
            crate::t!("local_ui.show_next_to_the_page_dots_at_the_bottom_of"),
            *show,
            true,
        );
        if display_changed {
            *show = !*show;
        }
        ui.separator();
        let arrows_changed = plugin_setting_switch_row(
            ui,
            "page-shortcuts-hide-arrows",
            crate::t!("local_ui.hide_page_arrows"),
            crate::t!("local_ui.applies_when_shortcut_icons_are_shown"),
            *hide_arrows,
            true,
        );
        if arrows_changed {
            *hide_arrows = !*hide_arrows;
        }
        if display_changed || arrows_changed {
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
        true
    }

    #[cfg(windows)]
    pub(crate) fn wireless_settings(
        &mut self,
        ui: &mut egui::Ui,
        enhancement: &crate::bt::halo_component::Component,
        wireless_on: bool,
    ) {
        let Some(record) = self
            .records
            .get(WIRELESS_PLUGIN_ID)
            .filter(|record| record.from_market)
        else {
            return;
        };
        let Some(package) = record.package.as_ref() else {
            return;
        };
        let enabled = record.enabled;
        let version = format!("{} v{}", package.manifest.name, package.manifest.version);
        let error_id = ui.scope_id().with("wireless-compat-enable-error");
        let mut toggle = false;
        let mut enhancement_toggle = false;
        let mut enhancement_update = false;
        let component = enhancement.status();
        if component.busy {
            // 准备/检查更新在后台线程跑，没有这行按钮文案要等下一次重绘才更新。
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        // [daozai-custom] 对齐上游：组件版本号来自校验过的安装记录（随包分发的那份读不到版本）。
        let enhancement_name = crate::t!("local_ui.battery_reporting");
        let enhancement_title = match component.verified_install {
            Some(Some([major, minor, patch])) => {
                format!("{enhancement_name} · v{major}.{minor}.{patch}")
            }
            Some(None) => format!("{enhancement_name} · {}", crate::t!("local_ui.component_version_unknown")),
            None if component.busy => format!("{enhancement_name} · {}", crate::t!("local_ui.component_preparing")),
            None => format!("{enhancement_name} · {}", crate::t!("local_ui.component_not_installed")),
        };
        let can_start = enabled && wireless_on;

        crate::extras::settings_label(ui, crate::t!("local_ui.device_compatibility"));
        settings_card(ui, |ui| {
            toggle = plugin_setting_switch_row(
                ui, WIRELESS_PLUGIN_ID, crate::t!("local_ui.enable_compatibility_pack"), &version, enabled, true,
            );
            ui.add_enabled_ui(can_start, |ui| {
                enhancement_toggle = plugin_setting_switch_row(
                    ui, "wireless-battery-component", &enhancement_title,
                    crate::t!("local_ui.automatically_read_battery_levels_for_connec"),
                    can_start && component.enabled, true,
                );
            });
            if can_start && component.enabled {
                if let Some(error) = &component.error {
                    settings_hint(ui, error);
                }
                if component.busy {
                    settings_hint(ui, crate::t!("local_ui.preparing_the_halobattery_component"));
                } else {
                    ui.horizontal_wrapped(|ui| {
                        enhancement_update = ui.small_button(
                            if component.installed { crate::t!("local_ui.check_for_component_updates") } else { crate::t!("local_ui.retry") }
                        ).clicked();
                        if let Some(message) = &component.update_message {
                            settings_hint(ui, message);
                        }
                    });
                }
            }
            if package.manifest.settings_info.is_some() {
                settings_info::show(ui, package);
            } else {
                settings_info::folding_section(ui, crate::t!("local_ui.compatible_receivers"), true, |ui| {
                    let Ok(table) = package.wireless_table() else {
                        settings_hint(ui, crate::t!("local_ui.unable_to_read_the_receiver_list"));
                        return;
                    };
                    let receivers = table.receivers();
                    settings_hint(
                        ui,
                        &crate::t!("local_ui.this_pack_adds_support_for_2_4_ghz_usb_recei", arg0 = receivers.len()),
                    );
                    settings_info::draw_rows(ui, true, receivers.map(|((vid, pid), name)| {
                        (name, format!("{vid:04X}:{pid:04X}"))
                    }));
                });
            }
            ui.hyperlink_to(crate::t!("local_ui.request_device_support"), WIRELESS_FEEDBACK_URL);
            if let Some(error) = ui.data(|data| data.get_temp::<Option<String>>(error_id).flatten()) {
                settings_hint(ui, &error);
            }
        });
        if toggle {
            let error = self
                .enable(WIRELESS_PLUGIN_ID, !enabled)
                .err()
                .map(|error| error.to_string());
            if error.is_none() {
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            }
            ui.data_mut(|data| data.insert_temp(error_id, error));
            ui.ctx().request_repaint();
        }
        if enhancement_toggle || enhancement_update {
            let ctx = ui.ctx().clone();
            let viewport = ctx.viewport_id();
            let wake = move || {
                ctx.request_repaint_of(viewport);
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            };
            if enhancement_toggle {
                let error = enhancement.set_enabled(!component.enabled, wake).err();
                ui.data_mut(|data| data.insert_temp(error_id, error));
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            } else if component.installed {
                enhancement.check_update(wake);
            } else {
                let _ = enhancement;
            }
            ui.ctx().request_repaint();
        }
    }

    pub fn card(&mut self, c: &Card) -> bool {
        let mut cards = self.cards.iter();
        let count = cards.clone().count();
        if count == 0 {
            return false;
        }
        self.card_index %= count;
        let (id, body) = cards.nth(self.card_index).unwrap();
        c.fill(42., 130., 335., 40., 9., theme::CARD);
        let manifest = &self.records[id].package.as_ref().unwrap().manifest;
        let has_settings = manifest.has_settings_content();
        c.text(
            52.,
            145.,
            &c.fit(&manifest.name, 11., W::Regular, 220.),
            11.,
            W::Regular,
            theme::CYAN,
            H::Left,
        );
        c.text(
            52.,
            163.,
            &c.fit(
                body,
                14.,
                W::Semibold,
                if has_settings { 290. } else { 305. },
            ),
            14.,
            W::Semibold,
            theme::WHITE,
            H::Left,
        );
        if count > 1 {
            c.text(
                if has_settings { 343. } else { 367. },
                145.,
                &format!("{}/{} ›", self.card_index + 1, count),
                11.,
                W::Regular,
                theme::GRAY,
                H::Right,
            );
            if c.hit(
                42.,
                130.,
                if has_settings { 307. } else { 335. },
                40.,
                "local-plugin-next",
            )
            .on_hover_text(crate::t!("local_ui.next_card"))
            .clicked()
            {
                self.card_index = (self.card_index + 1) % count;
            }
        }
        if has_settings {
            let response = c
                .hit(349., 130., 28., 40., "local-plugin-settings")
                .on_hover_text(crate::t!("local_ui.open_plugin_settings"));
            let (hover, press) = c.hover_t(&response);
            c.circle(
                363.,
                145.,
                11.,
                egui::Color32::from_white_alpha((hover * 24.) as u8),
            );
            paint::gear(
                &c.scaled(363., 145., 0.8 * (1. - press * 0.08)),
                363.,
                145.,
                paint::mix(theme::GRAY, theme::WHITE, hover),
            );
            if response.clicked() {
                self.focus = Some(id.clone());
                return true;
            }
        }
        false
    }

    fn visible_ids(&self) -> Vec<String> {
        self.records
            .iter()
            .filter(|(id, r)| {
                // 只屏蔽定制版不接收的插件（内置液态玻璃、无底层的圣诞桌面）；
                // 其他 D3D11 材质包要能在「已安装」里出现。
                !super::blocked_plugin_id(id.as_str())
                    && r.package.is_some()
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    #[cfg(windows)]
    fn current_page(&self, ui: &egui::Ui, nothing_installed: bool) -> PluginPage {
        ui.data(|data| data.get_temp::<PluginPage>(egui::Id::unique("settings-plugins-market")))
            .unwrap_or(if nothing_installed && self.invalid.is_empty() {
                PluginPage::Market(MarketView::Online)
            } else {
                PluginPage::Mine
            })
    }

    /// 设置侧栏「插件」项上的上新提示：有未读的新上架插件时画一个点，
    /// 点一下直达正式集市并把新插件排到最前，同时清掉未读。
    #[cfg(windows)]
    pub(crate) fn sidebar_market_listings(&mut self, ui: &egui::Ui, response: &egui::Response) -> bool {
        let entries: Vec<_> = self.unread_market_listings().collect();
        if entries.is_empty() {
            return false;
        }

        let row = response.rect;
        let painter = ui.painter();
        let purple = color(ui.ctx(), Color32::from_rgb(181, 151, 249), Color32::from_rgb(110, 82, 168));
        let text = color(ui.ctx(), Color32::from_rgb(220, 203, 255), Color32::from_rgb(91, 69, 141));
        let galley = painter.layout_no_wrap(
            crate::t!("local_ui.new").to_owned(), egui::FontId::proportional(11.0), text,
        );
        let position = row.right_center() - egui::vec2(8.0 + galley.size().x, galley.size().y / 2.0);
        painter.circle_filled(egui::pos2(position.x - 6.0, row.center().y), 2.5, purple);
        painter.galley(position, galley, text);

        if response.clicked() {
            market_browse_ui::open_new_listings(ui, entries.iter().map(|entry| entry.id.clone()).collect());
            ui.data_mut(|data| data.insert_temp(
                egui::Id::unique("settings-plugins-market"), PluginPage::Market(MarketView::Online),
            ));
            self.mark_market_listings_read();
            ui.ctx().request_repaint();
            return true;
        }

        response.clone().on_hover_ui(|ui| {
            ui.set_max_width(280.0);
            ui.strong(crate::t!("local_ui.new_plugins"));
            for entry in entries.iter().take(5) {
                let name = &entry.name;
                let author = &entry.author;
                ui.label(crate::t!("local_ui.name_by_author", name = name, author = author));
            }
            if entries.len() > 5 {
                let remaining = entries.len() - 5;
                settings_hint(ui, &crate::t!("local_ui.remaining_more", remaining = remaining));
            }
            settings_hint(ui, crate::t!("local_ui.click_to_see_new_plugins"));
        });
        false
    }

    #[cfg(windows)]
    pub(crate) fn market_visible(&self, ui: &egui::Ui) -> bool {
        self.current_page(ui, self.visible_ids().is_empty()) != PluginPage::Mine
    }

    #[cfg(windows)]
    pub(crate) fn market_return_top(
        &self,
        ui: &mut egui::Ui,
        scroll: &egui::scroll_area::ScrollAreaOutput<()>,
    ) {
        let viewport = scroll.inner_rect;
        let available = scroll.content_size.y - viewport.height();
        let threshold = (viewport.height() * 0.65).max(200.0).min((available - 24.0).max(48.0));
        if available < 48.0 || scroll.state.clamped_offset().y < threshold {
            return;
        }
        let size = egui::vec2(98.0, 30.0);
        let rect = egui::Rect::from_min_size(viewport.right_bottom() - size - egui::vec2(18.0, 14.0), size);
        let button = egui::Button::new(egui::RichText::new(crate::t!("local_ui.back_to_top")).size(12.0))
            .fill(card_color(ui))
            .stroke(egui::Stroke::new(1.0, plugin_accent(ui)))
            .corner_radius(8.0);
        if ui.put(rect, button).clicked() {
            egui::scroll_area::State::default().store(ui.ctx(), scroll.id);
            ui.ctx().request_repaint();
        }
    }

    /// 标题行右侧的「集市 / 已安装」切换条。已安装后面跟弱化的数量，有可更新的插件时带紫点。
    pub fn header_tabs(&mut self, ui: &mut egui::Ui) {
        #[cfg(windows)]
        {
            let ids = self.visible_ids();
            let key = egui::Id::unique("settings-plugins-market");
            let previous = self.current_page(ui, ids.is_empty());
            let updates = ids.iter().filter(|id| self.market_update(id).is_some()).count();
            let options = [crate::t!("local_ui.market").to_owned(), crate::t!("local_ui.installed").to_owned()];
            let counts = [None, Some(ids.len() + self.invalid.len())];
            let selected = usize::from(previous == PluginPage::Mine);
            if let Some(index) = segmented_counts(
                ui,
                "settings-plugin-tabs",
                &options,
                &counts,
                selected,
                &[false, updates > 0],
                13.0,
            ) {
                market_browse_ui::close_detail(ui);
                let page = if index == 0 {
                    let view = last_market_view(ui);
                    forget_covers(ui);
                    if let Err(error) = self.load_market_view(view, true) {
                        self.notice = error.to_string();
                    }
                    PluginPage::Market(view)
                } else {
                    PluginPage::Mine
                };
                ui.data_mut(|data| data.insert_temp(key, page));
            }
        }
        #[cfg(not(windows))]
        let _ = ui;
    }

    /// 设置 → 插件。顶部「集市 / 已安装」两段切换；已安装按设置归属分组，
    /// 每行只有路径（前往设置）、开关和「···」三样。
    pub(crate) fn manage(
        &mut self,
        ui: &mut egui::Ui,
        tasks_on: bool,
        calendar_on: bool,
        quota_on: bool,
        #[cfg(windows)] active_material: Option<&str>,
    ) -> Option<SettingsNavigation> {
        let mut jump = None;
        let ids = self.visible_ids();
        #[cfg(windows)]
        let page_id = egui::Id::unique("settings-plugins-market");
        #[cfg(windows)]
        let page = {
            let was_busy = self.market_busy();
            self.poll_market();
            if self.market_pending() {
                ui.ctx().request_repaint_after(Duration::from_millis(32));
            }
            if was_busy && !self.market_busy() {
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            }
            let page = self.current_page(ui, ids.is_empty());
            ui.data_mut(|data| data.insert_temp(page_id, page));
            if page == PluginPage::Mine && self.records.values().any(|record| record.official_market) {
                self.ensure_official_catalog();
            }
            page
        };
        if !self.notice.is_empty() {
            settings_hint(ui, &self.notice);
            ui.add_space(4.0);
        }
        #[cfg(windows)]
        if let PluginPage::Market(view) = page {
            ui.data_mut(|data| data.insert_temp(egui::Id::unique("settings-plugins-market-view"), view));
            match self.market(ui, view) {
                market_browse_ui::MarketNav::Stay => {}
                market_browse_ui::MarketNav::Mine => {
                    ui.data_mut(|data| data.insert_temp(page_id, PluginPage::Mine));
                    ui.ctx().request_repaint();
                }
                market_browse_ui::MarketNav::Source(view) => {
                    forget_covers(ui);
                    self.notice.clear();
                    if view.is_read_only() {
                        if let Err(error) = self.load_market_view(view, true) {
                            self.notice = error.to_string();
                        }
                    }
                    ui.data_mut(|data| data.insert_temp(page_id, PluginPage::Market(view)));
                    ui.ctx().request_repaint();
                }
            }
            if self.market_pending() {
                ui.ctx().request_repaint_after(Duration::from_millis(32));
            }
            // 教程里的「从模板创建」「打开开发者工具」在集市页直接弹出，盖在教程上面。
            self.guide_drawer(ui);
            if self.developer_dialog(ui) {
                ui.data_mut(|data| data.insert_temp(page_id, PluginPage::Market(MarketView::Local)));
            }
            plugin_feedback(ui);
            return None;
        }
        if ids.is_empty() && self.invalid.is_empty() {
            settings_card(ui, |ui| {
                ui.strong(crate::t!("local_ui.no_plugins_installed"));
                settings_hint(ui, crate::t!("local_ui.installed_plugins_appear_here"));
                #[cfg(windows)]
                if ui.add(market_button(ui, crate::t!("local_ui.browse_plugins"))).clicked() {
                    let view = last_market_view(ui);
                    ui.data_mut(|data| data.insert_temp(page_id, PluginPage::Market(view)));
                }
            });
        }
        // 按插件清单写明的设置归属分组，顺序与设置侧栏一致；不认识的归属单独成组，不并进别的组。
        let owner_of = |id: &String| {
            self.records[id]
                .package
                .as_ref()
                .map(|package| package.manifest.owner.clone())
                .unwrap_or_default()
        };
        let mut groups: Vec<(String, Vec<String>)> = owners()
            .iter()
            .map(|(key, _)| ((*key).to_owned(), Vec::new()))
            .collect();
        for id in ids {
            let owner = owner_of(&id);
            match groups.iter_mut().find(|(key, _)| *key == owner) {
                Some((_, group)) => group.push(id),
                None => groups.push((owner, vec![id])),
            }
        }
        for (group_owner, group) in groups {
            if group.is_empty() {
                continue;
            }
            let title = owner_label(&group_owner).unwrap_or(group_owner.as_str());
            let note = if group_owner == "appearance" { crate::t!("local_ui.select_one_per_appearance_type") } else { "" };
            group_header(ui, title, note);
            plugin_list(ui, |ui| {
                for (index, id) in group.iter().enumerate() {
                    if index > 0 {
                        row_separator(ui);
                    }
                    ui.push_id(id, |ui| {
                        self.installed_row(
                            ui,
                            id,
                            tasks_on,
                            calendar_on,
                            quota_on,
                            #[cfg(windows)]
                            active_material,
                            &mut jump,
                        );
                    });
                }
            });
            ui.add_space(14.0);
        }
        if !self.invalid.is_empty() {
            group_header(ui, crate::t!("local_ui.needs_attention"), "");
            let invalid: Vec<_> = self.invalid.iter().cloned().collect();
            plugin_list(ui, |ui| {
                for (index, id) in invalid.iter().enumerate() {
                    if index > 0 {
                        row_separator(ui);
                    }
                    ui.push_id(("invalid", id), |ui| self.invalid_row(ui, id));
                }
            });
            ui.add_space(14.0);
        }
        self.uninstall_dialog(ui);
        #[cfg(windows)]
        {
            ui.add_space(2.0);
            let line = line_color(ui);
            let top = ui.cursor().top();
            ui.painter().hline(
                ui.max_rect().x_range(),
                top,
                egui::Stroke::new(1.0, line),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if developer_link(ui) {
                    ui.data_mut(|data| data.insert_temp(egui::Id::unique("plugin-developer-tools"), true));
                }
                ui.label(
                    egui::RichText::new(crate::t!("local_ui.create_validate_and_test_plugins"))
                        .size(11.5)
                        .color(muted_color(ui)),
                );
            });
            if self.developer_dialog(ui) {
                ui.data_mut(|data| data.insert_temp(page_id, PluginPage::Market(MarketView::Local)));
            }
        }
        #[cfg(windows)]
        self.detail_drawer(ui, MarketView::Online);
        #[cfg(windows)]
        self.source_dialog(ui);
        #[cfg(windows)]
        {
            if self.confirm_material_permission(ui) {
                jump = Some(SettingsNavigation::Tab(crate::extras::SETTINGS_TAB_APPEARANCE));
            }
            material_error(ui);
        }
        plugin_feedback(ui);
        jump
    }

    /// 已安装列表的一行：缩略图、名称和版本、路径；右侧是更新、开关和「···」。
    fn installed_row(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        tasks_on: bool,
        calendar_on: bool,
        quota_on: bool,
        #[cfg(windows)] active_material: Option<&str>,
        jump: &mut Option<SettingsNavigation>,
    ) {
        let r = &self.records[id];
        let package = r.package.as_ref().unwrap();
        let manifest = &package.manifest;
        let material = manifest.is_material();
        let appearance = manifest.appearance_kind();
        let owner_key = manifest.owner.clone();
        let retired = manifest.is_retired_lunar_preview();
        #[cfg(windows)]
        let revoked = r.market_revoked;
        #[cfg(not(windows))]
        let revoked = false;
        let module_on = match owner_key.as_str() {
            "calendar" => calendar_on,
            "quota" => quota_on,
            "status" => !r.status_page_disabled,
            "pages" | "wireless" | "appearance" | "mail" => true,
            _ => tasks_on,
        };
        let has_settings = manifest.has_settings_content();
        #[cfg(windows)]
        let has_source = manifest.source_kind().is_some();
        let key = egui::Id::unique(("installed", &r.origin, id, &manifest.version));
        let cover = package.cover.clone();
        let runtime_error = self.errors.get(id).cloned();
        let (name, author, version) = (
            manifest.name.clone(),
            manifest.author.clone(),
            manifest.version.clone(),
        );
        #[cfg(windows)]
        let selected = self.selected_material_id() == Some(id);
        #[cfg(not(windows))]
        let selected = false;
        let on = if material { selected } else { r.enabled };
        #[cfg(windows)]
        let (listed, official_mark, preview_sample, update) = {
            let catalog = self.market_catalog(true);
            let entry = catalog
                .as_ref()
                .and_then(|catalog| catalog.entries.iter().find(|entry| entry.id == id));
            let presentation = match entry {
                Some(entry) => entry.presentation.as_ref(),
                None => r.presentation.as_ref(),
            };
            let trusted = presentation.filter(|_| r.official_market);
            (
                entry.is_some(),
                trusted.is_some_and(|meta| meta.official),
                trusted.is_some_and(|meta| meta.sample),
                self.market_update(id),
            )
        };
        #[cfg(windows)]
        let author = market_browse_ui::display_author(&author, official_mark).to_owned();
        let standalone = standalone_settings_page(manifest);
        let paused = !material && !standalone && !module_on;
        // 路径和跳转都按插件清单写明的设置归属，不写死某一页。
        let owner_key = owner_key.as_str();
        let place = owner_label(owner_key).unwrap_or(owner_key);
        let (path, tip) = if material {
            (crate::t!("local_ui.settings_appearance_material").to_owned(), crate::t!("local_ui.open_appearance").to_owned())
        } else if let Some(kind) = appearance {
            (crate::t!("local_ui.settings_appearance", arg0 = kind.label()), crate::t!("local_ui.open_appearance").to_owned())
        } else if standalone {
            (crate::t!("local_ui.settings_name", name = name), crate::t!("local_ui.open_plugin_settings_2").to_owned())
        } else if owner_key == "status" {
            (
                crate::t!("local_ui.pages_place", place = place),
                crate::t!("local_ui.manage_the_plugin_page_and_data_access").to_owned(),
            )
        } else if paused {
            (
                crate::t!("local_ui.pages_place", place = place),
                crate::t!("local_ui.enable_place_in_pages_to_run_this_plugin", place = place),
            )
        } else {
            (crate::t!("local_ui.settings_place", place = place), crate::t!("local_ui.open_settings").to_owned())
        };
        let row_h = if runtime_error.is_some() { 58.0 } else { 42.0 };
        let row_w = ui.available_width();
        ui.allocate_ui_with_layout(
            egui::vec2(row_w, row_h),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
            ui.set_min_height(row_h);
            ui.spacing_mut().item_spacing.x = 12.0;
            plugin_cover(ui, key, 64.0, egui::CornerRadius::same(6), crate::t!("local_ui.no_cover"), !on, || {
                Some(cover.as_ref().map(|cover| cover.bytes().to_vec()).ok_or(()))            });
            #[cfg(windows)]
            let actions_w = if update.is_some() { 152.0 } else { 96.0 };
            #[cfg(not(windows))]
            let actions_w = 96.0;
            let info_w = (ui.available_width() - actions_w).max(80.0);
            ui.allocate_ui_with_layout(
                egui::vec2(info_w, row_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(info_w);
                    ui.spacing_mut().item_spacing.y = 3.0;
                    let text_h = if runtime_error.is_some() { 52.0 } else { 36.0 };
                    ui.add_space(((row_h - text_h) / 2.0).max(0.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let title = egui::RichText::new(&name).size(13.5).strong();
                        #[cfg(windows)]
                        let title = if material {
                            material_name(ui, &name, selected, active_material == Some(id))
                                .size(13.5)
                                .strong()
                        } else {
                            title
                        };
                        ui.add(egui::Label::new(title).truncate())
                            .on_hover_text(format!("{name}\n{author} · v{version}"));
                        let version_color = if revoked { warn_color(ui) } else { muted_color(ui) };
                        let version_label = ui.label(
                            egui::RichText::new(format!("v{version}"))
                                .size(11.0)
                                .color(version_color),
                        );
                        if revoked {
                            version_label.on_hover_text(crate::t!("local_ui.this_version_was_withdrawn"));
                        }
                        #[cfg(windows)]
                        market_browse_ui::show_badge(ui, official_mark, preview_sample);
                    });
                    if retired && !revoked {
                        settings_hint(ui, crate::t!("local_ui.withdrawn_waiting_for_update"));
                    } else if !revoked && owner_key == "pages" && !on {
                        settings_hint(ui, crate::t!("local_ui.enable_to_configure_in_pages"));
                    } else if !revoked && appearance.is_some() && !on {
                        settings_hint(ui, crate::t!("local_ui.enable_to_select_in_appearance"));
                    } else if !revoked {
                        let show_path = |ui: &mut egui::Ui| {
                            if owner_key == "status" && !on {
                                settings_hint(ui, crate::t!("local_ui.enable_to_show_the_page"));
                                false
                            } else {
                                path_button(ui, &path, paused, &tip)
                            }
                        };
                        #[cfg(windows)]
                        let navigate = if has_source {
                            ui.horizontal(|ui| {
                                let label = if self.source_grant(id).is_some() { crate::t!("local_ui.data_access_granted") } else { crate::t!("local_ui.authorize_data_source") };
                                if path_button(ui, label, false, crate::t!("local_ui.manage_data_sources_this_plugin_can_read")) {
                                    self.open_source_dialog(ui, id);
                                }
                                (has_settings || owner_key == "status") && show_path(ui)
                            }).inner
                        } else {
                            show_path(ui)
                        };
                        #[cfg(not(windows))]
                        let navigate = show_path(ui);
                        #[cfg(windows)]
                        if let Some((label, url, time)) = self.source_attribution(id) {
                            ui.horizontal_wrapped(|ui| {
                                let label = crate::t!("local_ui.source_label", label = label);
                                if let Some(url) = url {
                                    ui.hyperlink_to(label, url);
                                } else {
                                    settings_hint(ui, &label);
                                }
                                if let Some(time) = time {
                                    settings_hint(ui, &crate::t!("local_ui.last_fetched", arg0 = time.format("%m-%d %H:%M")));
                                }
                            });
                        }
                        if navigate {
                            if material {
                                *jump = Some(SettingsNavigation::Tab(crate::extras::SETTINGS_TAB_APPEARANCE));
                            } else if paused {
                                *jump = Some(SettingsNavigation::Tab(crate::extras::SETTINGS_TAB_PAGES));
                            } else if standalone || (on && has_settings) {
                                *jump = Some(SettingsNavigation::Plugin(id.to_owned()));
                            } else {
                                *jump = Some(SettingsNavigation::Tab(owner_settings_tab(owner_key)));
                            }
                        }
                    }
                    if let Some(e) = &runtime_error {
                        settings_hint(ui, &crate::t!("local_ui.refresh_failed_e", e = e));
                    }
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                #[cfg(windows)]
                ui.menu_button(egui::RichText::new("···").color(muted_color(ui)), |ui| {
                    let storage = self.records.get(id).and_then(|record| record.package.as_ref())
                        .is_some_and(|package| package.manifest.has_capability("storage"));
                    if storage && ui.button(crate::t!("local_ui.export_data")).clicked() {
                        match crate::system::pick_folder_for(crate::t!("local_ui.choose_the_plugin_backup_folder")) {
                            Ok(Some(folder)) => self.notice = match self.export_storage(id, &folder) {
                                Ok(path) => crate::t!("local_ui.data_exported_to", arg0 = path.display()),
                                Err(error) => error.to_string(),
                            },
                            Ok(None) => {}
                            Err(_) => self.notice = crate::t!("local_ui.unable_to_select_a_backup_folder").into(),
                        }
                        ui.close();
                    }
                    if storage && ui.button(crate::t!("local_ui.import_data")).on_hover_text(crate::t!("local_ui.importing_replaces_this_plugin_s_private_dat")).clicked() {
                        match crate::system::pick_files_for(crate::t!("local_ui.choose_the_plugin_data_backup_to_import"), false) {
                            Ok(files) => if let Some(path) = files.first() {
                                self.notice = self.import_storage(id, path).map_or_else(
                                    |error| error.to_string(), |_| crate::t!("local_ui.plugin_data_imported").into());
                            },
                            Err(_) => self.notice = crate::t!("local_ui.unable_to_select_a_backup_file").into(),
                        }
                        ui.close();
                    }
                    if has_source && ui.button(crate::t!("local_ui.manage_data_sources")).clicked() {
                        self.open_source_dialog(ui, id);
                        ui.close();
                    }
                    if (listed || runtime_error.is_some()) && ui.button(crate::t!("local_ui.view_details")).clicked() {
                        market_browse_ui::select_detail(ui, id);
                        ui.close();
                    }
                    if ui.button(crate::t!("local_ui.report_issue")).clicked() {
                        request_plugin_feedback(ui, id, &name, &version);
                        ui.close();
                    }
                    if ui.button(crate::t!("local_ui.uninstall")).clicked() {
                        self.pending = Some(id.to_owned());
                        ui.close();
                    }
                });
                #[cfg(not(windows))]
                if ui.add(egui::Button::new(crate::t!("local_ui.uninstall")).frame(false)).clicked() {
                    self.pending = Some(id.to_owned());
                }
                if !revoked && plugin_switch(ui, id, on, if on { crate::t!("local_ui.disable_plugin") } else { crate::t!("local_ui.enable_plugin") }) {
                    if material {
                        #[cfg(windows)]
                        if self.request_material(ui, (!selected).then_some(id)) && !selected {
                            *jump = Some(SettingsNavigation::Tab(crate::extras::SETTINGS_TAB_APPEARANCE));
                        }
                    } else {
                        self.notice = self
                            .enable(id, !on)
                            .err()
                            .map(|e| e.to_string())
                            .unwrap_or_default();
                        if self.notice.is_empty() {
                            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
                        }
                    }
                }
                #[cfg(windows)]
                if let Some((official, latest)) = &update {
                    let response = ui
                        .add_enabled(!self.market_busy(), market_button(ui, crate::t!("local_ui.update")))
                        .on_hover_text(crate::t!("local_ui.update_to_v_latest_and_keep_your_settings", latest = latest));
                    if response.clicked() {
                        self.notice = self
                            .market_action(*official, id)
                            .err()
                            .map(|e| e.to_string())
                            .unwrap_or_default();
                    }
                }
            });
            },
        );
    }

    #[cfg(windows)]
    fn open_source_dialog(&self, ui: &egui::Ui, id: &str) {
        let url = match self.source_grant(id) {
            Some(SourceGrant::Loopback(url) | SourceGrant::Https { url }) => url.clone(),
            _ => self.records[id]
                .package
                .as_ref()
                .and_then(|package| package.manifest.loopback_default_url.clone())
                .or_else(|| self.records[id].network().and_then(|network| network.url.clone()))
                .unwrap_or_default(),
        };
        let mut dialog = SourceDialog {
            plugin: id.to_owned(), url, network: self.records[id].network().cloned(),
            secrets: BTreeMap::new(), error: String::new(), result: None,
        };
        dialog.load_secrets(self.source_grant(id).is_some());
        ui.data_mut(|data| {
            data.insert_temp(egui::Id::unique(SOURCE_DIALOG), dialog);
        });
    }

    #[cfg(windows)]
    fn source_dialog(&mut self, ui: &mut egui::Ui) {
        use crate::extras::{settings_modal_frame, settings_modal_title};
        let key = egui::Id::unique(SOURCE_DIALOG);
        let Some(mut dialog) = ui.data(|data| data.get_temp::<SourceDialog>(key)) else { return; };
        let plugin = dialog.plugin.clone();
        let id = &plugin;
        let Some(kind) = self.source_kind(id) else {
            ui.data_mut(|data| data.remove::<SourceDialog>(key));
            return;
        };
        let name = &self.records[id].package.as_ref().unwrap().manifest.name;
        let grant = self.source_grant(id);
        let network = self.records[id].network().cloned();
        let same_scope = match (dialog.network.as_ref(), network.as_ref()) {
            (Some(before), Some(after)) => before.same_authorization(after),
            (None, None) => true,
            _ => false,
        };
        if !same_scope {
            self.open_source_dialog(ui, id);
            return;
        }
        let ctx = ui.ctx().clone();
        let mut pick = false;
        let mut approve = false;
        let mut revoke = false;
        let modal = egui::Modal::new(key.with("window"))
            .frame(settings_modal_frame(&ctx))
            .backdrop_color(Color32::from_black_alpha(110))
            .show(&ctx, |ui| {
                ui.set_width(395.0);
                settings_apply_style(ui);
                let mut close = settings_modal_title(ui, crate::t!("local_ui.read_only_data_sources"));
                ui.add(egui::Label::new(name).truncate());
                settings_hint(ui, crate::t!("local_ui.refreshes_while_the_plugin_and_its_page_are"));
                if let Some(grant) = grant {
                    ui.colored_label(ok_color(ui), egui::RichText::new(dialog.result.unwrap_or(crate::t!("local_ui.authorized"))).strong());
                    let target = match grant {
                        SourceGrant::File(path) => path.to_string_lossy(),
                        SourceGrant::Loopback(url) | SourceGrant::Https { url } => url.as_str().into(),
                        SourceGrant::HttpsSources { hosts, .. } => hosts.join("、").into(),
                    };
                    ui.add(egui::Label::new(target.as_ref()).truncate()).on_hover_text(target.as_ref());
                } else if let Some(result) = dialog.result {
                    settings_hint(ui, result);
                }
                match kind {
                    SourceKind::File => {
                        pick = ui.button(if grant.is_some() { crate::t!("local_ui.change_file") } else { crate::t!("local_ui.choose_and_authorize_a_file") }).clicked();
                        settings_hint(ui, crate::t!("local_ui.reads_one_local_utf_8_file_you_select"));
                    }
                    SourceKind::Loopback => {
                        ui.add(egui::TextEdit::singleline(&mut dialog.url)
                            .char_limit(2048).desired_width(385.0)
                            .hint_text("http://127.0.0.1:8080/status"));
                        approve = ui.add_enabled(!dialog.url.trim().is_empty(),
                            egui::Button::new(if grant.is_some() { crate::t!("local_ui.update_access") } else { crate::t!("local_ui.grant_access_to_this_address") })).clicked();
                        settings_hint(ui, crate::t!("local_ui.get_requests_are_sent_only_to_the_local_addr"));
                    }
                    SourceKind::Https => {
                        let network = network.as_ref().unwrap();
                        let multiple = network.sources.is_some();
                        if !multiple {
                            ui.add(egui::TextEdit::singleline(&mut dialog.url)
                                .char_limit(2048).desired_width(385.0).hint_text("https://"));
                        }
                        settings_hint(ui, &crate::t!("local_ui.allowed_domains", arg0 = network.hosts.join("、")));
                        egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 245.0).clamp(100.0, 440.0))
                            .show(ui, |ui| source_credentials_ui(ui, network, &mut dialog));
                        let has_credentials = !dialog.secrets.is_empty();
                        if grant.is_none() || !multiple || has_credentials {
                            let label = if grant.is_some() { crate::t!("local_ui.update_access") }
                                else if multiple { crate::t!("local_ui.grant_access_to_these_sources") }
                                else { crate::t!("local_ui.grant_access_to_this_address") };
                            approve = ui.add_enabled((multiple || !dialog.url.trim().is_empty())
                                && (network.credential.is_none() || dialog.secrets.get("").is_some_and(|input| !input.value.is_empty()))
                                && (network.credentials.is_none() || grant.is_none() || dialog.secrets.values().any(|input| input.clear || !input.value.is_empty())),
                                egui::Button::new(egui::RichText::new(label).color(Color32::WHITE))
                                    .fill(plugin_accent(ui))).clicked();
                        }
                    }
                }
                if !dialog.error.is_empty() {
                    ui.colored_label(warn_color(ui), &dialog.error);
                }
                ui.horizontal(|ui| {
                    if grant.is_some() {
                        revoke = ui.button(crate::t!("local_ui.revoke_access")).clicked();
                    }
                    let label = if grant.is_some() || dialog.result.is_some() { crate::t!("local_ui.done") } else { crate::t!("local_ui.cancel") };
                    close |= ui.button(label).clicked();
                });
                close
            });
        let changed = if pick {
            match crate::system::pick_files_for(crate::t!("local_ui.choose_a_local_file_to_authorize"), false) {
                Ok(paths) => paths.first().map(|path| source_read::grant_file(path).map(Some)),
                Err(error) => Some(Err(error.to_string())),
            }
        } else if approve {
            Some(match &network {
                Some(network) => network.grant(&dialog.url).map(Some).map_err(|err| err.to_string()),
                None => source_read::grant_url(&dialog.url).map(Some),
            })
        } else if revoke {
            Some(Ok(None))
        } else {
            None
        };
        if let Some(changed) = changed {
            let draft = self.drafts.get(id).cloned();
            dialog.result = None;
            dialog.error = changed.and_then(|grant| {
                if approve && kind == SourceKind::Https {
                    self.set_source_secrets(id, grant, dialog.changes())
                } else {
                    self.set_source_grant(id, grant)
                }.map_err(|err| err.to_string())
            }).err().unwrap_or_default();
            if dialog.error.is_empty() {
                if let Some(draft) = draft {
                    self.drafts.insert(id.clone(), draft);
                }
                dialog.load_secrets(!revoke);
                dialog.result = Some(if revoke { crate::t!("local_ui.access_revoked") } else { crate::t!("local_ui.access_granted") });
                if revoke {
                    dialog.url = network.and_then(|network| network.url).unwrap_or_default();
                }
            }
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
        if modal.inner || modal.should_close() {
            ui.data_mut(|data| data.remove::<SourceDialog>(key));
        } else {
            ui.data_mut(|data| data.insert_temp(key, dialog));
        }
    }

    /// 重启检查没通过的记录：插件已暂停运行，可以从集市重装或移除记录。
    fn invalid_row(&mut self, ui: &mut egui::Ui, id: &str) {
        let row_w = ui.available_width();
        ui.allocate_ui_with_layout(
            egui::vec2(row_w, 42.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
            ui.set_min_height(42.0);
            ui.spacing_mut().item_spacing.x = 12.0;
            plugin_cover(
                ui,
                egui::Id::unique(("invalid", id)),
                64.0,
                egui::CornerRadius::same(6),
                crate::t!("local_ui.unable_to_read"),
                false,
                || Some(Err(())),
            );
            let info_w = (ui.available_width() - 170.0).max(80.0);
            ui.allocate_ui_with_layout(
                egui::vec2(info_w, 40.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(info_w);
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.add(egui::Label::new(egui::RichText::new(id).size(13.5).strong()).truncate());
                    settings_hint(ui, crate::t!("local_ui.the_install_record_failed_validation_the_plu"));
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(crate::t!("local_ui.remove_record")).frame(false)).clicked() {
                    self.notice = self
                        .remove_invalid(id)
                        .err()
                        .map(|e| e.to_string())
                        .unwrap_or_default();
                }
                #[cfg(windows)]
                {
                    let listed = self
                        .market_catalog(true)
                        .is_some_and(|catalog| catalog.entries.iter().any(|entry| entry.id == id));
                    if listed
                        && ui
                            .add_enabled(!self.market_busy(), market_button(ui, crate::t!("local_ui.reinstall")))
                            .on_hover_text(crate::t!("local_ui.reinstall_from_the_market_with_default_setti"))
                            .clicked()
                    {
                        self.notice = self
                            .market_action(true, id)
                            .err()
                            .map(|e| e.to_string())
                            .unwrap_or_default();
                    }
                }
            });
            },
        );
    }

    /// 卸载确认：二选一，每项写明后果。
    fn uninstall_dialog(&mut self, ui: &mut egui::Ui) {
        use crate::extras::{settings_modal_frame, settings_modal_title};
        let Some(id) = self.pending.clone() else {
            return;
        };
        let Some(name) = self
            .records
            .get(&id)
            .and_then(|record| record.package.as_ref())
            .map(|package| package.manifest.name.clone())
        else {
            self.pending = None;
            return;
        };
        let ctx = ui.ctx().clone();
        let mut choice = None;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("plugin-uninstall"))
            .frame(settings_modal_frame(&ctx))
            .backdrop_color(Color32::from_black_alpha(110))
            .show(&ctx, |ui| {
                ui.set_width(360.0);
                settings_apply_style(ui);
                close = settings_modal_title(ui, &crate::t!("local_ui.uninstall_name", name = name));
                settings_hint(ui, crate::t!("local_ui.uninstall_stops_the_plugin_and_removes_its_f"));
                ui.add_space(4.0);
                if option_card(ui, crate::t!("local_ui.keep_data"), crate::t!("local_ui.keep_settings_and_data_for_a_future_reinstal"), false) {
                    choice = Some(true);
                }
                if option_card(ui, crate::t!("local_ui.delete_data"), crate::t!("local_ui.permanently_delete_plugin_settings_and_data"), true) {
                    choice = Some(false);
                }
                ui.add_space(4.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close |= ui.button(crate::t!("local_ui.cancel")).clicked();
                });
            });
        if let Some(keep) = choice {
            self.notice = self
                .uninstall(&id, keep)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
            if self.notice.is_empty() {
                forget_covers(ui);
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            }
            self.pending = None;
        } else if close || modal.should_close() {
            self.pending = None;
        }
    }

    /// 开发者工具弹窗。导入测试集市目录成功后返回真，界面切到本地测试集市。
    #[cfg(windows)]
    fn developer_dialog(&mut self, ui: &mut egui::Ui) -> bool {
        use crate::extras::{settings_modal_frame, settings_modal_title};
        let key = egui::Id::unique("plugin-developer-tools");
        if !ui.data(|data| data.get_temp::<bool>(key)).unwrap_or(false) {
            return false;
        }
        let author_key = key.with("author");
        let mut author = ui.data_mut(|data| {
            data.remove_temp::<plugin_author_ui::AuthorTools>(author_key)
                .unwrap_or_default()
        });
        let ctx = ui.ctx().clone();
        let mut close = false;
        let mut local = false;
        let mut market = false;
        let mut author_action = None;
        let mut watching = self.watch_files_enabled();
        let logs = self.devtools.logs.snapshot();
        let modal = egui::Modal::new(key.with("modal"))
            .frame(settings_modal_frame(&ctx))
            .backdrop_color(Color32::from_black_alpha(110))
            .show(&ctx, |ui| {
                ui.set_width(360.0);
                settings_apply_style(ui);
                if author.creating() {
                    close = settings_modal_title(ui, crate::t!("local_ui.create_from_template"));
                    author_action = author.form(ui);
                    return;
                }
                close = settings_modal_title(ui, crate::t!("local_ui.developer_tools"));
                settings_hint(ui, crate::t!("local_ui.test_plugins_locally_local_installs_are_outs"));
                ui.add_space(4.0);
                author_action = author.menu(ui, &mut watching, &logs);
                ui.add_space(4.0);
                local = option_card(
                    ui,
                    crate::t!("local_ui.install_local_plugin"),
                    crate::t!("local_ui.select_plugin_json_from_the_development_fold"),
                    false,
                );
                market = option_card(
                    ui,
                    crate::t!("local_ui.import_test_catalog"),
                    crate::t!("local_ui.choose_catalog_json_then_select_local_testin"),
                    false,
                );
                ui.add_space(4.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close |= ui.button(crate::t!("local_ui.close")).clicked();
                });
            });
        let mut opened = false;
        if watching != self.watch_files_enabled() {
            self.set_watch_files(watching);
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
        if let Some(action) = author_action {
            author.run(action);
            if let Some(dir) = author.created_dir() {
                let dir = dir.to_path_buf();
                ui.data_mut(|data| data.insert_temp(plugin_guide_ui::template_dir_id(), dir));
            }
            ctx.request_repaint();
        }
        if local {
            match crate::system::pick_files_for(crate::t!("local_ui.choose_the_local_plugin_json"), false) {
                Ok(paths) => {
                    if let Some(path) = paths.first() {
                        self.notice = match self.install(path) {
                            Ok(()) => {
                                forget_covers(ui);
                                crate::t!("local_ui.installed_enable_the_plugin_to_run_it").into()
                            }
                            Err(e) => e.to_string(),
                        };
                    }
                }
                Err(e) => self.notice = e.to_string(),
            }
        }
        if market {
            match crate::system::pick_files_for(crate::t!("local_ui.choose_the_test_catalog_json"), false) {
                Ok(paths) => {
                    if let Some(path) = paths.first() {
                        match self.set_market_catalog(path) {
                            Ok(()) => {
                                forget_covers(ui);
                                self.notice.clear();
                                opened = true;
                            }
                            Err(e) => self.notice = e.to_string(),
                        }
                    }
                }
                Err(e) => self.notice = e.to_string(),
            }
        }
        if local || market || close || modal.should_close() {
            ui.data_mut(|data| data.remove::<bool>(key));
        } else {
            ui.data_mut(|data| data.insert_temp(author_key, author));
        }
        opened
    }

    #[cfg(windows)]
    fn request_material(&mut self, ui: &egui::Ui, id: Option<&str>) -> bool {
        if let Some(id) = id.filter(|id| !self.material_permission_granted(id)) {
            ui.data_mut(|data| {
                data.insert_temp(egui::Id::unique("settings-material-permission"), id.to_owned())
            });
            return false;
        }
        material_changed(ui, self.activate_material(id, false))
    }

    #[cfg(windows)]
    fn confirm_material_permission(&mut self, ui: &egui::Ui) -> bool {
        use crate::extras::{
            settings_apply_style, settings_hint, settings_modal_frame, settings_modal_title,
        };
        let key = egui::Id::unique("settings-material-permission");
        let Some(id) = ui.data(|data| data.get_temp::<String>(key)) else {
            return false;
        };
        let Some(package) = self.records.get(&id).and_then(Record::material_package) else {
            ui.data_mut(|data| data.remove::<String>(key));
            return false;
        };
        let ctx = ui.ctx();
        let mut close = false;
        let mut allow = false;
        let modal = egui::Modal::new(key.with("modal"))
            .frame(settings_modal_frame(ctx))
            .backdrop_color(egui::Color32::from_black_alpha(110))
            .show(ctx, |ui| {
                ui.set_width(360.0);
                settings_apply_style(ui);
                close = settings_modal_title(ui, crate::t!("local_ui.allow_the_material_to_capture_the_screen"));
                ui.add(
                    egui::Label::new(egui::RichText::new(&package.manifest.name).strong()).wrap(),
                );
                settings_hint(ui, CAPTURE_PERMISSION);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    close |= ui.button(crate::t!("local_ui.cancel")).clicked();
                    allow = ui.button(crate::t!("local_ui.allow_and_enable")).clicked();
                });
            });
        if allow || close || modal.should_close() {
            ui.data_mut(|data| data.remove::<String>(key));
        }
        allow && material_changed(ui, self.activate_material(Some(&id), true))
    }

    #[cfg(windows)]
    pub(crate) fn material_settings(
        &mut self,
        ui: &mut egui::Ui,
        active: Option<&str>,
        // `Some(true)` 当前材质接管整套外观（皮肤选择隐藏）；`Some(false)` 仅外圈叠加；
        // `None` 未选材质。用于在材质行下方给出对应的说明。
        takes_over: Option<bool>,
    ) -> bool {
        if !self.records.values().any(|record| record.material_package().is_some()) {
            self.confirm_material_permission(ui);
            return false;
        }
        let selected = self.selected_material_id().map(str::to_owned);
        let mut choice = selected.clone();
        let title = selected.as_deref().map_or_else(
            || egui::RichText::new(crate::t!("local_ui.none")),
            |id| {
                material_name(
                    ui,
                    &self.records[id].package.as_ref().unwrap().manifest.name,
                    true,
                    active == Some(id),
                )
            },
        );
        settings_control_row(ui, crate::t!("local_ui.material"), 68.0, |ui| {
            let combo = egui::ComboBox::from_id_salt("appearance-material")
                .selected_text(title)
                .width(ui.available_width().min(220.0))
                .truncate()
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut choice, None, crate::t!("local_ui.none"));
                    for (id, record) in &self.records {
                        if let Some(package) = record.material_package() {
                            ui.selectable_value(
                                &mut choice,
                                Some(id.clone()),
                                &package.manifest.name,
                            );
                        }
                    }
                })
                .response;
            if selected.is_some() {
                plugin_tag(ui);
            }
            combo
        });
        if choice != selected {
            self.request_material(ui, choice.as_deref());
        }
        self.confirm_material_permission(ui);
        material_error(ui);
        // 定制版把市场 WGSL 材质自动转译为 D3D11，直接在 D3D11 栈上渲染。
        material_translation_hint(ui);
        if let Some(takes_over) = takes_over {
            settings_hint(ui, if takes_over {
                crate::tr!(
                    "当前材质接管整套外观，皮肤处显示为「材质皮肤」；切换其它皮肤会停用材质并恢复。",
                    "This material takes over the whole appearance and is shown as the Material skin. Picking another skin disables the material and restores that skin."
                )
            } else {
                crate::tr!(
                    "此材质只叠加外圈特效，岛体外观仍使用上方皮肤。",
                    "This material only adds an outer effect; the skin above still controls the island body."
                )
            });
        }

        let Some(id) = self.selected_material_id().map(str::to_owned) else {
            return false;
        };
        let record = &self.records[&id];
        let fields = &record.material_package().unwrap().manifest.settings;
        let mut changes = Vec::new();
        for field in fields {
            let (Some(min), Some(max), Some(step)) = (field.min, field.max, field.step) else {
                continue;
            };
            let precision = field.precision.map_or_else(
                || {
                    step.to_string()
                        .split_once('.')
                        .map_or(0, |(_, fraction)| fraction.len())
                },
                usize::from,
            );
            let mut value = record
                .values
                .get(&field.key)
                .unwrap_or(&field.default)
                .parse::<f32>()
                .unwrap_or(min);
            let original = f64::from(value);
            let changed = ui
                .push_id((&id, &field.key), |ui| {
                    ui.horizontal(|ui| {
                        let label_width = (ui.available_width() - 180.0).max(56.0);
                        ui.add_sized(
                            [label_width, 24.0],
                            egui::Label::new(&field.label).truncate(),
                        )
                        .on_hover_text(&field.label);
                        ui.spacing_mut().slider_width =
                            (ui.available_width() - 65.0).clamp(54.0, 135.0);
                        ui.add(
                            egui::Slider::new(&mut value, min..=max)
                                .clamping(egui::SliderClamping::Edits)
                                .step_by(f64::from(step))
                                .suffix(field.unit.as_deref().unwrap_or_default())
                                .custom_formatter(move |number, _| format!("{number:.precision$}"))
                                .custom_parser(move |input| {
                                    if input == format!("{original:.precision$}") {
                                        Some(original)
                                    } else {
                                        input
                                            .chars()
                                            .filter(|c| !c.is_whitespace())
                                            .map(|c| if c == '−' { '-' } else { c })
                                            .collect::<String>()
                                            .parse()
                                            .ok()
                                    }
                                }),
                        )
                        .changed()
                    })
                    .inner
                })
                .inner;
            if changed {
                changes.push((field.key.clone(), value.clamp(min, max)));
            }
        }
        for (key, value) in changes {
            material_changed(ui, self.set_material_parameter(&id, &key, value));
        }
        false
    }

    pub(crate) fn standalone_settings_pages(&self) -> impl Iterator<Item = (&str, &str)> {
        self.records.iter().filter_map(|(id, record)| {
            let manifest = &record.package.as_ref()?.manifest;
            (record.enabled && standalone_settings_page(manifest))
                .then_some((id.as_str(), manifest.name.as_str()))
        })
    }

    pub(crate) fn settings_destination(&mut self, id: &str) -> Option<usize> {
        let record = self.records.get(id)?;
        let manifest = &record.package.as_ref()?.manifest;
        self.focus = (record.enabled && manifest.has_settings_content())
            .then(|| id.to_owned());
        (record.enabled || manifest.owner != "status").then(|| owner_settings_tab(&manifest.owner))
    }

    pub(crate) fn standalone_settings(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(record) = self.records.get(id) else {
            return;
        };
        let Some(manifest) = record.package.as_ref().map(|package| &package.manifest) else {
            return;
        };
        if !record.enabled {
            settings_hint(ui, crate::t!("local_ui.plugin_disabled_enable_it_under_plugins_inst"));
            return;
        }
        if standalone_settings_page(manifest) {
            let on = !record.status_page_disabled;
            let switch_id = format!("{id}:status-page");
            let title = crate::t!("local_ui.enable", arg0 = manifest.name);
            let mut switched = false;
            settings_card(ui, |ui| {
                switched = plugin_setting_switch_row(
                    ui,
                    &switch_id,
                    &title,
                    crate::t!("local_ui.turning_this_off_hides_the_page_and_pauses_b"),
                    on,
                    false,
                );
            });
            if switched {
                let draft = self.drafts.remove(id);
                if let Err(error) = self.set_status_page_enabled(id, !on) {
                    self.notice = error.to_string();
                }
                if let Some(draft) = draft {
                    self.drafts.insert(id.to_owned(), draft);
                }
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            }
        } else if record.status_page_disabled {
            settings_hint(ui, crate::t!("local_ui.island_page_hidden_enable_it_under_pages"));
        }
        ui.push_id(id, |ui| self.settings_form(ui, id));
        if !self.notice.is_empty() {
            settings_hint(ui, &self.notice);
        }
        #[cfg(windows)]
        self.source_dialog(ui);
    }

    pub(crate) fn status_page_settings(&mut self, ui: &mut egui::Ui, id: &str) -> Option<SettingsNavigation> {
        let (_, name, _, page_on) = self.independent_status_page_preferences()
            .find(|(plugin, _, enabled, _)| *plugin == id && *enabled)?;
        let name = name.to_owned();
        let manifest = &self.records[id].package.as_ref().unwrap().manifest;
        let configurable = standalone_settings_page(manifest);
        let hidden = self.status_page_settings_hidden(id);
        let description = crate::t!("local_ui.turning_this_off_hides_the_page_and_pauses_b_2");
        ui.vertical(|ui| {
            let (switched, visibility_changed, jumped, settings) = ui.horizontal(|ui| {
                let open_width = 42.0;
                let settings_width = 58.0;
                let text_width = ui.available_width() - open_width - SETTINGS_SWITCH_W - PAGE_VISIBILITY_ACTION_WIDTH - settings_width
                    - 4.0 * ui.spacing().item_spacing.x;
                let action = |ui: &mut egui::Ui, label: &str, width: f32, shown: bool| {
                    if !shown {
                        ui.allocate_space(egui::vec2(width, 26.0));
                        return false;
                    }
                    ui.add_sized([width, 26.0], egui::Button::new(egui::RichText::new(label).size(12.0)).frame(false)).clicked()
                };
                ui.vertical(|ui| {
                    ui.set_width(text_width.max(0.0));
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal(|ui| {
                        ui.scope(|ui| {
                            let badge_width = if configurable { 0.0 } else { 44.0 };
                            ui.set_max_width((ui.available_width() - badge_width).max(0.0));
                            let title = egui::RichText::new(name.as_str()).size(13.0)
                                .color(color(ui.ctx(), Color32::WHITE, Color32::from_rgb(30, 34, 41)));
                            ui.add(egui::Label::new(title).truncate()).on_hover_text(name.as_str());
                        });
                        if !configurable { plugin_tag(ui); }
                    });
                    let hint = egui::RichText::new(description).size(11.5)
                        .color(color(ui.ctx(), Color32::from_gray(185), Color32::from_gray(82)));
                    ui.add(egui::Label::new(hint).truncate()).on_hover_text(description);
                });
                let jumped = action(ui, crate::t!("local_ui.open"), open_width, page_on);
                let switched = plugin_switch_sized(ui, id, page_on, &name, egui::vec2(SETTINGS_SWITCH_W, 20.0));
                let visibility_changed = if configurable {
                    page_visibility_action(ui, page_on, hidden, true)
                } else {
                    ui.allocate_space(egui::vec2(PAGE_VISIBILITY_ACTION_WIDTH, 26.0));
                    false
                };
                let settings = action(ui, crate::t!("local_ui.settings_2"), settings_width, configurable);
                (switched, visibility_changed, jumped, settings)
            }).inner;
            let change = if switched { Some((!page_on, false)) }
                else if visibility_changed { Some((false, !hidden)) }
                else { None };
            let error_id = ui.make_persistent_id(("status-page-preference-error", id));
            if let Some((on, hidden)) = change {
                let error = self.set_status_page_display(id, on, hidden)
                    .err().map(|e| e.to_string()).unwrap_or_default();
                ui.data_mut(|data| data.insert_temp(error_id, error));
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            }
            if let Some(error) = ui.data(|data| data.get_temp::<String>(error_id)).filter(|s| !s.is_empty()) {
                settings_hint(ui, &error);
            }
            if settings { Some(SettingsNavigation::Plugin(id.to_owned())) }
            else if jumped { Some(SettingsNavigation::OpenStatus(id.to_owned())) }
            else { None }
        }).inner
    }

    /// 插件设置显示在所属设置页，标题旁带「插件」小标。从「已安装」点路径过来时，
    /// 滚到这张卡并用描边闪一下。
    pub fn settings(&mut self, ui: &mut egui::Ui, owner: &str, module_on: bool) {
        if !module_on {
            return;
        }
        let ids: Vec<_> = self
            .records
            .iter()
            .filter(|(_, r)| {
                r.enabled
                    && r.package.as_ref().is_some_and(|p| {
                        p.manifest.owner == owner && p.manifest.has_settings_content()
                    })
            })
            .map(|(id, _)| id.clone())
            .collect();
        if ids.is_empty() {
            return;
        }
        let now = ui.input(|input| input.time);
        let flash_id = egui::Id::unique("plugin-settings-flash");
        for id in ids {
            ui.push_id(&id, |ui| {
                let card = ui.scope(|ui| {
                    ui.add_space(6.0);
                    let collapsible = id == "daozai.days";
                    let fold = ui.make_persistent_id("owner-settings-expanded");
                    let focused = self.focus.as_deref() == Some(&id);
                    let mut open = !collapsible || focused
                        || ui.data(|data| data.get_temp::<bool>(fold)).unwrap_or(false);
                    let header = ui.scope(|ui| {
                        let mut draw = |ui: &mut egui::Ui| {
                            ui.horizontal(|ui| {
                                ui.strong(&self.records[&id].package.as_ref().unwrap().manifest.name);
                                plugin_tag(ui);
                                if collapsible {
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.button(if open { "收起" } else { crate::t!("local_ui.show_settings") }).clicked() {
                                            open = !open;
                                        }
                                    });
                                }
                            });
                        };
                        if collapsible { settings_card(ui, draw); }
                        else { draw(ui); }
                    }).response;
                    if focused {
                        header.scroll_to_me(Some(egui::Align::Min));
                        self.focus = None;
                        ui.data_mut(|data| data.insert_temp(flash_id, (id.clone(), now)));
                    }
                    if collapsible {
                        ui.data_mut(|data| data.insert_temp(fold, open));
                    }
                    if open {
                        self.settings_form(ui, &id);
                    }
                });
                let flash = ui
                    .data(|data| data.get_temp::<(String, f64)>(flash_id))
                    .filter(|(flashed, _)| *flashed == id);
                if let Some((_, start)) = flash {
                    let age = (now - start) as f32;
                    let strength = if age < 0.7 { 1.0 } else { (1.0 - (age - 0.7) / 1.1).max(0.0) };
                    if strength > 0.0 {
                        let accent = plugin_accent(ui);
                        ui.painter().rect_stroke(
                            card.response.rect,
                            10.0,
                            egui::Stroke::new(2.0, accent.gamma_multiply(strength)),
                            egui::StrokeKind::Outside,
                        );
                        ui.ctx().request_repaint();
                    } else {
                        ui.data_mut(|data| data.remove::<(String, f64)>(flash_id));
                    }
                }
            });
        }
        if !self.notice.is_empty() {
            settings_hint(ui, &self.notice);
        }
        #[cfg(windows)]
        self.source_dialog(ui);
    }

    fn settings_form(&mut self, ui: &mut egui::Ui, id: &str) {
        let record = &self.records[id];
        let package = record.package.as_ref().unwrap();
        let manifest = &package.manifest;
        let has_settings = manifest.has_settings();
        let supports_pinned = self.pinned_name(id).is_some();
        #[cfg(windows)]
        let device_use = manifest.declares_device_use().then(|| self.device_use_granted(id));
        #[cfg(windows)]
        let codex_tasks = manifest.has_capability("codex.tasks").then(|| self.codex_tasks_granted(id));
        let standalone = standalone_settings_page(manifest);
        let grouped = id == "daozai.days" || standalone;
        let mut sections = std::collections::BTreeMap::<_, Vec<_>>::new();
        for field in &manifest.settings {
            sections.entry(settings_section(id, &field.key)).or_default().push(field);
        }
        let drafts = self.drafts.entry(id.to_owned()).or_insert_with(|| record.values.clone());
        let mut submit = false;
        #[cfg(windows)]
        let mut authorize = false;
        for ((section, heading), fields) in sections {
            if grouped {
                settings_label(ui, heading);
            }
            settings_card(ui, |ui| {
                for (index, field) in fields.into_iter().enumerate() {
                    if grouped && index > 0 {
                        ui.separator();
                    }
                    if id == "daozai.days" && field.key == "pinned_day" {
                        let days = drafts.get("days").and_then(|value| serde_json::from_str::<Vec<Values>>(value).ok())
                            .unwrap_or_default();
                        let value = drafts.entry(field.key.clone()).or_insert_with(|| field.default.clone());
                        script_settings_ui::day_pin_row(ui, field, value, &days);
                    } else {
                        let value = drafts.entry(field.key.clone()).or_insert_with(|| field.default.clone());
                        submit |= script_settings_ui::field_row(ui, id, field, value);
                    }
                }
                match (id, section) {
                    ("daozai.gold", 2) => settings_hint(ui, crate::t!("local_ui.enter_0_to_turn_off_the_alert")),
                    ("daozai.live-pay", 1) => settings_hint(ui, crate::t!("local_ui.enter_0_to_leave_monthly_pay_unset")),
                    _ => {}
                }
            });
        }
        if manifest.settings_info.is_some() {
            settings_card(ui, |ui| settings_info::show(ui, package));
        }
        #[cfg(windows)]
        if record.source_kind().is_some() {
            settings_label(ui, crate::t!("local_ui.data_source"));
            settings_card(ui, |ui| {
                let label = manifest.attribution.as_ref().map_or(crate::t!("local_ui.read_only_data_sources"), |source| source.label.as_str());
                ui.horizontal(|ui| {
                    if let Some(url) = manifest.attribution.as_ref().and_then(|source| source.url.as_deref()) {
                        ui.hyperlink_to(label, url);
                    } else {
                        ui.label(label);
                    }
                    if record.source_grant().is_some() {
                        ui.colored_label(ok_color(ui), crate::t!("local_ui.authorized"));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        authorize = ui.button(if record.source_grant().is_some() {
                            crate::t!("local_ui.manage_access")
                        } else {
                            crate::t!("local_ui.authorize_source")
                        }).clicked();
                    });
                });
                if record.source_grant().is_some() && record.network().is_some() {
                    match self.source_fetch.get(id) {
                        Some(fetch) if fetch.last_success.is_some() => {
                            let time = fetch.last_success.as_ref().unwrap();
                            settings_hint(ui, &crate::t!("local_ui.last_read", arg0 = time.format("%m-%d %H:%M")));
                        }
                        Some(_) => { ui.colored_label(warn_color(ui), crate::t!("local_ui.no_data_received_yet")); }
                        None if record.enabled && !record.status_page_disabled => settings_hint(ui, crate::t!("local_ui.waiting_for_data")),
                        None => {}
                    }
                }
                if let Some(min) = record.network().and_then(|network| network.min_refresh_seconds) {
                    ui.separator();
                    let draft = drafts.entry(source_https::REFRESH_FIELD.into())
                        .or_insert_with(|| record.refresh_interval().as_secs().to_string());
                    let mut seconds = draft.parse::<u32>().unwrap_or(min);
                    settings_control_row(ui, crate::t!("local_ui.refresh_interval"), 80., |ui| {
                        ui.add_sized([105.0, 27.0], egui::DragValue::new(&mut seconds)
                            .range(min..=source_https::MAX_REFRESH_SECONDS).suffix(crate::t!("local_ui.sec")))
                    });
                    *draft = seconds.to_string();
                }
            });
        }
        #[cfg(windows)]
        if authorize {
            self.open_source_dialog(ui, id);
        }
        #[cfg(windows)]
        if device_use.is_some() || codex_tasks.is_some() {
            settings_label(ui, crate::t!("local_ui.plugin_permissions"));
            settings_card(ui, |ui| {
                if let Some(granted) = device_use {
                    if plugin_setting_switch_row(ui, "device-use-grant", crate::t!("local_ui.device_activity"),
                        crate::t!("local_ui.request_camera_and_microphone_usage_and_app"), granted, true)
                    {
                        if let Err(error) = self.set_device_use_grant(id, !granted) {
                            self.notice = error.to_string();
                        }
                    }
                }
                if let Some(granted) = codex_tasks {
                    if device_use.is_some() { ui.separator(); }
                    if plugin_setting_switch_row(ui, "codex-tasks-grant", crate::t!("local_ui.codex_tasks"),
                        crate::t!("local_ui.read_task_status_a_shared_connection_lets_yo"), granted, true)
                    {
                        if let Err(error) = self.set_codex_tasks_grant(id, !granted) {
                            self.notice = error.to_string();
                        }
                    }
                }
            });
        }
        if supports_pinned {
            settings_label(ui, crate::t!("local_ui.pin_on_island"));
            settings_card(ui, |ui| self.pinned_toggle(ui, id, !standalone));
        }
        if has_settings {
            ui.add_space(4.0);
            let notice_id = ui.make_persistent_id("plugin-save-result");
            let save = ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let save = ui.add(egui::Button::new(egui::RichText::new(crate::t!("local_ui.save_settings")).color(Color32::WHITE))
                        .fill(plugin_accent(ui)).min_size(egui::vec2(86.0, 30.0)));
                    if let Some(notice) = ui.data(|data| data.get_temp::<String>(notice_id)) {
                        settings_hint(ui, &notice);
                    }
                    save.clicked()
                }).inner
            }).inner;
            if save || submit {
                let values = self.drafts[id].clone();
                let notice = match self.save(id, values) {
                    Ok(()) => {
                        ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
                        crate::t!("local_ui.settings_saved").to_owned()
                    }
                    Err(error) => error.to_string(),
                };
                ui.data_mut(|data| data.insert_temp(notice_id, notice));
            }
        }
    }

    fn pinned_toggle(&mut self, ui: &mut egui::Ui, id: &str, tagged: bool) {
        let enabled = self.pinned.order.iter().any(|item| item == id);
        if plugin_setting_switch_row(ui, &format!("{id}:pinned"), crate::t!("local_ui.pin_on_the_island"), crate::t!("local_ui.show_when_the_island_is_collapsed"), enabled, tagged) {
            if let Err(error) = self.set_pinned(id, !enabled) { self.notice = error.to_string(); }
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
    }
}

#[cfg(all(test, windows))]
mod source_dialog_tests {
    use super::*;

    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, mut draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 550.0))),
                events,
                ..Default::default()
            },
            |ctx| { egui::CentralPanel::default().show(ctx, &mut draw); },
        );
        // egui 0.37 debug-assert：FullOutput 丢弃前必须清空纹理增量。
        output.textures_delta.clear();
        output
    }

    fn click(ctx: &egui::Context, label: &str, mut draw: impl FnMut(&mut egui::Ui)) {
        let _ = frame(ctx, vec![], &mut draw);
        let out = frame(ctx, vec![], &mut draw);
        let pos = out.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => Some(text.visual_bounding_rect().center()),
            _ => None,
        }).unwrap_or_else(|| panic!("找不到按钮 {label}"));
        for pressed in [true, false] {
            let _ = frame(ctx, vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() },
            ], &mut draw);
        }
    }

    fn has_text(output: &egui::FullOutput, label: &str) -> bool {
        output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label))
    }

    /// 多来源且未声明凭据的插件（GitHub 热榜同款）：点「授权读取这些来源」应成功，
    /// 不能再把空槽位当凭据提交给 `set_source_secrets`（上游契约只提交用户改动过的槽位）。
    #[test]
    fn https_sources_without_credentials_can_be_authorized() -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "daozai-source-dialog-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()
        ));
        let id = "example.gold-price";
        let mut host = LocalPlugins::open(dir.clone());
        host.install(&Path::new(env!("CARGO_MANIFEST_DIR")).join("spike/examples/gold-price/plugin.json"))?;
        host.enable(id, true)?;
        let ctx = egui::Context::default();
        crate::theme::load_fonts(&ctx);
        click(&ctx, "授权数据源", |ui| host.standalone_settings(ui, id));
        click(&ctx, "授权读取这些来源", |ui| host.standalone_settings(ui, id));
        let confirmed = frame(&ctx, vec![], |ui| host.standalone_settings(ui, id));
        assert!(host.source_grant(id).is_some(), "多来源无凭据插件应授权成功");
        assert!(has_text(&confirmed, "授权成功"));
        assert!(!has_text(&confirmed, "此插件未声明该数据源凭据"));
        drop(host);
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    /// 清单声明 loopbackDefaultUrl 时，授权弹窗应预填该地址，用户可直接确认
    /// （Codex 任务监控 v2 同款）。
    #[cfg(windows)]
    #[test]
    fn loopback_default_url_prefills_the_authorization_dialog() -> Result<()> {
        const ID: &str = "example.codex-monitor";
        const URL: &str = "http://127.0.0.1:17863/codex";
        let dir = std::env::temp_dir().join(format!(
            "daozai-loopback-default-{}-{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()
        ));
        let package = dir.join("package");
        fs::create_dir_all(&package)?;
        fs::write(package.join("main.js"), "function refresh(){return {card:'ok'}}")?;
        fs::write(package.join("cover.png"), include_bytes!("examples/gold-price/cover.png"))?;
        let manifest = json!({
            "id": ID, "name": "任务监控", "author": "示例", "version": "2.0.0",
            "api": 1, "runtime": "js", "entry": "main.js", "cover": "cover.png",
            "owner": "status", "capabilities": ["status.page", "timer", "action"],
            "dataVersion": 1, "permissions": {"source.read": "loopback"},
            "settings": [], "refreshSeconds": 5, "loopbackDefaultUrl": URL
        });
        let path = package.join("plugin.json");
        fs::write(&path, serde_json::to_vec(&manifest)?)?;
        let mut host = LocalPlugins::open(dir.clone());
        host.install(&path)?;
        host.enable(ID, true)?;

        let ctx = egui::Context::default();
        crate::theme::load_fonts(&ctx);
        click(&ctx, "授权数据源", |ui| host.standalone_settings(ui, ID));
        // 预填值应直接进入授权输入框；点授权后保存的 grant 就是该地址。
        click(&ctx, "授权读取此地址", |ui| host.standalone_settings(ui, ID));
        match host.source_grant(ID) {
            Some(SourceGrant::Loopback(url)) => assert_eq!(url, URL),
            other => panic!("应授权清单预填的回环地址，实际 {other:?}"),
        }
        drop(host);
        let _ = fs::remove_dir_all(dir);
        Ok(())
    }
}
