//! 控件绘制套件（ControlKit）：把「普通矢量控件 / 玻璃控件（GPU 透镜 + 矢量兜底）」的
//! 状态判断与外观配方收在一处。
//!
//! 以前每个页面都要自己写：
//! `if glassy { if ctl_on_gpu(ctl) { ... } else { gpu_preview_* } } else { capsule }`，
//! 还要自己取 `ctl_scale`。现在页面只描述「这是什么控件、普通皮肤长什么样」，
//! 玻璃与否、GPU 是否接管、控件弹簧缩放全由本套件决定：
//!
//! - 组合来源：[`ControlKit`] 由 `App::controls()` 每帧按 `SkinSpec.controls`
//!   （`skin_spec::ControlKind`）、`ctl_glass_ready` 与控件弹簧快照构造；
//! - 组件：[`chip`](ControlKit::chip) 胶囊/玻璃按钮、[`material_chip`](ControlKit::material_chip)
//!   材质层胶囊、[`soft_capsule`](ControlKit::soft_capsule) 矢量玻璃胶囊、
//!   [`disc`](ControlKit::disc) 圆形图标控件、[`panel`](ControlKit::panel) 面板底板、
//!   [`groove`](ControlKit::groove) 进度条底槽、[`selected`](ControlKit::selected) 选中态底片。
//!
//! 视觉配方与改造前逐项一致（预览白度 / 半径 / 缩放策略都以原调用点为准）。

use super::{
    capsule, chrome_mark, chrome_since, glass_capsule, glass_chip, glass_groove,
    gpu_preview_chip, gpu_preview_disc, keep_color_since, material_capsule, mix, Card,
};
use crate::core::ctl::{Ctl, CTL_N};
use eframe::egui::{Color32, Response};

/// 本帧控件绘制快照。
#[derive(Clone, Copy)]
pub struct ControlKit {
    glass: bool,
    glass_ready: bool,
    scale: [f32; CTL_N],
    gpu: [bool; CTL_N],
}

impl ControlKit {
    pub(crate) fn new(glass: bool, glass_ready: bool, scale: [f32; CTL_N], gpu: [bool; CTL_N]) -> Self {
        Self { glass, glass_ready, scale, gpu }
    }

    /// 普通皮肤（无玻璃控件）的套件；所有玻璃分支退化为普通矢量控件。
    #[cfg(test)]
    pub(crate) fn flat() -> Self {
        Self { glass: false, glass_ready: false, scale: [1.0; CTL_N], gpu: [false; CTL_N] }
    }

    /// 前景是否玻璃控件家族（液态玻璃 / 玻璃前景材质）。
    pub(crate) fn is_glass(&self) -> bool {
        self.glass
    }

    /// 某个控件本帧是否已由 GPU 透镜接管（真折射玻璃底）。
    /// 普通皮肤永远为 false（即使控件表里残留了上一帧的 GPU 标记）。
    pub(crate) fn on_gpu(&self, ctl: Ctl) -> bool {
        self.glass && self.gpu[ctl.idx()]
    }

    /// 控件弹簧缩放（入场张开 + 按压回弹）。
    pub(crate) fn scale(&self, ctl: Ctl) -> f32 {
        self.scale[ctl.idx()]
    }

