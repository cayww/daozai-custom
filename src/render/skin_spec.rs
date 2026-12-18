//! 皮肤外观规格表（SkinSpec）：「每种皮肤长什么样」的单一数据来源。
//!
//! 这些知识以前散在多处：`skin_paint` 调色板、`app_settings::skin_palette`、
//! `app_paint::{glass_fill, preview_fill, glass_rim}`、`quota::deepseek_badge_svg`、
//! `app_frame` 的 HLSL 标志与 `appearance.rs` 的三个谓词——每加一款皮肤都要逐处补 match。
//! 现在统一收在本表：新增皮肤时先在 `Skin` 枚举登记，再在 `TABLE` 补一行；只有该皮肤
//! 真正独有的逻辑才需要落到别处。
//!
//! 表只描述**静态规格**；运行时状态（液态深浅 `liquid_k`、毛玻璃着色 `glass_tint`、
//! 插件材质覆盖、拓扑 settling 回退等）仍由 App 读取规格后自行决定。

use crate::model::Skin;
use eframe::egui;
use crate::skin_paint::{Palette, CREAM, CRT_TERMINAL, FLUTED_GLASS, GLASS_DARK, GLASS_LIGHT, ICE_FROST, LAKE_RIPPLE, LAVA_LAMP, NEON_TUBE};

/// 换色调色板策略。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PaletteKind {
    /// 不换色（内容按深色主题原样绘制）。
    None,
    /// 固定调色板。
    Fixed(Palette),
    /// 随液态皮肤背景明暗（`liquid_k`）在深/浅玻璃调色板之间切换。
    LiquidAdaptive,
}

/// 前景控件材质家族（决定页面走普通矢量还是玻璃控件 / GPU 透镜）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlKind {
    /// 普通矢量控件：胶囊、实心圆底、卡片。
    Flat,
    /// 玻璃控件：玻璃片 / 圆盘 / 凹槽，液态皮肤下配合 GPU 控件透镜。
    Glass,
}

/// 岛体渲染后端（决定 D3D11 pass / HLSL PS 的选择）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderKind {
    /// 不需要 GPU 玻璃 pass。
    None,
    /// 液态玻璃：`glass.hlsl`（含控件透镜与融球水滴）。
    Liquid,
    /// 玻璃透镜：`glass_lens.hlsl`（只画岛体棚灯光学，不画控件）。
    Lens,
    /// 长虹玻璃：`fluted_glass.hlsl`（棱纹折射，不画控件）。
    Fluted,
    /// 熔岩灯：`lava_lamp.hlsl`（`sdf_union3` 暖色蜡团缓慢融合/分离）。
    Lava,
    /// 霓虹灯管：`neon_tube.hlsl`（黑底 + 霓虹描边 + 泛光）。
    Neon,
    /// 冰晶霜花：`ice_frost.hlsl`（冰蓝磨砂玻璃 + 冰晶裂纹，冬季限定）。
    Frost,
    /// 湖面水波：`lake_ripple.hlsl`（深青湖水 + 波纹倒影，夏季限定）。
    Ripple,
    /// 插件材质：由启用的材质包接管岛体外观。
    Material,
}

impl ShaderKind {
    /// 是否是自带独立 HLSL 预编译 PS 的岛体着色器（lens 家族：投影/材质底座语义）。
    pub fn is_hlsl_body(self) -> bool {
        matches!(self, Self::Lens | Self::Fluted | Self::Lava | Self::Neon | Self::Frost | Self::Ripple)
    }
    /// `gpu_glass::set_skin_hlsl` 的编码：0 = 默认/液态/材质，1 = Lens，2 = Fluted，
    /// 3 = Lava，4 = Neon，5 = Frost，6 = Ripple。
    pub fn hlsl_code(self) -> u8 {
        match self {
            Self::Lens => 1,
            Self::Fluted => 2,
            Self::Lava => 3,
            Self::Neon => 4,
            Self::Frost => 5,
            Self::Ripple => 6,
            _ => 0,
        }
    }
}

/// 岛体兜底填充方式（通知胶囊、设置页预览、拓扑 settling 期回退）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyFill {
    /// 固定 RGBA。
    Rgba(u8, u8, u8, u8),
    /// 系统模糊玻璃：底色 rgb 固定，正常态 alpha 由 `glass_tint` 动态给出，预览态用 `preview_alpha`。
    Ground { rgb: (u8, u8, u8), preview_alpha: u8 },
    /// 悬浮云：由专辑取色网格实时合成。
    Fluid,
    /// 液态玻璃 / 插件材质：随 `liquid_k` 在浅底 (248,248,250,215) 与深底 (24,27,33,215) 间切换。
    LiquidAdaptive,
}

