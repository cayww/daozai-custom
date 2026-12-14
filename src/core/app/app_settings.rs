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

    /// 当前皮肤的换色调色板（经典为 None）。
    pub(crate) fn skin_palette(&self)->Option<crate::skin_paint::Palette> {
        #[cfg(feature="sdk-js")]
        if let Some(skin)=self.plugins.active_skin() { return Some(skin.palette); }
        // 液态皮肤：文字/描边 ink 随背景明暗切换 —— 深背景白字（GLASS_DARK），
        // 浅背景深墨字（GLASS_LIGHT），让任何壁纸上都看得清。切换阈值走 liquid_k
        // 自带的滞回（相对亮度 0.23/0.39）+ 指数平滑，不会逐帧黑白跳变；玻璃材质深浅仍由
        // liquid_k 驱动 shader。原型 C：先用二选一，实机验证跳变是否可接受。
        match self.effective_skin() {
            model::Skin::Cream=>Some(crate::skin_paint::CREAM),
            model::Skin::GlassLight=>Some(crate::skin_paint::GLASS_LIGHT),
            model::Skin::GlassDark=>Some(crate::skin_paint::GLASS_DARK),
            model::Skin::Liquid|model::Skin::PluginMaterial=>Some(if self.liquid_k>0.5 {crate::skin_paint::GLASS_LIGHT_READABLE}else{crate::skin_paint::GLASS_DARK}),
            // 星雨/深海是深色底配亮字；玻璃透镜沿用液态玻璃的深浅自适应色板。
            model::Skin::GlassLens=>Some(if self.liquid_k>0.5 {crate::skin_paint::GLASS_LIGHT_READABLE}else{crate::skin_paint::GLASS_DARK}),
            model::Skin::Classic|model::Skin::Fluid|model::Skin::StarRain|model::Skin::DeepSea=>None,
        }
    }
}
