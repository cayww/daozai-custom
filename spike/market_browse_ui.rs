use super::*;
use super::market_browse_model::{self as browse, Category, PageItem};

#[path = "market_browse_controls.rs"]
mod controls;
#[path = "market_browse_list.rs"]
mod list;

fn detail_id() -> egui::Id {
    egui::Id::unique("plugin-market-details")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MarketSort {
    Downloads,
    Latest,
    Name,
}

impl MarketSort {
    fn label(self) -> &'static str {
        match self {
            Self::Downloads => crate::t!("market_browse_ui.downloads"),
            Self::Latest => crate::t!("market_browse_ui.recently_updated"),
            Self::Name => crate::t!("market_browse_ui.plugin_name"),
        }
    }
}

fn sort_entries(
    entries: &mut [&market::Entry],
    order: MarketSort,
    downloads: impl Fn(&str) -> Option<u64>,
) {
    use std::cmp::Reverse;

    if order == MarketSort::Name {
        entries.sort_by_cached_key(|entry| entry.name.to_lowercase());
        return;
    }
    entries.sort_by_cached_key(|entry| {
        let count = if order == MarketSort::Downloads {
            downloads(&entry.id)
        } else {
            None
        };
        let date = entry
            .presentation
            .as_ref()
            .and_then(|details| details.updated_on.as_deref())
            .and_then(|date| chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok());
        (Reverse(count), Reverse(date))
    });
}

#[derive(Clone)]
struct MarketBrowse {
    query: String,
    category: Option<Category>,
    favorites: bool,
    order: MarketSort,
    page: usize,
    scroll_to_cards: bool,
    /// 从「上新」提示点进来时，这几个插件排在最前面。
    new_listings: Vec<String>,
}

impl MarketBrowse {
    fn new(official: bool) -> Self {
        Self {
            query: String::new(),
            category: None,
            favorites: false,
            order: if official {
                MarketSort::Downloads
            } else {
                MarketSort::Latest
            },
            page: 1,
            scroll_to_cards: false,
            new_listings: Vec::new(),
        }
    }
}

fn market_filter(ui: &mut egui::Ui, label: &str, count: usize, selected: bool) -> egui::Response {
    let accent = plugin_accent(ui);
    let text = if selected {
        ui.visuals().strong_text_color()
    } else {
        muted_color(ui)
    };
    let mut title = egui::text::LayoutJob::default();
    title.append(
        label,
        0.0,
        egui::TextFormat::simple(egui::FontId::proportional(12.0), text),
    );
    title.append(
        &format!(" {count}"),
        2.0,
        egui::TextFormat::simple(
            egui::FontId::proportional(11.0),
            if selected { text } else { muted_color(ui) },
        ),
    );
    let fill = if selected {
        paint::mix(card_color(ui), accent, 0.24)
    } else {
        card_color(ui)
    };
    let border = if selected {
        paint::mix(line_color(ui), accent, 0.55)
    } else {
        line_color(ui)
    };
    ui.add(
        egui::Button::new(title)
            .selected(selected)
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, border))
            .corner_radius(7.0)
            .min_size(egui::vec2(0.0, 25.0)),
    )
}

fn market_pagination(
    ui: &mut egui::Ui,
    range: std::ops::Range<usize>,
    total: usize,
    page: usize,
    width: f32,
) -> Option<usize> {
    ui.separator();
    let pages = browse::page_count(total);
    let summary = match range.len() {
        0 => crate::t!("market_browse_ui.0_plugins").to_owned(),
        1 => crate::t!("market_browse_ui.showing_of_total_plugins", arg0 = range.end, total = total),
        _ => crate::t!("market_browse_ui.showing_of_total_plugins_2", arg0 = range.start + 1, arg1 = range.end, total = total),
    };
    let items = browse::page_items(page, pages);
    let mut target = None;
    let controls = |ui: &mut egui::Ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let rtl = ui.layout().main_dir() == egui::Direction::RightToLeft;
        let button = |ui: &mut egui::Ui, label: &str, enabled: bool, selected: bool| {
            let mut widget = egui::Button::new(egui::RichText::new(label).size(12.0))
                .corner_radius(6.0)
                .min_size(egui::vec2(26.0, 26.0));
            if selected {
                let accent = plugin_accent(ui);
                widget = widget
                    .selected(true)
                    .fill(paint::mix(card_color(ui), accent, 0.24))
                    .stroke(egui::Stroke::new(
                        1.0,
                        paint::mix(line_color(ui), accent, 0.6),
                    ));
            }
            ui.add_enabled(enabled, widget).clicked()
        };
        if rtl {
            if button(ui, crate::t!("market_browse_ui.next"), page < pages, false) {
                target = Some(page + 1);
            }
        } else if button(ui, crate::t!("market_browse_ui.previous"), page > 1, false) {
            target = Some(page - 1);
        }
        for index in 0..items.len() {
            match items[if rtl { items.len() - 1 - index } else { index }] {
                PageItem::Number(number) => {
                    if button(ui, &number.to_string(), true, number == page) {
                        target = Some(number);
                    }
                }
                PageItem::Ellipsis => {
                    settings_hint(ui, "…");
                }
            }
        }
        if rtl {
            if button(ui, crate::t!("market_browse_ui.previous"), page > 1, false) {
                target = Some(page - 1);
            }
        } else if button(ui, crate::t!("market_browse_ui.next"), page < pages, false) {
            target = Some(page + 1);
        }
    };
    if pages == 1 {
        settings_hint(ui, &summary);
    } else if width >= 535.0 {
        ui.allocate_ui_with_layout(
            egui::vec2(width, 26.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                settings_hint(ui, &summary);
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 26.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    controls,
                );
            },
        );
    } else {
        settings_hint(ui, &summary);
        ui.horizontal_wrapped(controls);
    }
    target.filter(|&target| target != page)
}

pub(super) fn select_detail(ui: &egui::Ui, id: &str) {
    let now = ui.input(|input| input.time);
    ui.data_mut(|data| {
        data.insert_temp(detail_id(), id.to_owned());
        data.insert_temp(detail_id().with("opened"), now);
    });
    ui.ctx().request_repaint();
}