    /// 胶囊 / 玻璃控件按钮。
    ///
    /// - 普通皮肤：按 [`ChipStyle::flat`] 画胶囊（悬停提亮、按压缩放）或静态底板；
    /// - 玻璃皮肤：命中区 + 弹簧缩放画布；未上 GPU（或 `always_preview`）时画矢量玻璃片
    ///   [`gpu_preview_chip`]，GPU 接管后按 `gpu_hover` / `gpu_selected` 补淡白底。
    ///
    /// `selected` 为选中态：玻璃皮肤改用 `style.selected` 预览配方；
    /// 普通皮肤的选中配色由调用方算好放进 `flat` / `base`、`hover`。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn chip<'a>(
        &self,
        c: &Card<'a>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        id: &str,
        ctl: Ctl,
        style: ChipStyle,
        selected: bool,
    ) -> (Response, Card<'a>) {
        // 需要保留配色/材质白边的区段：先记起点，画完再登记 tone 区间。
        let guard_from = match style.guard {
            ChipGuard::None => None,
            ChipGuard::KeepColor | ChipGuard::GlassChrome => Some(chrome_mark(c)),
        };
        let out = if !self.glass {
            match style.flat {
                ChipFlat::Capsule { base, hover } => capsule(c, x, y, w, h, id, base, hover),
                ChipFlat::Plate(fill) => {
                    c.fill(x, y, w, h, style.radius.unwrap_or(h * 0.5), fill);
                    let r = c.hit(x, y, w, h, id);
                    (r, c.scaled_static(x + w * 0.5, y + h * 0.5, 1.0))
                }
            }
        } else {
            let r = c.hit(x, y, w, h, id);
            let (hv, _) = c.hover_t(&r);
            let s = self.scale[ctl.idx()];
            let card = if style.damp_text {
                c.scaled_text_damped(x + w * 0.5, y + h * 0.5, s).unsnapped()
            } else {
                c.scaled(x + w * 0.5, y + h * 0.5, s).unsnapped()
            };
            let gpu = self.gpu[ctl.idx()];
            let look = if selected { style.selected.unwrap_or(style.idle) } else { style.idle };
            let radius = style.radius.unwrap_or(h * 0.5);
            // 矢量玻璃预览：未上 GPU 时兜底；always_preview 时即使接管也保留（选中态染色）。
            if !gpu || style.always_preview {
                gpu_preview_chip(&card, x, y, w, h, radius, preview_fill(look, hv));
            }
            if gpu {
                // GPU 透镜自己不随悬停变亮：按需补一层很淡的白（保住「这个能点」的反馈）。
                let hover_radius = style.hover_radius.unwrap_or(radius);
                if let Some((base, boost)) = style.gpu_hover {
                    if hv > 0.01 {
                        card.fill(x, y, w, h, hover_radius, Color32::from_white_alpha((base + boost * hv) as u8));
                    }
                }
                // 选中态在 GPU 接管后靠一层淡白/染色底保留开关状态。
                if let Some((base, boost)) = style.gpu_selected {
                    if selected {
                        card.fill(x, y, w, h, radius, Color32::from_white_alpha((base + boost * hv) as u8));
                    }
                }
            }
            (r, card)
        };
        match style.guard {
            ChipGuard::None => {}
            ChipGuard::KeepColor => {
                if let Some(from) = guard_from {
                    keep_color_since(c, from);
                }
            }
            ChipGuard::GlassChrome => {
                if let Some(from) = guard_from {
                    chrome_since(c, from);
                }
            }
        }
        out
    }

    /// 材质层胶囊：玻璃皮肤走 [`material_capsule`]（`ctl_glass_ready` 就绪时交给 GPU 透镜，
    /// 否则矢量预览兜底），普通皮肤为胶囊。
    /// `selected` 为 Some 时，GPU 透镜就绪后再叠一层选中底色（材质层自己的白雾不含选中态）。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn material_chip<'a>(
        &self,
        c: &Card<'a>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        id: &str,
        base: Color32,
        hover: Color32,
        level: f32,
        boost: f32,
        selected: Option<Color32>,
    ) -> (Response, Card<'a>) {
        let glass = self.glass.then_some((self.glass_ready, level, boost));
        let (r, b) = material_capsule(c, x, y, w, h, id, base, hover, glass);
        if self.glass && self.glass_ready {
            if let Some(fill) = selected {
                let from = chrome_mark(c);
                b.fill(x, y, w, h, h * 0.5, fill);
                chrome_since(c, from);
            }
        }
        (r, b)
    }

    /// 矢量玻璃胶囊（不走 GPU 透镜，直接玻璃片 + 按压缩放）：普通皮肤为胶囊。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn soft_capsule<'a>(
        &self,
        c: &Card<'a>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        id: &str,
        base: Color32,
        hover: Color32,
        level: f32,
        boost: f32,
    ) -> (Response, Card<'a>) {
        if self.glass {
            glass_capsule(c, x, y, w, h, id, level, boost)
        } else {
            capsule(c, x, y, w, h, id, base, hover)
        }
    }

    /// 圆形图标控件底板。命中响应由调用方创建（可能带悬停提示或自定义宽度），
    /// 这里只负责画底板并返回跟随弹簧缩放的内容画布（图标画在它上面）。
    pub(crate) fn disc<'a>(
        &self,
        c: &Card<'a>,
        cx: f32,
        cy: f32,
        ctl: Ctl,
        response: &Response,
        style: DiscStyle,
    ) -> Card<'a> {
        let (hv, _) = c.hover_t(response);
        let s = self.scale[ctl.idx()];
        let card = c.scaled(cx, cy, s).unsnapped();
        if self.glass {
            if !self.gpu[ctl.idx()] {
                // GPU 接管前只给淡底，不画白边；接管后由 shader 画透镜。
                if style.active {
                    gpu_preview_disc(&card, cx, cy, style.radius, style.preview.0 + style.preview.1 * hv);
                }
            } else if let Some(a) = style.gpu_hover {
                // GPU 玻璃自己不跟悬停变亮，补一层很淡的白保住可点反馈。
                if style.active && hv > 0.01 {
                    c.faded(hv).circle(cx, cy, style.radius, Color32::from_white_alpha(a as u8));
                }
            }
        } else if style.active {
            match style.flat {
                DiscFlat::Solid { r, base, hover } => {
                    card.circle(cx, cy, r, mix(base, hover, hv));
                }
                DiscFlat::HoverRing { r, alpha: a } => {
                    if hv > 0.01 {
                        c.faded(hv).circle(cx, cy, r, Color32::from_white_alpha(a as u8));
                    }
                }
            }
        }
        card
    }

    /// 面板 / 卡片底板：普通皮肤实心填充 `flat`；玻璃皮肤用玻璃片 [`glass_chip`]
    /// （带材质标记，浅材质下不参与换色）。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn panel(&self, c: &Card, x: f32, y: f32, w: f32, h: f32, radius: f32, level: f32, flat: Color32) {
        if self.glass {
            glass_chip(c, x, y, w, h, radius, level);
        } else {
            c.fill(x, y, w, h, radius, flat);
        }
    }

    /// 进度条底槽：玻璃皮肤为凹槽玻璃 [`glass_groove`]，普通皮肤实心 `flat`（圆角 = 高度一半）。
    pub(crate) fn groove(&self, c: &Card, x: f32, y: f32, w: f32, h: f32, flat: Color32) {
        if self.glass {
            glass_groove(c, x, y, w, h);
        } else {
            c.fill(x, y, w, h, h * 0.5, flat);
        }
    }

    /// 选中态底片（分栏 tab 的选中底）：普通皮肤实心填充 `flat`；
    /// 玻璃皮肤在 GPU 未接管时画矢量预览玻璃片，接管后由透镜表达（不再叠底）。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn selected(
        &self,
        c: &Card,
        ctl: Ctl,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        flat: Color32,
        preview: PreviewSpec,
    ) {
        if !self.glass {
            c.fill(x, y, w, h, radius, flat);
        } else if !self.gpu[ctl.idx()] {
            gpu_preview_chip(c, x, y, w, h, radius, preview_fill(preview, 0.0));
        }
    }
}