/// 皮肤外观规格。
#[derive(Clone, Copy, Debug)]
pub struct SkinSpec {
    /// 换色调色板策略。
    pub palette: PaletteKind,
    /// 前景控件材质家族（`glassy()` 的基础）。
    pub controls: ControlKind,
    /// 内置 HLSL 控件透镜开关（仅液态玻璃；插件材质由 App 按材质清单另行判断）。
    pub hlsl_controls: bool,
    /// 岛体渲染后端。
    pub shader: ShaderKind,
    /// 是否 egui + 系统实时模糊（毛玻璃·浅 / 深）。
    pub system_blur: bool,
    /// 是否需要以 30fps 环境刷新持续重绘。
    pub animates: bool,
    /// 岛体兜底填充。
    pub fill: BodyFill,
    /// 岛体边缘高光强度；`None` 走动态公式 `glass::rim_alpha() * 0.7`，`Some(v)` 固定为该值。
    pub rim_strength: Option<f32>,
    /// DeepSeek 徽章（圆底 fill，描边 rim）十六进制色。
    pub badge: (&'static str, &'static str),
}

const fn spec(
    palette: PaletteKind,
    controls: ControlKind,
    hlsl_controls: bool,
    shader: ShaderKind,
    system_blur: bool,
    animates: bool,
    fill: BodyFill,
    rim_strength: Option<f32>,
    badge: (&'static str, &'static str),
) -> SkinSpec {
    SkinSpec { palette, controls, hlsl_controls, shader, system_blur, animates, fill, rim_strength, badge }
}

use BodyFill::{Fluid, Ground, LiquidAdaptive, Rgba};
use ControlKind::{Flat, Glass};
use PaletteKind::{Fixed, LiquidAdaptive as PaletteAdaptive, None as NoRecolor};
use ShaderKind::{Fluted, Frost, Lava, Lens, Liquid as LiquidShader, Material, Neon, None as NoShader, Ripple};

/// 规格表：顺序与 `Skin::ALL` 的展示顺序一致（有单测保证覆盖完备且不重复）。
const TABLE: [(Skin, SkinSpec); 18] = [
    (Skin::Classic, spec(NoRecolor, Flat, false, NoShader, false, false, Rgba(0, 0, 0, 255), None, ("#e9edff", "#cfd7ff"))),
    (Skin::Cream, spec(Fixed(CREAM), Flat, false, NoShader, false, false, Rgba(255, 243, 228, 255), None, ("#e9edff", "#dce2fc"))),
    (Skin::GlassLight, spec(Fixed(GLASS_LIGHT), Flat, false, NoShader, true, false, Ground { rgb: (248, 248, 250), preview_alpha: 225 }, Some(0.55), ("#f5f7ff", "#dfe5fa"))),
    (Skin::GlassDark, spec(Fixed(GLASS_DARK), Flat, false, NoShader, true, false, Ground { rgb: (28, 28, 30), preview_alpha: 215 }, None, ("#dce4fa", "#b8c9ec"))),
    (Skin::Fluid, spec(NoRecolor, Flat, false, NoShader, false, true, Fluid, None, ("#dce4fa", "#b8c9ec"))),
    (Skin::Liquid, spec(PaletteAdaptive, Glass, true, LiquidShader, false, false, LiquidAdaptive, None, ("#f5f7ff", "#dfe5fa"))),
    (Skin::StarRain, spec(NoRecolor, Flat, false, NoShader, false, true, Rgba(18, 16, 38, 225), None, ("#d8d2ff", "#b9aeff"))),
    (Skin::GlassLens, spec(PaletteAdaptive, Flat, false, Lens, false, false, Rgba(16, 17, 22, 220), None, ("#f5f7ff", "#dfe5fa"))),
    (Skin::DeepSea, spec(NoRecolor, Flat, false, NoShader, false, true, Rgba(10, 38, 72, 225), None, ("#cfe8ff", "#a8cdf5"))),
    (Skin::Aurora, spec(NoRecolor, Flat, false, NoShader, false, true, Rgba(8, 18, 32, 232), None, ("#d2ecff", "#a9d2f0"))),
    (Skin::Starfield, spec(NoRecolor, Flat, false, NoShader, false, true, Rgba(6, 10, 28, 235), None, ("#d8d2ff", "#b9aeff"))),
    (Skin::CrtTerminal, spec(Fixed(CRT_TERMINAL), Flat, false, NoShader, false, true, Rgba(4, 16, 10, 240), None, ("#d8ffe4", "#a8f0c0"))),
    (Skin::FlutedGlass, spec(Fixed(FLUTED_GLASS), Flat, false, Fluted, false, false, Rgba(236, 240, 246, 225), None, ("#f5f7ff", "#dfe5fa"))),
    (Skin::LavaLamp, spec(Fixed(LAVA_LAMP), Flat, false, Lava, false, true, Rgba(34, 10, 16, 235), None, ("#ffe6d0", "#ffb48a"))),
    (Skin::NeonTube, spec(Fixed(NEON_TUBE), Flat, false, Neon, false, true, Rgba(6, 6, 14, 242), None, ("#e8e2ff", "#c6b4ff"))),
    (Skin::IceFrost, spec(Fixed(ICE_FROST), Flat, false, Frost, false, true, Rgba(236, 244, 253, 230), None, ("#f2f9ff", "#cfe4fb"))),
    (Skin::LakeRipple, spec(Fixed(LAKE_RIPPLE), Flat, false, Ripple, false, true, Rgba(6, 26, 40, 232), None, ("#d6f3ff", "#9cdcf5"))),
    (Skin::PluginMaterial, spec(PaletteAdaptive, Glass, true, Material, false, false, LiquidAdaptive, None, ("#f5f7ff", "#dfe5fa"))),
];