/// 从侧栏「上新」入口打开正式集市，把新上架的插件排在最前。
pub(super) fn open_new_listings(ui: &egui::Ui, ids: Vec<String>) {
    close_detail(ui);
    let mut state = MarketBrowse::new(true);
    // 上游这里用 MarketSort::Published；定制版只有「最近更新」，最接近。
    state.order = MarketSort::Latest;
    state.new_listings = ids;
    state.scroll_to_cards = true;
    ui.data_mut(|data| data.insert_temp(egui::Id::unique(("plugin-market-browse", MarketView::Online)), state));
}

pub(super) fn close_detail(ui: &egui::Ui) {
    ui.data_mut(|data| data.remove::<String>(detail_id()));
}

/// 集市切换的结果：留在原处、去「已安装」，或切换集市来源。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MarketNav {
    Stay,
    Mine,
    Source(MarketView),
}

fn market_frame(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::new()
        .fill(color(
            ui.ctx(),
            Color32::from_rgb(35, 35, 38),
            Color32::WHITE,
        ))
        .stroke(egui::Stroke::new(1.0, line_color(ui)))
        .corner_radius(10.0)
}

pub(super) fn show_badge(ui: &mut egui::Ui, official: bool, sample: bool) {
    let label = match (official, sample) {
        (true, _) => crate::t!("market_browse_ui.official"),
        (false, true) => crate::t!("market_browse_ui.sample"),
        _ => return,
    };
    small_tag(ui, label);
}

pub(super) fn display_author(author: &str, official: bool) -> &str {
    if official && author == "岛仔" {
        "小唐"
    } else {
        author
    }
}

fn entry_author<'a>(catalog: &market::Catalog, entry: &'a market::Entry) -> &'a str {
    display_author(
        &entry.author,
        catalog.is_official()
            && entry
                .presentation
                .as_ref()
                .is_some_and(|details| details.official),
    )
}

fn entry_badge(ui: &mut egui::Ui, catalog: &market::Catalog, entry: &market::Entry) {
    if let Some(details) = entry
        .presentation
        .as_ref()
        .filter(|_| catalog.is_official())
    {
        show_badge(ui, details.official, details.sample);
    }
}

fn entry_description<'a>(entry: &'a market::Entry) -> &'a str {
    entry
        .presentation
        .as_ref()
        .and_then(|details| details.description.as_deref())
        .unwrap_or(match entry.owner() {
            Some("wireless") => crate::t!("market_browse_ui.adds_support_for_more_2_4_ghz_usb_receivers"),
            _ => crate::t!("market_browse_ui.shows_information_on_the_island"),
        })
}

fn compact(value: Option<u64>) -> String {
    let Some(count) = value else { return "—".into() };
    let (divisor, suffix) = match count {
        0..=999 => return count.to_string(),
        1_000..=999_949 => (1_000.0, "K"),
        999_950..=999_949_999 => (1_000_000.0, "M"),
        _ => (1_000_000_000.0, "B"),
    };
    let rounded = format!("{:.1}", count as f64 / divisor);
    format!("{}{}", rounded.strip_suffix(".0").unwrap_or(&rounded), suffix)
}

/// 下载量以托盘图标和简写数字展示。
fn download_count(ui: &mut egui::Ui, value: &str) -> egui::Response {
    let tint = muted_color(ui);
    let galley = ui.fonts_mut(|fonts| {
        fonts.layout_no_wrap(value.to_owned(), egui::FontId::proportional(12.0), tint)
    });
    let size = egui::vec2(17.0 + galley.size().x, galley.size().y.max(15.0));
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let c = egui::pos2(rect.left() + 6.0, rect.center().y);
    let stroke = egui::Stroke::new(1.3, tint);
    let painter = ui.painter();
    painter.line_segment([c + egui::vec2(0.0, -5.0), c + egui::vec2(0.0, 1.4)], stroke);
    painter.add(egui::Shape::line(
        vec![
            c + egui::vec2(-2.8, -1.4),
            c + egui::vec2(0.0, 1.4),
            c + egui::vec2(2.8, -1.4),
        ],
        stroke,
    ));
    painter.add(egui::Shape::line(
        vec![
            c + egui::vec2(-4.6, 2.6),
            c + egui::vec2(-4.6, 5.0),
            c + egui::vec2(4.6, 5.0),
            c + egui::vec2(4.6, 2.6),
        ],
        stroke,
    ));
    painter.galley(
        egui::pos2(rect.left() + 17.0, rect.center().y - galley.size().y / 2.0),
        galley,
        tint,
    );
    response
}

/// 收藏用的心形图标。
fn heart(ui: &mut egui::Ui, id: &str, saved: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
    let label = if saved { crate::t!("market_browse_ui.remove_from_favorites") } else { crate::t!("market_browse_ui.favorite") };
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, saved, label));
    let ctx = ui.ctx();
    let filled = ctx.animate_bool_with_time(egui::Id::unique(("plugin-heart", id)), saved, 0.18);
    let hover = ctx.animate_bool_with_time(response.id, response.hovered(), 0.12);
    let idle = paint::mix(muted_color(ui), plugin_accent(ui), hover * 0.6);
    let tint = paint::mix(idle, plugin_accent(ui), filled);
    // 被点中时轻轻放大一下。
    let scale = 1.0 + 0.18 * (filled * (1.0 - filled) * 4.0);
    let c = rect.center();
    let s = 1.0 * scale;
    let painter = ui.painter();
    painter.circle_filled(egui::pos2(c.x - 3.3 * s, c.y - 1.6 * s), 3.7 * s, tint);
    painter.circle_filled(egui::pos2(c.x + 3.3 * s, c.y - 1.6 * s), 3.7 * s, tint);
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(c.x - 6.75 * s, c.y - 0.6 * s),
            egui::pos2(c.x + 6.75 * s, c.y - 0.6 * s),
            egui::pos2(c.x, c.y + 6.4 * s),
        ],
        tint,
        egui::Stroke::NONE,
    ));
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            6.0,
            egui::Stroke::new(1.0, plugin_accent(ui)),
            egui::StrokeKind::Inside,
        );
    }
    response.on_hover_text(label)
}