/// 玻璃态矢量预览配方。
#[derive(Clone, Copy)]
pub(crate) struct PreviewSpec {
    /// 白玻璃叠加：`alpha = base + boost·hover`（0..255）。
    pub white: (f32, f32),
    /// 与白色按 hover 混合的染色底（None = 纯白玻璃）。
    pub tint: Option<Color32>,
}

impl PreviewSpec {
    /// 纯白玻璃：`alpha = base + boost·hover`。
    pub(crate) const fn white(base: f32, boost: f32) -> Self {
        Self { white: (base, boost), tint: None }
    }

    /// 染色玻璃：固定染色底 `tint`，悬停时向白色 (`base + boost·hover`) 混合。
    pub(crate) const fn tinted(tint: Color32, base: f32, boost: f32) -> Self {
        Self { white: (base, boost), tint: Some(tint) }
    }
}

fn preview_fill(spec: PreviewSpec, hover: f32) -> Color32 {
    let a = (spec.white.0 + spec.white.1 * hover).clamp(0.0, 255.0) as u8;
    let white = Color32::from_white_alpha(a);
    match spec.tint {
        Some(tint) => mix(tint, white, hover),
        None => white,
    }
}

/// 普通皮肤下胶囊按钮的形态。
#[derive(Clone, Copy)]
pub(crate) enum ChipFlat {
    /// 胶囊：悬停提亮、按压缩放（`paint::capsule`）。
    Capsule { base: Color32, hover: Color32 },
    /// 静态底板：实心填充，不缩放、不响应悬停（邮件账号筛选 chip）。
    Plate(Color32),
}

/// 玻璃材质的保护方式（skin_paint 换色时跳过这段图形）。
#[derive(Clone, Copy)]
pub(crate) enum ChipGuard {
    /// 不保护，参与通用换色。
    None,
    /// 保留原色（选中态红/绿强调底，不被材质调色板去色成灰）。
    KeepColor,
    /// 保留玻璃白边（与 GPU 着色器恒白边一致，避免翻页时黑边跳白边）。
    GlassChrome,
}