/// 取某款皮肤的外观规格；表未登记时回退 Classic（与 `Skin::parse` 的兜底一致）。
pub fn spec_of(skin: Skin) -> &'static SkinSpec {
    TABLE
        .iter()
        .find(|(s, _)| *s == skin)
        .map(|(_, spec)| spec)
        .unwrap_or(&TABLE[0].1)
}

/// 是否属于「浅色表面」皮肤：奶油 / 毛玻璃浅 / 长虹玻璃。
///
/// 浅色表面的语义按钮（如专注页红/绿分段）要用饱和底 + 纯黑字；
/// 深色表面用中性深底 + 白字。液态玻璃与插件材质的深浅是运行时的
/// （`liquid_k` / 材质覆盖），由 `App::light_surface()` 再结合调色板判定。
pub fn light_surface(skin: Skin) -> bool {
    matches!(skin, Skin::Cream | Skin::GlassLight | Skin::FlutedGlass | Skin::IceFrost)
}

/// 语义强调按钮（专注=红 / 休息=绿，或其它状态色）在给定表面亮度下的配色。
///
/// 返回 `(底色, 悬停底色, 文字色)`：
/// - 浅色表面：饱和强调色底 + 纯黑字（选中用原强调色，未选中兑 35% 白降低层级）；
/// - 深色表面：中性深底（`theme::BTN`），选中混 22% 强调色，文字保持白色。
///
/// 调用方必须把这块图形从自动换色里排除（`ChipGuard::KeepColor`）：公式里已经做了
/// 表面明暗决策，再被调色板映射一次会被去色/翻色。
pub fn status_button_colors(accent: egui::Color32, selected: bool, light: bool) -> (egui::Color32, egui::Color32, egui::Color32) {
    use crate::paint::mix;
    use crate::theme::{BTN, BTN_HOVER, WHITE};
    use egui::Color32;
    if light {
        let base = if selected { accent } else { mix(accent, WHITE, 0.35) };
        let hover = if selected { mix(accent, WHITE, 0.12) } else { mix(accent, WHITE, 0.22) };
        (base, hover, Color32::BLACK)
    } else {
        let base = if selected { mix(BTN, accent, 0.22) } else { BTN };
        let hover = if selected { mix(BTN_HOVER, accent, 0.25) } else { BTN_HOVER };
        (base, hover, WHITE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin_paint::{GLASS_LIGHT_READABLE, CRT_TERMINAL as CRT, FLUTED_GLASS as FLUTED};

    #[test]
    fn table_covers_every_skin_once_in_display_order() {
        let listed: Vec<Skin> = TABLE.iter().map(|(s, _)| *s).collect();
        assert_eq!(listed, Skin::ALL.to_vec(), "规格表必须与 Skin::ALL 一一对应且顺序一致");
        for skin in Skin::ALL {
            let _ = spec_of(skin);
        }
    }

    #[test]
    fn predicates_follow_spec_table() {
        for skin in Skin::ALL {
            let spec = spec_of(skin);
            assert_eq!(skin.is_gpu_glass(), spec.shader != NoShader, "{} is_gpu_glass 由 shader 推导", skin.key());
            assert_eq!(skin.animates(), spec.animates, "{} animates 来自规格表", skin.key());
            assert_eq!(skin.is_glass(), spec.system_blur, "{} is_glass 来自规格表", skin.key());
        }
        // 玻璃透镜 / 长虹玻璃走 HLSL 但不画控件透镜；只有液态玻璃内置控件透镜。
        assert_eq!(spec_of(Skin::GlassLens).shader, Lens);
        assert_eq!(spec_of(Skin::FlutedGlass).shader, Fluted);
        assert!(spec_of(Skin::Liquid).hlsl_controls);
        assert!(!spec_of(Skin::GlassLens).hlsl_controls);
        assert!(!spec_of(Skin::FlutedGlass).hlsl_controls);
        assert_eq!(spec_of(Skin::Liquid).controls, Glass);
        assert_eq!(spec_of(Skin::GlassLens).controls, Flat, "玻璃透镜前景走普通矢量控件");
    }

    #[test]
    fn palettes_match_the_old_skin_palette_mapping() {
        let fixed = |skin: Skin| match spec_of(skin).palette {
            Fixed(p) => Some(p),
            _ => None,
        };
        assert_eq!(fixed(Skin::Cream), Some(CREAM));
        assert_eq!(fixed(Skin::GlassLight), Some(GLASS_LIGHT));
        assert_eq!(fixed(Skin::GlassDark), Some(GLASS_DARK));
        assert_eq!(fixed(Skin::CrtTerminal), Some(CRT));
        assert_eq!(fixed(Skin::FlutedGlass), Some(FLUTED));
        assert_eq!(fixed(Skin::LavaLamp), Some(LAVA_LAMP));
        assert_eq!(fixed(Skin::NeonTube), Some(NEON_TUBE));
        assert_eq!(fixed(Skin::IceFrost), Some(ICE_FROST));
        assert_eq!(fixed(Skin::LakeRipple), Some(LAKE_RIPPLE));
        for skin in [Skin::Classic, Skin::Fluid, Skin::StarRain, Skin::DeepSea, Skin::Aurora, Skin::Starfield] {
            assert_eq!(spec_of(skin).palette, NoRecolor, "{} 不换色", skin.key());
        }
        for skin in [Skin::Liquid, Skin::GlassLens, Skin::PluginMaterial] {
            assert_eq!(spec_of(skin).palette, PaletteAdaptive, "{} 随 liquid_k 深浅自适应", skin.key());
        }
        // 自适应时浅底用可读版浅玻璃（辅助灰字更深），深底用深玻璃。
        assert!(GLASS_LIGHT_READABLE.glass_chrome);
        assert_ne!(GLASS_LIGHT_READABLE.lift, GLASS_LIGHT.lift);
    }

    #[test]
    fn badge_colors_are_hex_and_rendered_values_match() {
        for skin in Skin::ALL {
            let (fill, rim) = spec_of(skin).badge;
            assert!(fill.starts_with('#') && fill.len() == 7, "{} fill={fill}", skin.key());
            assert!(rim.starts_with('#') && rim.len() == 7, "{} rim={rim}", skin.key());
        }
        // 旧逻辑：奶油与经典共用浅蓝白底但描边不同；浅玻璃族与长虹共用一组。
        assert_eq!(spec_of(Skin::Cream).badge, ("#e9edff", "#dce2fc"));
        assert_eq!(spec_of(Skin::FlutedGlass).badge, ("#f5f7ff", "#dfe5fa"));
        assert_eq!(spec_of(Skin::Classic).badge.1, "#cfd7ff");
    }

    #[test]
    fn fallback_fills_match_the_old_glass_fill_values() {
        assert_eq!(spec_of(Skin::Classic).fill, Rgba(0, 0, 0, 255));
        assert_eq!(spec_of(Skin::Cream).fill, Rgba(255, 243, 228, 255));
        assert_eq!(spec_of(Skin::GlassDark).fill, Ground { rgb: (28, 28, 30), preview_alpha: 215 });
        assert_eq!(spec_of(Skin::GlassLight).fill, Ground { rgb: (248, 248, 250), preview_alpha: 225 });
        assert_eq!(spec_of(Skin::StarRain).fill, Rgba(18, 16, 38, 225));
        assert_eq!(spec_of(Skin::GlassLens).fill, Rgba(16, 17, 22, 220));
        assert_eq!(spec_of(Skin::DeepSea).fill, Rgba(10, 38, 72, 225));
        assert_eq!(spec_of(Skin::Aurora).fill, Rgba(8, 18, 32, 232));
        assert_eq!(spec_of(Skin::CrtTerminal).fill, Rgba(4, 16, 10, 240));
        assert_eq!(spec_of(Skin::FlutedGlass).fill, Rgba(236, 240, 246, 225));
        assert_eq!(spec_of(Skin::Fluid).fill, Fluid);
        assert_eq!(spec_of(Skin::Liquid).fill, LiquidAdaptive);
        assert_eq!(spec_of(Skin::PluginMaterial).fill, LiquidAdaptive);
        assert_eq!(spec_of(Skin::GlassLight).rim_strength, Some(0.55));
        assert_eq!(spec_of(Skin::Cream).rim_strength, None);
    }

    #[test]
    fn light_surface_matches_the_light_skins() {
        for skin in [Skin::Cream, Skin::GlassLight, Skin::FlutedGlass, Skin::IceFrost] {
            assert!(light_surface(skin), "{} 是浅色表面", skin.key());
        }
        for skin in [Skin::Classic, Skin::GlassDark, Skin::Fluid, Skin::StarRain, Skin::DeepSea, Skin::Aurora, Skin::CrtTerminal, Skin::Liquid, Skin::GlassLens, Skin::LavaLamp, Skin::NeonTube, Skin::LakeRipple, Skin::PluginMaterial] {
            assert!(!light_surface(skin), "{} 不是静态浅色表面（液态/材质由运行时调色板判定）", skin.key());
        }
        // 新 HLSL 皮肤：独立预编译 PS 编码 + 是否需要持续动画。
        assert_eq!((spec_of(Skin::LavaLamp).shader, spec_of(Skin::LavaLamp).animates), (Lava, true));
        assert_eq!((spec_of(Skin::NeonTube).shader, spec_of(Skin::NeonTube).animates), (Neon, true));
        assert_eq!((spec_of(Skin::IceFrost).shader, spec_of(Skin::IceFrost).animates), (Frost, true));
        assert_eq!((spec_of(Skin::LakeRipple).shader, spec_of(Skin::LakeRipple).animates), (Ripple, true));
        assert_eq!(Lava.hlsl_code(), 3);
        assert_eq!(Neon.hlsl_code(), 4);
        assert_eq!(Frost.hlsl_code(), 5);
        assert_eq!(Ripple.hlsl_code(), 6);
        assert!(Lava.is_hlsl_body() && !NoShader.is_hlsl_body() && !Material.is_hlsl_body());
    }

    #[test]
    fn status_button_colors_are_saturated_with_black_ink_on_light_and_neutral_on_dark() {
        use crate::paint::mix;
        use crate::theme::{BTN, BTN_HOVER, RED_TOP, SOFT_GREEN, WHITE};
        use egui::Color32;
        // 浅色表面：选中=原强调色，未选中=兑 35% 白；悬停同理；文字纯黑。
        let (base, hover, ink) = status_button_colors(RED_TOP, true, true);
        assert_eq!((base, hover), (RED_TOP, mix(RED_TOP, WHITE, 0.12)));
        assert_eq!(ink, Color32::BLACK);
        let (base, hover, ink) = status_button_colors(SOFT_GREEN, false, true);
        assert_eq!((base, hover), (mix(SOFT_GREEN, WHITE, 0.35), mix(SOFT_GREEN, WHITE, 0.22)));
        assert_eq!(ink, Color32::BLACK);
        // 深色表面：中性深底；选中混 22% 强调色；文字白色。
        let (base, hover, ink) = status_button_colors(RED_TOP, false, false);
        assert_eq!((base, hover, ink), (BTN, BTN_HOVER, WHITE));
        let (base, hover, _) = status_button_colors(SOFT_GREEN, true, false);
        assert_eq!((base, hover), (mix(BTN, SOFT_GREEN, 0.22), mix(BTN_HOVER, SOFT_GREEN, 0.25)));
    }
}
