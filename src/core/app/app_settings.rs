//! App 的 settings 相关方法。
use super::*;

impl App {
    /// 打开插件的设置页（上游 v0.6.70 插件市场）。
    #[cfg(feature="sdk-js")]
    pub(crate) fn open_plugin_settings(&mut self, id: &str) {
        if self.plugins.standalone_settings_pages().any(|(plugin, _)| plugin == id) {
            self.settings_plugin = Some(id.to_owned());
            self.settings_tab = crate::extras::SETTINGS_TAB_PLUGIN_DETAIL;
        } else {
            self.settings_plugin = None;
            self.settings_tab = self.plugins.settings_destination(id)
                .unwrap_or(crate::extras::SETTINGS_TAB_PLUGINS);
        }
        self.open_settings();
    }

    pub fn open_settings(&mut self){
        self.settings_open=true;
        self.settings_focus_requested=true;
        // 更新检测现在由 updates.poll 常驻执行（不再受开关控制），此处无需额外触发。
    }

    pub fn open_settings_category(&mut self,category:usize){
        self.settings_category=category.min(3);
        self.health_time=false;
        if category==0 || category>=3 {self.settings_tab=if category==0{0}else{6};self.open_settings();return;}
        let page=if category==1{2}else{1};
        self.show_page(page);
        if self.settings.visible_pages[page] && (category==1 || category==2) {self.subpage=Some(page);}
    }

    #[cfg(feature="sdk-js")]
    pub(crate) fn pinned_canvas_theme(&self) -> crate::plugin_canvas_ui::CanvasTheme {
        crate::plugin_canvas_ui::CanvasTheme {
            palette: self.island_palette(),
            accent: None,
            background: self.island_overlay_fill(),
        }
    }

    /// 当前前景是否按「浅色表面」处理（浅底专用语义配色，如专注页红绿分段按钮的纯黑字）。
    /// 先看用户选的皮肤：插件材质可能覆盖 skin_palette() / effective_skin()，
    /// 不能把浅色皮肤判成深色；再兜底看实际调色板（液态浅材质 / 插件浅皮肤）。
    pub(crate) fn light_surface(&self)->bool {
        crate::skin_spec::light_surface(self.settings.skin)
            || self.skin_palette().is_some_and(|p|crate::skin_paint::light_paper(&p))
    }

    /// 当前皮肤的换色调色板（经典为 None）。
    pub(crate) fn skin_palette(&self)->Option<crate::skin_paint::Palette> {
        #[cfg(feature="sdk-js")]
        if let Some(skin)=self.plugins.active_skin() { return Some(skin.palette); }
        // 液态皮肤：文字/描边 ink 随背景明暗切换 —— 深背景白字（GLASS_DARK），
        // 浅背景深墨字（GLASS_LIGHT），让任何壁纸上都看得清。切换阈值走 liquid_k
        // 自带的滞回（相对亮度 0.23/0.39）+ 指数平滑，不会逐帧黑白跳变；玻璃材质深浅仍由
        // liquid_k 驱动 shader。原型 C：先用二选一，实机验证跳变是否可接受。
        // 调色板策略来自皮肤规格表（skin_spec）；星雨/深海是深色底配亮字不换色，
        // CRT 终端墨绿荧光底配荧光绿字，长虹玻璃乳白半透底配深墨字。
        // 只有液态/透镜/插件材质需要看运行时的 liquid_k 滞回决定深/浅色板。
        match self.effective_skin().spec().palette {
            crate::skin_spec::PaletteKind::None=>None,
            crate::skin_spec::PaletteKind::Fixed(p)=>Some(p),
            crate::skin_spec::PaletteKind::LiquidAdaptive=>Some(if self.liquid_k>0.5 {crate::skin_paint::GLASS_LIGHT_READABLE}else{crate::skin_paint::GLASS_DARK}),
        }
    }
}