/// 胶囊 / 玻璃按钮的外观配方。
#[derive(Clone, Copy)]
pub(crate) struct ChipStyle {
    /// 普通皮肤形态。
    pub flat: ChipFlat,
    /// 玻璃态矢量预览（普通 / 未选中态）。
    pub idle: PreviewSpec,
    /// 玻璃态矢量预览（选中态）；None 表示与 `idle` 相同。
    pub selected: Option<PreviewSpec>,
    /// GPU 透镜接管后的悬停提亮补偿 `(base, boost)`，None = 不补。
    pub gpu_hover: Option<(f32, f32)>,
    /// GPU 透镜接管且选中时叠加的淡白底 `(base, boost)`，None = 不补。
    pub gpu_selected: Option<(f32, f32)>,
    /// 预览 / GPU 选中底圆角（None = 高度一半）。
    pub radius: Option<f32>,
    /// GPU 悬停补偿的圆角（None = `radius`）。
    pub hover_radius: Option<f32>,
    /// 即使 GPU 接管也保留矢量预览（靠染色表达选中态的分段按钮）。
    pub always_preview: bool,
    /// 文字按弹簧阻尼缩放（`scaled_text_damped`）；false 用 `scaled`。
    pub damp_text: bool,
    /// 换色保护方式。
    pub guard: ChipGuard,
}

impl ChipStyle {
    /// 普通皮肤胶囊 + 白玻璃预览（`alpha = 12 + 16·hover`）。
    pub(crate) fn capsule(base: Color32, hover: Color32) -> Self {
        Self {
            flat: ChipFlat::Capsule { base, hover },
            idle: PreviewSpec::white(12.0, 16.0),
            selected: None,
            gpu_hover: None,
            gpu_selected: None,
            radius: None,
            hover_radius: None,
            always_preview: false,
            damp_text: true,
            guard: ChipGuard::None,
        }
    }

    /// 普通皮肤静态底板 + 白玻璃预览。
    pub(crate) fn plate(fill: Color32) -> Self {
        Self { flat: ChipFlat::Plate(fill), ..Self::capsule(fill, fill) }
    }

    pub(crate) fn preview(mut self, idle: PreviewSpec) -> Self {
        self.idle = idle;
        self
    }

    pub(crate) fn selected(mut self, spec: PreviewSpec) -> Self {
        self.selected = Some(spec);
        self
    }

    pub(crate) fn gpu_hover(mut self, base: f32, boost: f32) -> Self {
        self.gpu_hover = Some((base, boost));
        self
    }

    pub(crate) fn gpu_selected(mut self, base: f32, boost: f32) -> Self {
        self.gpu_selected = Some((base, boost));
        self
    }

    pub(crate) fn radius(mut self, r: f32) -> Self {
        self.radius = Some(r);
        self
    }

    pub(crate) fn hover_radius(mut self, r: f32) -> Self {
        self.hover_radius = Some(r);
        self
    }

    pub(crate) fn always_preview(mut self) -> Self {
        self.always_preview = true;
        self
    }

    pub(crate) fn damp_text(mut self, on: bool) -> Self {
        self.damp_text = on;
        self
    }

    pub(crate) fn guard(mut self, guard: ChipGuard) -> Self {
        self.guard = guard;
        self
    }
}

/// 普通皮肤下圆形控件的底板形态。
#[derive(Clone, Copy)]
pub(crate) enum DiscFlat {
    /// 始终绘制的实心圆底（专注页重置按钮 / 翻页箭头）。
    Solid { r: f32, base: Color32, hover: Color32 },
    /// 仅悬停时的淡白圈（媒体圆钮 / 设置齿轮）。
    HoverRing { r: f32, alpha: f32 },
}

/// 圆形图标控件的底板配方。
#[derive(Clone, Copy)]
pub(crate) struct DiscStyle {
    /// 玻璃圆盘半径（矢量预览与 GPU 悬停圈）。
    pub radius: f32,
    /// 矢量预览亮度：`level = base + boost·hover`。
    pub preview: (f32, f32),
    /// 普通皮肤底板形态。
    pub flat: DiscFlat,
    /// GPU 透镜接管后的悬停淡白圈 alpha（媒体按钮 14），None = 不补。
    pub gpu_hover: Option<f32>,
    /// 控件当前是否有效（媒体无歌时不画底板反馈）。
    pub active: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;

