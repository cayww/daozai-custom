//! model 的 appearance 定义。

/// 岛体配色皮肤（与形状独立，可任意组合）。
/// - 经典：纯黑；奶油：暖白底深棕字、橙色强调（参考 Oyen）；
/// - 毛玻璃·浅 / 毛玻璃·深：系统实时模糊 + 浅色或深色玻璃。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Skin {
    #[default]
    Classic,
    Cream,
    GlassLight,
    GlassDark,
    Fluid,
    Liquid,
}
impl Skin {
    pub const ALL: [Skin; 6] = [Skin::Classic, Skin::Cream, Skin::GlassLight, Skin::GlassDark, Skin::Fluid, Skin::Liquid];
    pub fn key(self) -> &'static str {
        match self { Self::Classic => "classic", Self::Fluid => "fluid", Self::Cream => "cream", Self::GlassLight => "glass_light", Self::GlassDark => "glass", Self::Liquid => "liquid_glass" }
    }
    pub fn parse(value: &str) -> Self {
        match value {
            "fluid" => Self::Fluid,
            "cream" => Self::Cream,
            "glass_light" => Self::GlassLight,
            "glass" | "glass_dark" => Self::GlassDark,
            "liquid_glass" | "liquid" => Self::Liquid,
            // 上游这三款外观依赖 wgpu/D3D12 渲染的玻璃透镜，定到定制版已有的 D3D11 实现：
            // 星雨 / 深海 → 浮动云，玻璃透镜 → D3D11 液态玻璃。
            "star_rain" | "deep_sea" => Self::Fluid,
            "glass_lens" => Self::Liquid,
            _ => Self::Classic,
        }
    }
    pub fn label(self) -> &'static str {
        match self { Self::Classic => crate::t!("model.classic"), Self::Fluid => crate::t!("model.floating_cloud"), Self::Cream => crate::t!("model.cream"), Self::GlassLight => crate::t!("model.frosted_light"), Self::GlassDark => crate::t!("model.frosted_dark"), Self::Liquid => crate::t!("model.liquid_glass") }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Classic => crate::t!("model.a_black_island_that_blends_into_the_screen_edge"),
            Self::Fluid => crate::t!("model.a_translucent_skin_tinted_by_album_art_with_a_cu"),
            Self::Cream => crate::t!("model.warm_white_with_dark_brown_text_and_orange_accen"),
            Self::GlassLight => crate::t!("model.light_frosted_glass_with_dark_text_that_adapts_t"),
            Self::GlassDark => crate::t!("model.dark_frosted_glass_with_light_text_that_adapts_t"),
            Self::Liquid => crate::t!("model.liquid_glass_with_gpu_refraction_and_a_live_desk"),
        }
    }
    pub fn is_glass(self) -> bool { matches!(self, Self::GlassLight | Self::GlassDark) }
}
/// 岛体形状：贴着屏幕顶边的刘海，或悬浮在顶边下方的胶囊。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IslandShape {
    #[default]
    Notch,
    Pill,
}
impl IslandShape {
    pub const ALL: [IslandShape; 2] = [IslandShape::Notch, IslandShape::Pill];
    pub fn key(self) -> &'static str {
        match self { Self::Notch => "notch", Self::Pill => "pill" }
    }
    pub fn parse(value: &str) -> Self {
        match value { "pill" => Self::Pill, _ => Self::Notch }
    }
    pub fn label(self) -> &'static str {
        match self { Self::Notch => crate::t!("model.notch"), Self::Pill => crate::t!("model.pill") }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Notch => crate::t!("model.a_notch_with_curved_shoulders_that_sit_flush_wit"),
            Self::Pill => crate::t!("model.a_rounded_pill_that_floats_just_inside_the_scree"),
        }
    }
}
/// 岛体停靠的屏幕边缘：顶部为横向刘海 / 胶囊，左右两侧为竖向排列。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dock {
    #[default]
    Top,
    /// 底部停靠（上游 v0.6.70：向上展开并跟随自动隐藏的任务栏）。
    Bottom,
    Left,
    Right,
}
impl Dock {
    pub const ALL: [Dock; 4] = [Dock::Top, Dock::Bottom, Dock::Left, Dock::Right];
    pub fn key(self) -> &'static str {
        match self { Self::Top => "top", Self::Bottom => "bottom", Self::Left => "left", Self::Right => "right" }
    }
    pub fn parse(value: &str) -> Self {
        match value { "bottom" => Self::Bottom, "left" => Self::Left, "right" => Self::Right, _ => Self::Top }
    }
    pub fn label(self) -> &'static str {
        match self { Self::Top => crate::t!("model.top"), Self::Bottom => crate::t!("model.bottom"), Self::Left => crate::t!("model.left"), Self::Right => crate::t!("model.right") }
    }
    pub fn is_side(self) -> bool { matches!(self, Self::Left | Self::Right) }
}
/// 岛体大小（百分比）的范围与步进。
pub const ISLAND_SIZE_MIN: u32 = 80;
pub const ISLAND_SIZE_MAX: u32 = 140;
pub const ISLAND_SIZE_STEP: u32 = 5;
/// 水平位置：-100 = 最左，0 = 居中，100 = 最右（按可移动范围的百分比）。
pub const ISLAND_OFFSET_MAX: i32 = 100;
pub fn island_size_value(value: u32) -> u32 {
    let value = value.clamp(ISLAND_SIZE_MIN, ISLAND_SIZE_MAX);
    (value + ISLAND_SIZE_STEP / 2) / ISLAND_SIZE_STEP * ISLAND_SIZE_STEP
}
/// 收起时与时钟并排显示的日期（上游 v0.6.70 常驻日期）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResidentDate {
    #[default]
    Off,
    Gregorian,
    LunarOnly,
    Lunar,
}
impl ResidentDate {
    pub fn key(self) -> &'static str {
        match self { Self::Off => "off", Self::Gregorian => "gregorian", Self::LunarOnly => "lunar-only", Self::Lunar => "lunar" }
    }
    pub fn parse(value: &str) -> Self {
        match value { "gregorian" => Self::Gregorian, "lunar-only" => Self::LunarOnly, "lunar" => Self::Lunar, _ => Self::Off }
    }
}
/// 液态玻璃深/浅主题由谁决定。
/// - 自动（默认）：按抓屏背景亮度切换，沿用相对亮度 0.23/0.39 滞回 + 指数平滑；
/// - 深 / 浅：用户固定指定，忽略背景采样。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LiquidTheme {
    #[default]
    Auto,
    Dark,
    Light,
}
impl LiquidTheme {
    pub const ALL: [LiquidTheme; 3] = [LiquidTheme::Auto, LiquidTheme::Dark, LiquidTheme::Light];
    pub fn key(self) -> &'static str {
        match self { Self::Auto => "auto", Self::Dark => "dark", Self::Light => "light" }
    }
    pub fn parse(value: &str) -> Self {
        match value { "dark" => Self::Dark, "light" => Self::Light, _ => Self::Auto }
    }
    /// 自动模式下由亮度算出的目标（1 = 浅底深字，0 = 深底白字）；手动模式直接固定。
    pub fn target(self, luma: f32, current: f32) -> f32 {
        match self {
            Self::Dark => 0.0,
            Self::Light => 1.0,
            // 阈值按 WCAG 相对亮度：0.23/0.39 ≈ 原 sRGB 均值的 0.52/0.66。
            Self::Auto => if luma > 0.39 { 1.0 } else if luma < 0.23 { 0.0 } else { current },
        }
    }

    /// 自动模式用 OKLab 感知亮度 L* 判断深/浅：0.61/0.73 对应 WCAG 0.23/0.39
    /// 的 sRGB 灰阶分界，但更贴近「看起来是深还是浅」。WCAG luma 另用于文字对比度。
    pub fn target_tone(self, tone: f32, current: f32) -> f32 {
        match self {
            Self::Dark => 0.0,
            Self::Light => 1.0,
            Self::Auto => if tone > 0.73 { 1.0 } else if tone < 0.61 { 0.0 } else { current },
        }
    }
}


#[cfg(test)]
mod tests {
    use super::Skin;

    #[test]
    fn upstream_d3d12_skin_keys_map_to_d3d11_skins() {
        // 这些上游皮质光键值搞不要求 D3D12撒染，全部落到定制版 D3D11 皮质。
        assert_eq!(Skin::parse("star_rain"), Skin::Fluid);
        assert_eq!(Skin::parse("deep_sea"), Skin::Fluid);
        assert_eq!(Skin::parse("glass_lens"), Skin::Liquid);
        assert_eq!(Skin::parse("liquid_glass"), Skin::Liquid);
        assert_eq!(Skin::parse("classic"), Skin::Classic);
    }
}