/// 刷新目录按钮：同步时图标自己转，失败时边框变琥珀色呼吸，悬停看原因。
fn refresh_button(ui: &mut egui::Ui, enabled: bool, spinning: bool, failure: Option<&str>) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(32.0, controls::TOOL_HEIGHT), egui::Sense::hover());
    let response = ui.interact(rect, egui::Id::unique("plugin-market-refresh"), if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    });
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, crate::t!("market_browse_ui.refresh_catalog")));
    let ctx = ui.ctx().clone();
    let time = ui.input(|input| input.time) as f32;
    let amber = warn_color(ui);
    let mut stroke = line_color(ui);
    if failure.is_some() && !spinning {
        let phase = if crate::bar_layout::animations_enabled() {
            ctx.request_repaint_after(Duration::from_millis(60));
            0.5 + 0.5 * (time * std::f32::consts::TAU * 0.6).sin()
        } else {
            1.0
        };
        stroke = paint::mix(line_color(ui), amber, 0.55 + 0.45 * phase);
    }
    let fill = if response.hovered() && enabled {
        color(&ctx, Color32::from_rgb(48, 48, 54), Color32::from_rgb(244, 245, 248))
    } else {
        card_color(ui)
    };
    ui.painter().rect(rect, 7.0, fill, egui::Stroke::new(1.0, stroke), egui::StrokeKind::Inside);
    let icon = if spinning {
        plugin_accent(ui)
    } else if failure.is_some() {
        amber
    } else {
        muted_color(ui)
    };
    let rotation = if spinning && crate::bar_layout::animations_enabled() {
        ctx.request_repaint();
        time * std::f32::consts::TAU
    } else {
        0.0
    };
    let c = rect.center();
    let r = 5.8;
    let start = -0.35 + rotation;
    let sweep = std::f32::consts::TAU * 0.78;
    let points: Vec<_> = (0..=18)
        .map(|i| {
            let a = start + sweep * i as f32 / 18.0;
            egui::pos2(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect();
    let end = start + sweep;
    let tip = egui::pos2(c.x + r * end.cos(), c.y + r * end.sin());
    let tangent = egui::vec2(-end.sin(), end.cos());
    let normal = egui::vec2(end.cos(), end.sin());
    ui.painter().add(egui::Shape::line(points, egui::Stroke::new(1.6, icon)));
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            tip + tangent * 2.6,
            tip - normal * 2.8 - tangent * 1.2,
            tip + normal * 2.8 - tangent * 1.2,
        ],
        icon,
        egui::Stroke::NONE,
    ));
    match failure {
        Some(error) if !spinning => response.on_hover_text(crate::t!("market_browse_ui.sync_failed_showing_the_last_catalog_click_t", error = error)),
        _ => response.on_hover_text(crate::t!("market_browse_ui.refresh_catalog")),
    }
}

const AVATAR_TEXTURES: &str = "plugin-market-avatar-textures";
type AvatarTextures = std::collections::VecDeque<(egui::Id, Option<egui::TextureHandle>)>;

