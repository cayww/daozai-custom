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
    /// 星雨：深色底 + 缓慢闪烁的星点（D3D11 egui 粒子）。
    StarRain,
    /// 玻璃透镜：暗色棚灯光学 + 强折射（D3D11 HLSL 玻璃）。
    GlassLens,
    /// 深海：深蓝渐变 + 缓慢波纹（D3D11 egui 绘制）。
    DeepSea,
    /// 极光：深夜蓝底 + 缓慢流动的青绿 / 紫罗兰光带（egui 顶点着色网格）。
    Aurora,
    /// 星空：深蓝夜空 + 闪烁星点、星座连线与周期掠过的流星（egui 绘制叠加）。
    Starfield,
    /// CRT 终端：墨绿荧光屏 + 扫描线 + 缓慢下扫的回扫亮带（egui 绘制）。
    CrtTerminal,
    /// 长虹玻璃：乳白半透底 + 细密竖向圆柱棱纹（egui 顶点着色网格）。
    FlutedGlass,
    /// 熔岩灯：暗红玻璃里几团暖色蜡块缓慢融合、分离（HLSL lava_lamp_ps.bin）。
    LavaLamp,
    /// 霓虹灯管：黑玻璃底 + 青/品红霓虹描边与泛光（HLSL neon_tube_ps.bin）。
    NeonTube,
    /// 冰晶霜花：冰蓝乳白磨砂玻璃 + 边缘冰晶裂纹与霜花（HLSL ice_frost_ps.bin，冬季限定）。
    IceFrost,
    /// 湖面水波：深青湖水 + 缓慢波纹与倒影（HLSL lake_ripple_ps.bin，夏季限定）。
    LakeRipple,
    /// 插件材质：由已启用的插件材质包渲染岛体外观（启用材质时自动固定到此项）。
    PluginMaterial,
}
impl Skin {
    pub const ALL: [Skin; 18] = [
        Skin::Classic, Skin::Cream, Skin::GlassLight, Skin::GlassDark, Skin::Fluid,
        Skin::Liquid, Skin::StarRain, Skin::GlassLens, Skin::DeepSea, Skin::Aurora,
        Skin::Starfield, Skin::CrtTerminal, Skin::FlutedGlass, Skin::LavaLamp, Skin::NeonTube,
        Skin::IceFrost, Skin::LakeRipple, Skin::PluginMaterial,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Self::Classic => "classic", Self::Fluid => "fluid", Self::Cream => "cream",
            Self::GlassLight => "glass_light", Self::GlassDark => "glass", Self::Liquid => "liquid_glass",
            Self::StarRain => "star_rain", Self::GlassLens => "glass_lens", Self::DeepSea => "deep_sea",
            Self::Aurora => "aurora", Self::Starfield => "starfield", Self::CrtTerminal => "crt_terminal", Self::FlutedGlass => "fluted_glass",
            Self::LavaLamp => "lava_lamp", Self::NeonTube => "neon_tube", Self::IceFrost => "ice_frost",
            Self::LakeRipple => "lake_ripple", Self::PluginMaterial => "plugin_material",
        }
    }
    pub fn parse(value: &str) -> Self {
        match value {
            "fluid" => Self::Fluid,
            "cream" => Self::Cream,
            "glass_light" => Self::GlassLight,
            "glass" | "glass_dark" => Self::GlassDark,
            "liquid_glass" | "liquid" => Self::Liquid,
            "star_rain" => Self::StarRain,
            "glass_lens" => Self::GlassLens,
            "deep_sea" => Self::DeepSea,
            "aurora" => Self::Aurora,
            "starfield" | "star_sky" => Self::Starfield,
            "crt_terminal" | "crt" => Self::CrtTerminal,
            "fluted_glass" | "fluted" => Self::FlutedGlass,
            "lava_lamp" | "lava" => Self::LavaLamp,
            "neon_tube" | "neon" => Self::NeonTube,
            "ice_frost" | "frost" => Self::IceFrost,
            "lake_ripple" | "lake" => Self::LakeRipple,
            "plugin_material" | "material" => Self::PluginMaterial,
            _ => Self::Classic,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => crate::t!("model.classic"), Self::Fluid => crate::t!("model.floating_cloud"),
            Self::Cream => crate::t!("model.cream"), Self::GlassLight => crate::t!("model.frosted_light"),
            Self::GlassDark => crate::t!("model.frosted_dark"), Self::Liquid => crate::t!("model.liquid_glass"),
            Self::StarRain => crate::t!("model.star_rain"), Self::GlassLens => crate::t!("model.glass_lens"),
            Self::DeepSea => crate::t!("model.deep_sea"), Self::Aurora => crate::t!("model.aurora"),
            Self::Starfield => crate::t!("model.starfield"),
            Self::CrtTerminal => crate::t!("model.crt_terminal"), Self::FlutedGlass => crate::t!("model.fluted_glass"),
            Self::LavaLamp => crate::t!("model.lava_lamp"), Self::NeonTube => crate::t!("model.neon_tube"),
            Self::IceFrost => crate::t!("model.ice_frost"), Self::LakeRipple => crate::t!("model.lake_ripple"),
            Self::PluginMaterial => crate::t!("model.plugin_material"),
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Classic => crate::t!("model.a_black_island_that_blends_into_the_screen_edge"),
            Self::Fluid => crate::t!("model.a_translucent_skin_tinted_by_album_art_with_a_cu"),
            Self::Cream => crate::t!("model.warm_white_with_dark_brown_text_and_orange_accen"),
            Self::GlassLight => crate::t!("model.light_frosted_glass_with_dark_text_that_adapts_t"),
            Self::GlassDark => crate::t!("model.dark_frosted_glass_with_light_text_that_adapts_t"),
            Self::Liquid => crate::t!("model.liquid_glass_with_gpu_refraction_and_a_live_desk"),
            Self::StarRain => crate::t!("model.star_rain_description"),
            Self::GlassLens => crate::t!("model.glass_lens_description"),
            Self::DeepSea => crate::t!("model.deep_sea_description"),
            Self::Aurora => crate::t!("model.aurora_description"),
            Self::Starfield => crate::t!("model.starfield_description"),
            Self::CrtTerminal => crate::t!("model.crt_terminal_description"),
            Self::FlutedGlass => crate::t!("model.fluted_glass_description"),
            Self::LavaLamp => crate::t!("model.lava_lamp_description"),
            Self::NeonTube => crate::t!("model.neon_tube_description"),
            Self::IceFrost => crate::t!("model.ice_frost_description"),
            Self::LakeRipple => crate::t!("model.lake_ripple_description"),
            Self::PluginMaterial => crate::t!("model.plugin_material_description"),
        }
    }
    /// 该皮肤的外观规格（调色板 / 控件材质 / 着色器后端 / 兜底填充等；单一来源见 `skin_spec`）。
    pub fn spec(self) -> &'static crate::skin_spec::SkinSpec { crate::skin_spec::spec_of(self) }
    /// 是否走 D3D11 HLSL 玻璃折射 pass（液态玻璃 + 玻璃透镜 + 长虹玻璃 + 插件材质）。
    /// 长虹玻璃用 fluted_glass_ps.bin 按棱纹法线折射抓屏桌面，和液态玻璃一样需要 WGC 抓屏。
    pub fn is_gpu_glass(self) -> bool { !matches!(self.spec().shader, crate::skin_spec::ShaderKind::None) }
    /// 是否需要持续动画（星雨星点 + 深海波纹 + 极光光带 + CRT 回扫 + 悬浮云）。
    pub fn animates(self) -> bool { self.spec().animates }
    /// 是否 egui + 系统模糊的毛玻璃（决定边缘高光/内描边等 egui 侧细节）。
    pub fn is_glass(self) -> bool { self.spec().system_blur }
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
/// 岛体大小（百分比）的范围与步进。百分比是相对系统缩放的倍率（旧语义）：
/// 实际画布 = 屏幕缩放 × 百分比，默认 100，上限 200。
pub const ISLAND_SIZE_MIN: u32 = 80;
pub const ISLAND_SIZE_MAX: u32 = 200;
pub const ISLAND_SIZE_STEP: u32 = 5;
/// 水平位置：-100 = 最左，0 = 居中，100 = 最右（按可移动范围的百分比）。
pub const ISLAND_OFFSET_MAX: i32 = 100;
pub fn island_size_value(value: u32) -> u32 {
    let value = value.clamp(ISLAND_SIZE_MIN, ISLAND_SIZE_MAX);
    (value + ISLAND_SIZE_STEP / 2) / ISLAND_SIZE_STEP * ISLAND_SIZE_STEP
}
/// 过渡自测版（18:16 那版曾把岛体大小存成「绝对百分比」= 相对倍率 × 屏幕缩放）写下的值，
/// 折回相对倍率：125% 屏上存 165（1.65 倍）→ 165 / 1.25 = 132 → 130（1.25 × 1.30 = 1.625 倍）。
pub fn fold_absolute_island_size(absolute: u32, native: f32) -> u32 {
    let native = if native.is_finite() && native > 0.0 { native } else { 1.0 };
    island_size_value((absolute as f32 / native).round() as u32)
}
/// 当前显示器的系统缩放（dpi / 96）。仅用于把过渡自测版保存的绝对百分比折回相对倍率。
#[cfg(windows)]
pub fn native_display_scale(display_id: &str) -> f32 {
    let displays = crate::display_layout::connected();
    crate::display_layout::selected(&displays, display_id)
        .map(|d| d.dpi as f32 / 96.0)
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or(1.0)
}
#[cfg(not(windows))]
pub fn native_display_scale(_display_id: &str) -> f32 { 1.0 }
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
    fn skin_keys_round_trip_including_new_d3d11_skins() {
        // 三款新皮肤是 D3D11 原生实现，不再是映射到 Fluid/Liquid 的别名。
        assert_eq!(Skin::parse("star_rain"), Skin::StarRain);
        assert_eq!(Skin::parse("deep_sea"), Skin::DeepSea);
        assert_eq!(Skin::parse("glass_lens"), Skin::GlassLens);
        assert_eq!(Skin::parse("liquid_glass"), Skin::Liquid);
        assert_eq!(Skin::parse("plugin_material"), Skin::PluginMaterial);
        assert_eq!(Skin::ALL.last(), Some(&Skin::PluginMaterial), "插件材质选项排在深海之后");
        assert_eq!(Skin::parse("classic"), Skin::Classic);
        for skin in Skin::ALL {
            assert_eq!(Skin::parse(skin.key()), skin, "{} 的 key 应能往返", skin.key());
        }
    }

    #[test]
    fn new_skins_have_distinct_rendering_paths() {
        // 玻璃透镜/长虹玻璃走 HLSL 玻璃 pass（长虹玻璃折射桌面），星雨/深海/极光/CRT 走 egui 绘制；互不混淆。
        assert!(Skin::GlassLens.is_gpu_glass());
        assert!(!Skin::StarRain.is_gpu_glass());
        assert!(!Skin::DeepSea.is_gpu_glass());
        assert!(!Skin::Aurora.is_gpu_glass());
        assert!(!Skin::CrtTerminal.is_gpu_glass());
        assert!(Skin::FlutedGlass.is_gpu_glass(), "长虹玻璃走 HLSL 棱纹折射 pass");
        assert!(Skin::StarRain.animates());
        assert!(Skin::DeepSea.animates());
        assert!(Skin::Aurora.animates(), "极光光带持续流动，需要动态刷新");
        assert!(Skin::CrtTerminal.animates(), "CRT 回扫亮带与闪烁需要动态刷新");
        assert!(!Skin::FlutedGlass.animates(), "长虹玻璃是静态玻璃，不需要持续重绘");
        assert!(!Skin::GlassLens.animates());
        assert!(!Skin::Liquid.animates(), "液态玻璃自身有独立的形态动画，不靠此标志");
        assert!(Skin::PluginMaterial.is_gpu_glass(), "插件材质走玻璃 pass 绘制材质包");
        assert!(!Skin::PluginMaterial.animates());
    }
}