    fn rect_fills(ctx: &egui::Context) -> Vec<egui::Color32> {
        let mut shapes = Vec::new();
        ctx.graphics_mut(|g| {
            shapes = g.entry(egui::LayerId::background()).all_entries().map(|e| e.shape.clone()).collect();
        });
        shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(r) if r.fill.a() > 0 => Some(r.fill),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn preview_fill_is_white_or_mixed_tint_by_hover() {
        let white = PreviewSpec::white(12.0, 16.0);
        assert_eq!(preview_fill(white, 0.0), Color32::from_white_alpha(12));
        assert_eq!(preview_fill(white, 1.0), Color32::from_white_alpha(28));
        let tint = crate::paint::alpha(Color32::from_rgb(62, 172, 248), 0.28);
        let spec = PreviewSpec::tinted(tint, 10.0, 12.0);
        // hover=1：完全变成白玻璃；hover=0：纯染色底。
        assert_eq!(preview_fill(spec, 1.0), Color32::from_white_alpha(22));
        assert_eq!(preview_fill(spec, 0.0), tint);
    }

    #[test]
    fn flat_kit_chip_draws_a_plain_capsule() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let c = Card::new(ui, egui::Pos2::ZERO, ui.max_rect());
            let kit = ControlKit::flat();
            kit.chip(&c, 10.0, 10.0, 60.0, 24.0, "t", Ctl::MailSetup,
                ChipStyle::capsule(Color32::from_rgb(1, 2, 3), Color32::WHITE), false);
            let fills = rect_fills(ui.ctx());
            assert_eq!(fills, vec![Color32::from_rgb(1, 2, 3)], "普通皮肤只画胶囊底色，没有玻璃预览");
        });
    }

    #[test]
    fn glass_kit_chip_draws_preview_only_until_gpu_takes_over() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let c = Card::new(ui, egui::Pos2::ZERO, ui.max_rect());
            let mut scale = [1.0f32; CTL_N];
            scale[Ctl::MailSetup.idx()] = 0.94;
            let mut gpu = [false; CTL_N];
            let preview_kit = ControlKit::new(true, false, scale, gpu);
            preview_kit.chip(&c, 10.0, 10.0, 84.0, 26.0, "a", Ctl::MailSetup,
                ChipStyle::capsule(Color32::from_rgb(1, 2, 3), Color32::WHITE), false);
            gpu[Ctl::MailSetup.idx()] = true;
            let gpu_kit = ControlKit::new(true, true, scale, gpu);
            // GPU 接管且非选中：不再画矢量预览。
            gpu_kit.chip(&c, 10.0, 60.0, 84.0, 26.0, "b", Ctl::MailSetup,
                ChipStyle::capsule(Color32::from_rgb(1, 2, 3), Color32::WHITE), false);
            let rects = rect_fills(ui.ctx());
            assert_eq!(rects.len(), 1, "只有未接管 GPU 的那颗画了矢量玻璃预览：{rects:?}");
            assert_eq!(rects[0], Color32::from_white_alpha(12), "默认预览白度 12 + 16·hover（无悬停=12）");
        });
    }

    #[test]
    fn selected_underlay_only_draws_before_gpu_takeover() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let c = Card::new(ui, egui::Pos2::ZERO, ui.max_rect());
            let mut gpu = [false; CTL_N];
            let before = ControlKit::new(true, false, [1.0; CTL_N], gpu);
            before.selected(&c, Ctl::MailTab, 0.0, 0.0, 40.0, 19.0, 6.0, Color32::from_rgb(9, 9, 9), PreviewSpec::white(28.0, 0.0));
            gpu[Ctl::MailTab.idx()] = true;
            let after = ControlKit::new(true, true, [1.0; CTL_N], gpu);
            after.selected(&c, Ctl::MailTab, 50.0, 0.0, 40.0, 19.0, 6.0, Color32::from_rgb(9, 9, 9), PreviewSpec::white(28.0, 0.0));
            // 普通皮肤：实心填充。
            ControlKit::flat().selected(&c, Ctl::MailTab, 100.0, 0.0, 40.0, 19.0, 6.0, Color32::from_rgb(9, 9, 9), PreviewSpec::white(28.0, 0.0));
            let fills = rect_fills(ui.ctx());
            assert_eq!(fills, vec![Color32::from_white_alpha(28), Color32::from_rgb(9, 9, 9)], "玻璃未接管画预览、接管后不画、普通皮肤实心填充：{fills:?}");
        });
    }
}