impl LocalPlugins {
    /// 集市页包含目录、搜索、分类与分页。
    pub(super) fn market(&mut self, ui: &mut egui::Ui, view: MarketView) -> MarketNav {
        let _ = self.load_market_view(view, false);
        if let Some(delay) = self.market_view_repaint_delay(view) {
            ui.ctx().request_repaint_after(delay);
        }
        let online = view.is_online();
        let show_favorites = online && !view.is_read_only();
        let busy = self.market_busy();
        let syncing = self.market_view_syncing(view);
        let catalog = self.market_view_catalog(view);
        let failure = if !syncing {
            self.market_view_error(view).map(str::to_owned)
        } else {
            None
        };
        let has_test = self.market_catalog(false).is_some();
        let state_id = egui::Id::unique(("plugin-market-browse", view));
        let mut state = ui
            .data(|data| data.get_temp::<MarketBrowse>(state_id))
            .unwrap_or_else(|| MarketBrowse::new(online));
        let mut nav = MarketNav::Stay;
        let available = ui.available_width();
        let previous_order = state.order;

        if online {
            if plugin_guide_ui::guide_banner(ui) {
                close_detail(ui);
                plugin_guide_ui::open_guide(ui);
            }
            ui.add_space(14.0);
        }

        let mut search = |ui: &mut egui::Ui, width: f32| {
            if controls::search_field(
                ui, state_id.with("query"), &mut state.query, width, crate::t!("market_browse_ui.search_by_name_author_or_category"),
            ).changed() {
                state.page = 1;
            }
        };
        let mut controls = |ui: &mut egui::Ui| {
            ui.spacing_mut().item_spacing = egui::vec2(7.0, 6.0);
            ui.spacing_mut().interact_size.y = controls::TOOL_HEIGHT;
            egui::ComboBox::from_id_salt(state_id.with("sort"))
                .width(72.0)
                .selected_text(state.order.label())
                .show_ui(ui, |ui| {
                    if online {
                        ui.selectable_value(&mut state.order, MarketSort::Downloads, crate::t!("market_browse_ui.by_downloads"));
                    }
                    ui.selectable_value(&mut state.order, MarketSort::Latest, crate::t!("market_browse_ui.recently_updated"));
                    ui.selectable_value(&mut state.order, MarketSort::Name, crate::t!("market_browse_ui.plugin_name"));
                })
                .response
                .on_hover_text(crate::t!("market_browse_ui.sort_by"));
            if refresh_button(ui, !busy && !syncing, syncing, failure.as_deref()).clicked() {
                forget_covers(ui);
                if let Some(catalog) = &catalog {
                    ui.data_mut(|data| {
                        data.remove::<AvatarTextures>(egui::Id::unique((AVATAR_TEXTURES, &catalog.path)));
                    });
                }
                if let Err(error) = self.load_market_view(view, true) {
                    self.notice = error.to_string();
                }
            }
            let preview_build = self.has_stable_market_view();
            if preview_build || has_test {
                let primary = if preview_build { crate::t!("market_browse_ui.preview_market") } else { crate::t!("market_browse_ui.official") };
                let (views, labels): (Vec<_>, Vec<_>) = [
                    (MarketView::Online, primary),
                    (MarketView::Stable, crate::t!("market_browse_ui.stable_market")),
                    (MarketView::Local, crate::t!("market_browse_ui.local_testing")),
                ]
                .into_iter()
                .filter(|(source, _)| match source {
                    MarketView::Online => true,
                    MarketView::Stable => preview_build,
                    MarketView::Local => has_test,
                })
                .map(|(source, label)| (source, label.to_owned()))
                .unzip();
                let selected = views.iter().position(|source| *source == view).unwrap_or_default();
                if let Some(index) = segmented(ui, "plugin-market-source", &labels, selected, &[], 12.0) {
                    nav = MarketNav::Source(views[index]);
                }
            }
            if !online {
                settings_hint(ui, crate::t!("market_browse_ui.local_test_market"));
            }
        };
        let tools_layout = egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true);
        let mut show_controls = |ui: &mut egui::Ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), controls::TOOL_HEIGHT),
                tools_layout,
                &mut controls,
            );
        };
        if available >= 545.0 {
            ui.horizontal_top(|ui| {
                search(ui, (available - 350.0).clamp(165.0, 370.0));
                show_controls(ui);
            });
        } else {
            search(ui, available);
            show_controls(ui);
        }
        if state.order != previous_order {
            state.page = 1;
            state.new_listings.clear();
        }
        if nav != MarketNav::Stay {
            ui.data_mut(|data| data.insert_temp(state_id, state));
            close_detail(ui);
            return nav;
        }
        ui.add_space(6.0);

        let matches: Vec<_> = catalog
            .as_ref()
            .map(|catalog| {
                catalog
                    .entries
                    .iter()
                    // 液态玻璃已内置于定制版 D3D11 栈，不作为可安装/可更新插件展示。
                    // 这条过滤曾在融合上游时被覆盖丢失，恢复以免用户看到自己的插件被更新。
                    .filter(|entry| entry.id != crate::local_plugins_root::local::LIQUID_GLASS_PLUGIN_ID)
                    .filter_map(|entry| {
                        let category =
                            browse::category(&entry.id, self.entry_owner(entry).as_deref());
                        let author = entry_author(catalog, entry);
                        let matches = browse::matches_query(
                            &state.query,
                            &entry.name,
                            author,
                            entry_description(entry),
                            category,
                        ) || (author != entry.author
                            && browse::matches_query(
                                &state.query,
                                &entry.name,
                                &entry.author,
                                entry_description(entry),
                                category,
                            ));
                        matches.then(|| (entry, category, show_favorites && self.is_favorite(&entry.id)))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let query = state.query.to_lowercase();
        let unavailable: Vec<_> = if show_favorites {
            self.favorites()
                .iter()
                .filter(|(id, name)| {
                    let name = name.to_lowercase();
                    catalog
                        .as_ref()
                        .is_none_or(|catalog| !catalog.entries.iter().any(|entry| &entry.id == *id))
                        && query.split_whitespace().all(|term| name.contains(term))
                })
                .map(|(id, name)| (id.clone(), name.clone()))
                .collect()
        } else {
            Vec::new()
        };
        let saved_count = matches.iter().filter(|(_, _, saved)| *saved).count() + unavailable.len();
        let mut filters = |ui: &mut egui::Ui| {
            let scope = || {
                matches
                    .iter()
                    .filter(|(_, _, saved)| !state.favorites || *saved)
            };
            let total = if state.favorites {
                saved_count
            } else {
                matches.len()
            };
            let counts = Category::ALL
                .map(|kind| scope().filter(|(_, category, _)| *category == kind).count());
            if market_filter(ui, crate::t!("market_browse_ui.all"), total, state.category.is_none()).clicked() {
                state.category = None;
                state.page = 1;
            }
            for (category, count) in Category::ALL.into_iter().zip(counts) {
                if market_filter(
                    ui,
                    category.label(),
                    count,
                    state.category == Some(category),
                )
                .clicked()
                {
                    state.category = Some(category);
                    state.page = 1;
                }
            }
        };
        let mut favorites_clicked = false;
        if show_favorites && available >= 510.0 {
            ui.horizontal_top(|ui| {
                let width = ui.available_width() - 88.0;
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 25.0),
                    egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
                    &mut filters,
                );
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 25.0),
                    egui::Layout::right_to_left(egui::Align::Min),
                    |ui| {
                        favorites_clicked =
                            market_filter(ui, crate::t!("market_browse_ui.favorites"), saved_count, state.favorites).clicked();
                    },
                );
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                filters(ui);
                if show_favorites {
                    favorites_clicked =
                        market_filter(ui, crate::t!("market_browse_ui.favorites"), saved_count, state.favorites).clicked();
                }
            });
        }
        if favorites_clicked {
            state.favorites = !state.favorites;
            state.category = None;
            state.page = 1;
        }
        ui.add_space(5.0);
        let mut entries: Vec<_> = matches
            .into_iter()
            .filter(|(_, kind, saved)| {
                (!state.favorites || *saved)
                    && state.category.is_none_or(|category| *kind == category)
            })
            .map(|(entry, _, _)| entry)
            .collect();
        sort_entries(&mut entries, state.order, |id| {
            self.market_view_counts(view, id).map(|counts| counts.downloads)
        });
        // 新上架的插到最前（稳定排序，不动组内原有顺序）。
        if !state.new_listings.is_empty() {
            entries.sort_by_key(|entry| !state.new_listings.contains(&entry.id));
        }
        let unavailable = if state.favorites && state.category.is_none() {
            unavailable.as_slice()
        } else {
            &[]
        };
        let total = entries.len() + unavailable.len();
        state.page = state.page.min(browse::page_count(total));
        let mut preferences = self.market_browse_preferences;
        let mut choices = |ui: &mut egui::Ui| {
            controls::view_choices(ui, &mut preferences.list, &mut preferences.paged, crate::locale::is_english());
        };
        ui.horizontal_wrapped(|ui| {
            if view.is_read_only() {
                settings_hint(ui, crate::t!("market_browse_ui.browse_only"));
            }
            if catalog.is_some() || total > 0 {
                settings_hint(ui, &crate::t!("market_browse_ui.total_plugins", total = total));
            }
            if available >= 465.0 {
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), controls::TOOL_HEIGHT),
                    egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true),
                    &mut choices,
                );
            } else {
                choices(ui);
            }
        });
        if preferences != self.market_browse_preferences {
            self.market_browse_preferences = preferences;
            if let Err(error) = preferences.write(&self.dir) {
                self.notice = error.to_string();
            }
            ui.ctx().request_repaint();
        }
        ui.separator();
        ui.add_space(4.0);

        if std::mem::take(&mut state.scroll_to_cards) && ui.cursor().top() < ui.clip_rect().top() {
            ui.scroll_to_cursor_animation(
                Some(egui::Align::Min),
                egui::style::ScrollAnimation::none(),
            );
        }
        if catalog.is_none() {
            settings_card(ui, |ui| {
                if syncing {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        settings_hint(ui, crate::t!("market_browse_ui.syncing_plugin_market"));
                    });
                } else {
                    ui.strong(crate::t!("market_browse_ui.unable_to_load_the_market_refresh_to_try_aga"));
                }
            });
        }
        let range = if preferences.paged {
            browse::page_range(total, state.page)
        } else {
            0..total
        };
        if total == 0 && catalog.is_some() {
            settings_card(ui, |ui| {
                let filtered = !state.query.trim().is_empty() || state.category.is_some();
                ui.strong(if filtered {
                    crate::t!("market_browse_ui.no_matching_plugins")
                } else if state.favorites {
                    crate::t!("market_browse_ui.no_favorite_plugins_yet")
                } else {
                    crate::t!("market_browse_ui.no_plugins_in_this_catalog")
                });
                if (filtered || state.favorites) && ui.button(crate::t!("market_browse_ui.clear_filters")).clicked() {
                    state.query.clear();
                    state.category = None;
                    state.favorites = false;
                    state.page = 1;
                    ui.ctx().request_repaint();
                }
            });
        }
        let shown = &entries[range.start.min(entries.len())..range.end.min(entries.len())];
        if let Some(catalog) = &catalog {
            let columns = if ui.available_width() >= 575.0 {
                3
            } else if ui.available_width() >= 370.0 {
                2
            } else {
                1
            };
            if preferences.list {
                for &entry in shown {
                    let downloads = self.market_view_counts(view, &entry.id).map(|counts| counts.downloads);
                    if ui.push_id((view, &entry.id), |ui| self.market_list_row(ui, catalog, entry, downloads, view.is_read_only())).inner {
                        nav = MarketNav::Mine;
                    }
                    ui.add_space(5.0);
                }
            } else {
                for row in shown.chunks(columns) {
                    ui.columns(columns, |cells| {
                        for (ui, &entry) in cells.iter_mut().zip(row) {
                            if ui
                                .push_id((view, &entry.id), |ui| self.market_card(ui, catalog, entry, view))
                                .inner
                            {
                                nav = MarketNav::Mine;
                            }
                        }
                    });
                    ui.add_space(9.0);
                }
            }
        }
        for (id, name) in &unavailable
            [range.start.saturating_sub(entries.len())..range.end.saturating_sub(entries.len())]
        {
            ui.push_id((view, id), |ui| {
                settings_card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(name);
                        settings_hint(
                            ui,
                            if catalog.is_some() {
                                crate::t!("market_browse_ui.unlisted")
                            } else {
                                crate::t!("market_browse_ui.details_unavailable")
                            },
                        );
                        if ui.button(crate::t!("market_browse_ui.remove_from_favorites")).clicked() {
                            if let Err(error) = self.remove_favorite(id) {
                                self.notice = error.to_string();
                            }
                        }
                    });
                });
            });
        }
        if preferences.paged && total > 0 {
            if let Some(page) = market_pagination(ui, range, total, state.page, available) {
                state.page = page;
                state.scroll_to_cards = true;
                ui.ctx().request_repaint();
            }
        }
        if total > 0 {
            ui.add_space(44.0);
        }
        ui.data_mut(|data| data.insert_temp(state_id, state));
        if self.detail_drawer(ui, view) {
            nav = MarketNav::Mine;
        }
        if nav == MarketNav::Mine {
            close_detail(ui);
        }
        nav
    }

    fn market_cover(
        &mut self,
        ui: &mut egui::Ui,
        catalog: &Arc<market::Catalog>,
        entry: &market::Entry,
        radius: egui::CornerRadius,
    ) -> bool {
        let key = egui::Id::unique(("market", &catalog.path, &entry.sha256));
        let width = ui.available_width();
        plugin_cover(ui, key, width, radius, crate::t!("market_browse_ui.cover_unavailable"), false, || {
            if catalog.is_official() {
                self.official_cover(catalog, entry)
                    .map(|cover| cover.map(|png| png.bytes().to_vec()))
            } else {
                Some(catalog.cover_png(entry).map_err(|_| ()))
            }
        })
    }

    fn market_avatar(
        &mut self,
        ui: &mut egui::Ui,
        catalog: &Arc<market::Catalog>,
        entry: &market::Entry,
        diameter: f32,
    ) {
        let size = egui::vec2(diameter, diameter);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let official = catalog.is_official();
        let texture = entry.avatar_name().and_then(|filename| {
            let cache_id = egui::Id::unique((AVATAR_TEXTURES, &catalog.path));
            let key = egui::Id::unique((&catalog.path, filename));
            if let Some(texture) = ui.data_mut(|data| {
                let cache = data.get_temp_mut_or_default::<AvatarTextures>(cache_id);
                let index = cache.iter().position(|(id, _)| *id == key)?;
                let entry = cache.remove(index)?;
                let texture = entry.1.clone();
                cache.push_front(entry);
                Some(texture)
            }) {
                return texture;
            }
            let png = if official {
                Some(self.official_avatar(catalog, entry)?.ok()?)
            } else {
                catalog.avatar_png(filename)
            };
            let texture = png
                .and_then(|png| {
                    image::load_from_memory_with_format(png.bytes(), image::ImageFormat::Png).ok()
                })
                .map(|image| {
                    let edge = image.width().min(image.height());
                    let pixels = image
                        .crop_imm(
                            (image.width() - edge) / 2,
                            (image.height() - edge) / 2,
                            edge,
                            edge,
                        )
                        .thumbnail(96, 96)
                        .to_rgba8();
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [pixels.width() as usize, pixels.height() as usize],
                        pixels.as_raw(),
                    );
                    ui.ctx()
                        .load_texture("插件作者头像", image, egui::TextureOptions::LINEAR)
                });
            ui.data_mut(|data| {
                let cache = data.get_temp_mut_or_default::<AvatarTextures>(cache_id);
                cache.push_front((key, texture.clone()));
                cache.truncate(24);
            });
            texture
        });
        if let Some(texture) = texture {
            egui::Image::new(&texture)
                .corner_radius(diameter / 2.0)
                .paint_at(ui, rect);
        } else {
            ui.painter().circle_filled(
                rect.center(),
                diameter / 2.0,
                color(
                    ui.ctx(),
                    Color32::from_rgb(60, 52, 83),
                    Color32::from_rgb(232, 225, 248),
                ),
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                entry_author(catalog, entry)
                    .trim()
                    .chars()
                    .next()
                    .unwrap_or('·'),
                egui::FontId::proportional(diameter * 0.52),
                color(
                    ui.ctx(),
                    Color32::from_rgb(218, 205, 250),
                    Color32::from_rgb(89, 73, 140),
                ),
            );
        }
    }

    /// 集市卡片：封面、名称、作者和简介，底部是下载量、收藏和安装。
    fn market_card(
        &mut self,
        ui: &mut egui::Ui,
        catalog: &Arc<market::Catalog>,
        entry: &market::Entry,
        view: MarketView,
    ) -> bool {
        let hover_id = ui.scope_id().with("card-hover");
        let was_hovered = ui.data(|data| data.get_temp::<bool>(hover_id)).unwrap_or(false);
        let t = ui.ctx().animate_bool_with_time(hover_id, was_hovered, 0.15);
        let lift = (2.0 * t).round() as i8;
        let card = market_frame(ui)
            .stroke(egui::Stroke::new(
                1.0,
                paint::mix(line_color(ui), plugin_accent(ui), 0.55 * t),
            ))
            .shadow(egui::Shadow {
                offset: [0, 6],
                blur: 20,
                spread: 0,
                color: Color32::from_black_alpha((60.0 * t) as u8),
            })
            .outer_margin(egui::Margin {
                left: 0,
                right: 0,
                top: 2 - lift,
                bottom: lift,
            })
            .show(ui, |ui| {
                let cover = ui.vertical(|ui| {
                    self.market_cover(
                        ui,
                        catalog,
                        entry,
                        egui::CornerRadius {
                            nw: 9,
                            ne: 9,
                            sw: 0,
                            se: 0,
                        },
                    )
                });
                if ui
                    .interact(
                        cover.response.rect,
                        ui.scope_id().with("详情封面"),
                        egui::Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    select_detail(ui, &entry.id);
                }
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(11, 8))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().button_padding.x = 0.0;
                            let title = egui::RichText::new(&entry.name).size(14.5).strong();
                            let badge_w = if entry.presentation.as_ref().is_some_and(|p| p.official || p.sample) { 64.0 } else { 0.0 };
                            ui.set_max_width(ui.available_width());
                            let name_w = (ui.available_width() - badge_w).max(40.0);
                            ui.scope(|ui| {
                                ui.set_max_width(name_w);
                                if ui
                                    .add(egui::Button::new(title).frame(false).truncate())
                                    .on_hover_text(&entry.name)
                                    .clicked()
                                {
                                    select_detail(ui, &entry.id);
                                }
                            });
                            entry_badge(ui, catalog, entry);
                        });
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let author = format!("{} · v{}", entry_author(catalog, entry), entry.version);
                            self.market_avatar(ui, catalog, entry, 16.0);
                            ui.add(
                                egui::Label::new(egui::RichText::new(&author).size(11.0).color(muted_color(ui)))
                                    .truncate(),
                            )
                            .on_hover_text(author);
                        });
                        clamped_text(ui, entry_description(entry), 12.0, 1, muted_color(ui));
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if catalog.is_official() {
                                let downloads = self.market_view_counts(view, &entry.id).map(|counts| counts.downloads);
                                download_count(ui, &compact(downloads))
                                    .on_hover_text(downloads.map_or_else(
                                        || crate::t!("market_browse_ui.no_stats_available").to_owned(),
                                        |count| crate::t!("market_browse_ui.count_downloads", count = count),
                                    ));
                            }
                            if view.is_read_only() {
                                return false;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let manage = self.market_action_button(ui, catalog, entry, cover.inner);
                                if catalog.is_official() {
                                    self.market_favorite_button(ui, entry);
                                }
                                manage
                            })
                            .inner
                        })
                        .inner
                    })
                    .inner
            });
        let hovered = ui.rect_contains_pointer(card.response.rect);
        ui.data_mut(|data| data.insert_temp(hover_id, hovered));
        card.inner
    }

    /// 打开中的详情抽屉。集市页和已安装页都用它；返回真表示用户点了「已安装」要去管理。
    pub(super) fn detail_drawer(&mut self, ui: &mut egui::Ui, view: MarketView) -> bool {
        let Some(id) = ui.data(|data| data.get_temp::<String>(detail_id())) else {
            return false;
        };
        let fallback = match view {
            MarketView::Online => Some(MarketView::Local),
            MarketView::Stable => None,
            MarketView::Local => Some(MarketView::Online),
        };
        let found = std::iter::once(view).chain(fallback).find_map(|view| {
            let catalog = self.market_view_catalog(view)?;
            let entry = catalog.entries.iter().find(|entry| entry.id == id)?.clone();
            Some((catalog, entry, view))
        });
        let go = self.market_drawer(ui, &id, found, view);
        if go {
            close_detail(ui);
        }
        go
    }

    /// 右侧详情抽屉：盖住整个设置窗口并把背后置灰，不离开原来的列表。
    fn market_drawer(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        found: Option<(Arc<market::Catalog>, market::Entry, MarketView)>,
        view: MarketView,
    ) -> bool {
        let opened = ui
            .data(|data| data.get_temp::<f64>(detail_id().with("opened")))
            .unwrap_or_default();
        let mut manage = false;
        let close = plugin_guide_ui::side_drawer(ui, "plugin-detail", opened, |ui| {
            let mut close = false;
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(id).size(11.0).color(muted_color(ui)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close |= plugin_guide_ui::drawer_close(ui);
                });
            });
            egui::ScrollArea::vertical()
                .id_salt("plugin-detail-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    if let Some(error) = self.errors.get(id).filter(|_| !view.is_read_only()) {
                        settings_hint(ui, &crate::t!("market_browse_ui.refresh_failed_error", error = error));
                    }
                    match &found {
                        Some((catalog, entry, view)) => {
                            manage = self.market_details(ui, catalog, entry, *view);
                        }
                        None if view.is_read_only() => {
                            ui.strong(crate::t!("market_browse_ui.plugin_details_unavailable"));
                        }
                        None => {
                            if let Some(package) =
                                self.records.get(id).and_then(|record| record.package.as_ref())
                            {
                                ui.heading(&package.manifest.name);
                                ui.label(format!(
                                    "{} · v{}",
                                    package.manifest.author, package.manifest.version
                                ));
                            } else {
                                ui.strong(if self.market_catalog(true).is_some() {
                                    crate::t!("market_browse_ui.this_plugin_was_unlisted")
                                } else {
                                    crate::t!("market_browse_ui.plugin_details_unavailable")
                                });
                            }
                            if self.is_favorite(id) && ui.button(crate::t!("market_browse_ui.remove_from_favorites")).clicked() {
                                if let Err(error) = self.remove_favorite(id) {
                                    self.notice = error.to_string();
                                }
                                close = true;
                            }
                        }
                    }
                });
            close
        });
        if close {
            close_detail(ui);
        }
        manage
    }

    fn market_details(
        &mut self,
        ui: &mut egui::Ui,
        catalog: &Arc<market::Catalog>,
        entry: &market::Entry,
        view: MarketView,
    ) -> bool {
        let has_cover = self.market_cover(ui, catalog, entry, egui::CornerRadius::same(9));
        let is_material = if !catalog.allows_material(entry)
            || entry.owner().is_some_and(|owner| owner != "appearance")
        {
            Some(false)
        } else if catalog.is_official() {
            self.official_cover_is_material(catalog, entry)
        } else {
            let key = egui::Id::unique(("local-market-material", &catalog.path, &entry.sha256));
            Some(has_cover && ui.data_mut(|data| {
                *data.get_temp_mut_or_insert_with(key, || {
                    catalog.load(entry).is_ok_and(|package| package.manifest.is_material())
                })
            }))
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(&entry.name).size(19.0).strong());
            entry_badge(ui, catalog, entry);
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            self.market_avatar(ui, catalog, entry, 20.0);
            let mut meta = crate::t!("market_browse_ui.version_v", arg0 = entry_author(catalog, entry), arg1 = entry.version);
            if let Some(date) = entry
                .presentation
                .as_ref()
                .and_then(|details| details.updated_on.as_ref())
            {
                meta.push_str(&crate::t!("market_browse_ui.updated_date", date = date));
            }
            if view.is_online() {
                let counts = self.market_view_counts(view, &entry.id);
                meta.push_str(&crate::t!("market_browse_ui.downloads_favorites", arg0 = compact(counts.as_ref().map(|c| c.downloads)), arg1 = compact(counts.as_ref().map(|c| c.favorites))));
            }
            ui.label(egui::RichText::new(meta).size(11.5).color(muted_color(ui)));
        });
        ui.label(if is_material == Some(true)
            && entry.presentation.as_ref().and_then(|details| details.description.as_ref()).is_none()
        {
            crate::t!("market_browse_ui.applies_a_gpu_material_to_the_main_island")
        } else {
            entry_description(entry)
        });
        let permissions = is_material.map(|is_material| {
            if is_material {
                crate::t!("market_browse_ui.request_access_to_the_screen_behind_the_isla")
            } else {
                crate::t!("market_browse_ui.no_external_permissions_required")
            }
        });
        egui::Frame::new()
            .fill(color(ui.ctx(), Color32::from_rgb(38, 38, 43), Color32::from_rgb(245, 246, 249)))
            .corner_radius(9.0)
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 6.0;
                let owner = self.entry_owner(entry);
                let place = owner
                    .as_deref()
                    .and_then(owner_label)
                    .map(|label| crate::t!("market_browse_ui.settings_label", label = label));
                let management = (owner.as_deref() == Some("wireless"))
                    .then_some(crate::t!("market_browse_ui.settings_plugins_installed"));
                for (label, value) in [
                    (crate::t!("market_browse_ui.settings"), place.as_deref()),
                    (crate::t!("market_browse_ui.manage_in"), management),
                    (crate::t!("market_browse_ui.adds_a_page"), Some(crate::t!("market_browse_ui.no"))),
                    (crate::t!("market_browse_ui.permissions"), permissions),
                ]
                .into_iter()
                .filter_map(|(label, value)| value.map(|value| (label, value)))
                {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(64.0, 16.0), egui::Sense::hover());
                        ui.painter().text(
                            rect.left_center(),
                            egui::Align2::LEFT_CENTER,
                            label,
                            egui::FontId::proportional(12.0),
                            muted_color(ui),
                        );
                        ui.add(egui::Label::new(egui::RichText::new(value).size(12.5)).wrap());
                    });
                }
            });
        if !view.is_read_only() && self.market_status(catalog, entry) == MarketStatus::Update {
            let package = self.records[&entry.id].package.as_ref().unwrap();
            settings_hint(ui, &crate::t!("market_browse_ui.installed_v", arg0 = package.manifest.version));
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let manage = if view.is_read_only() {
                false
            } else {
                let manage = self.market_action_button(ui, catalog, entry, has_cover);
                if catalog.is_official() {
                    self.market_favorite_button(ui, entry);
                }
                manage
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if entry.id == WIRELESS_PLUGIN_ID {
                    ui.hyperlink_to(crate::t!("local_ui.request_device_support"), WIRELESS_FEEDBACK_URL);
                } else if catalog.is_official() && ui.add(egui::Button::new(crate::t!("local_ui.report_issue")).frame(false)).clicked() {
                    request_plugin_feedback(ui, &entry.id, &entry.name, &entry.version);
                }
            });
            manage
        })
        .inner
    }

    fn market_favorite_button(&mut self, ui: &mut egui::Ui, entry: &market::Entry) {
        let saved = self.is_favorite(&entry.id);
        if heart(ui, &entry.id, saved).clicked() {
            if let Err(error) = self.set_favorite(entry, !saved) {
                self.notice = error.to_string();
            }
        }
    }

    fn market_action_button(
        &mut self,
        ui: &mut egui::Ui,
        catalog: &market::Catalog,
        entry: &market::Entry,
        has_cover: bool,
    ) -> bool {
        let state = self.market_status(catalog, entry);
        if self.market_job_id() == Some(entry.id.as_str()) {
            // 安装中：按钮保持原位，文字换成转圈。
            let label = if state == MarketStatus::Update { crate::t!("local_ui.update") } else { crate::t!("market_browse_ui.install") };
            let button = egui::Button::new(egui::RichText::new(label).color(Color32::TRANSPARENT))
                .fill(plugin_accent(ui))
                .corner_radius(6.0);
            let response = ui.add_enabled(false, button);
            let size = response.rect.height() * 0.55;
            egui::Spinner::new()
                .size(size)
                .color(Color32::WHITE)
                .paint_at(ui, egui::Rect::from_center_size(response.rect.center(), egui::vec2(size, size)));
            ui.ctx().request_repaint();
            return false;
        }
        let label = match state {
            MarketStatus::Install => crate::t!("market_browse_ui.install"),
            MarketStatus::Update => crate::t!("local_ui.update"),
            MarketStatus::Installed => {
                let green = ok_color(ui);
                let response = ui
                    .add(
                        egui::Button::new(egui::RichText::new(crate::t!("local_ui.installed")).color(green))
                            .fill(color(ui.ctx(), Color32::from_rgb(31, 53, 39), Color32::from_rgb(227, 243, 232)))
                            .stroke(egui::Stroke::NONE)
                            .corner_radius(6.0),
                    )
                    .on_hover_text(crate::t!("market_browse_ui.manage_under_installed"));
                return response.clicked();
            }
            MarketStatus::OtherSource => {
                settings_hint(ui, crate::t!("market_browse_ui.installed_from_another_source"));
                return false;
            }
            MarketStatus::Unavailable => {
                settings_hint(ui, crate::t!("market_browse_ui.newer_version_installed"));
                return false;
            }
            MarketStatus::Revoked => {
                ui.colored_label(warn_color(ui), crate::t!("market_browse_ui.version_withdrawn"));
                return false;
            }
        };
        let _ = has_cover;
        let mut response = ui.add_enabled(!self.market_busy(), market_button(ui, label));
        if state == MarketStatus::Update {
            let installed = &self.records[&entry.id].package.as_ref().unwrap().manifest.version;
            response = response.on_hover_text(crate::t!("market_browse_ui.installed_v_installed_update_to_v", installed = installed, arg0 = entry.version));
        }
        if response.clicked() {
            self.notice = self
                .market_action(catalog.is_official(), &entry.id)
                .err()
                .map(|error| error.to_string())
                .unwrap_or_default();
            ui.ctx().request_repaint();
        }
        false
    }

    /// 插件的设置归属：先看目录写明的，再看已安装插件自己的清单；都没有就不归类。
    fn entry_owner(&self, entry: &market::Entry) -> Option<String> {
        entry.owner().map(str::to_owned).or_else(|| {
            let manifest = &self.records.get(&entry.id)?.package.as_ref()?.manifest;
            Some(manifest.owner.clone())
        })
    }

    /// 已安装插件在集市里有新版本时返回新版本号。
    pub(super) fn market_update(&self, id: &str) -> Option<(bool, String)> {
        let record = self.records.get(id)?;
        if !record.from_market {
            return None;
        }
        let catalog = self.market_catalog(record.official_market)?;
        let entry = catalog.entries.iter().find(|entry| entry.id == id)?;
        (self.market_status(&catalog, entry) == MarketStatus::Update)
            .then(|| (record.official_market, entry.version.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn market_search_field_fits_allocated_width() {
        // 搜索框背景矩形（含左右 margin）不应超过调用方分配的宽度，
        // 否则插件页窄布局下右边会溢出到控件区/面板外。
        let ctx = egui::Context::default();
        for width in [165.0_f32, 250.0, 370.0] {
            let mut query = String::new();
            let mut output = ctx.run_ui(Default::default(), |ui| {
                let cursor_x = ui.cursor().min.x;
                let response = controls::search_field(
                    ui,
                    egui::Id::new("market-search-test"),
                    &mut query,
                    width,
                    "搜索",
                );
                assert!(
                    response.rect.width() <= width + 0.5,
                    "分配 {width} 时搜索框画了 {} 宽，超出边界",
                    response.rect.width()
                );
                assert!(
                    (response.rect.left() - cursor_x).abs() <= 0.5,
                    "搜索框左边缘不应被 margin 外扩：cursor {cursor_x} 实际 {}",
                    response.rect.left()
                );
            });
            output.textures_delta.clear();
        }
    }

    #[test]
    fn market_download_totals_use_compact_suffixes() {
        for (count, expected) in [
            (None, "—"),
            (Some(0), "0"),
            (Some(999), "999"),
            (Some(1_000), "1K"),
            (Some(2_400), "2.4K"),
            (Some(999_950), "1M"),
            (Some(1_240_000_000), "1.2B"),
        ] {
            assert_eq!(compact(count), expected);
        }
    }

    #[test]
    fn market_sort_orders_downloads_and_release_dates_with_stable_ties() {
        let entry = |id: &str, date: Option<&str>| market::Entry {
            id: id.to_owned(),
            name: id.to_owned(),
            author: "测试".to_owned(),
            version: "1.0.0".to_owned(),
            size: 1,
            sha256: String::new(),
            owner: None,
            presentation: date.map(|date| market::Presentation {
                updated_on: Some(date.to_owned()),
                ..market::Presentation::default()
            }),
            revoked: Default::default(),
        };
        let popular = entry("popular", None);
        let old = entry("old", Some("2026-11-20"));
        let unknown = entry("unknown", Some("2026-11-25"));
        let first = entry("first", Some("2026-11-24"));
        let second = entry("second", Some("2026-11-24"));
        let original = [&unknown, &popular, &old, &first, &second];
        let counts = |id: &str| match id {
            "popular" => Some(100),
            "unknown" => None,
            _ => Some(0),
        };
        let mut entries = original;
        sort_entries(&mut entries, MarketSort::Downloads, counts);
        assert_eq!(
            entries.map(|entry| entry.id.as_str()),
            ["popular", "first", "second", "old", "unknown"]
        );
        entries = original;
        sort_entries(&mut entries, MarketSort::Latest, counts);
        assert_eq!(
            entries.map(|entry| entry.id.as_str()),
            ["unknown", "first", "second", "old", "popular"]
        );
    }
}
