//! [daozai-custom] 设置页解耦：外观。
//! 从 extras.rs::settings_ui 机械搬运，行为不变。插件 UI 调用点随本页一起搬入。

use eframe::egui;
use crate::extras::*;
#[allow(unused_imports)]
use crate::extras::{
    setting_number, number_stepper, setting_choices, settings_advanced, switch,
    settings_toggle_chip, settings_separator, island_size_slider, bridge_card_body,
    phone_link_snapshot, phone_link_installed,
    TIME_RANGE_HOURS_W, TIME_RANGE_CLOCK_W,
};

impl crate::app::App {
    pub(crate) fn tab_appearance(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context) {
    settings_label(ui,crate::t!("extras.island_appearance"));
    settings_card(ui,|ui|{
        use crate::model::{self as model,Skin};
        // 旧版本开启材质时会把皮肤强制存成「插件材质」；现在材质由下方下拉独立选择，
        // 皮肤不再需要这个占位项，统一迁移回视觉等价的液态玻璃。
        if self.settings.skin==Skin::PluginMaterial { self.settings.skin=Skin::Liquid; }
        #[cfg(all(windows, feature="sdk-js"))]
        let material_selected=self.plugins.selected_material_id().is_some();
        #[cfg(not(all(windows, feature="sdk-js")))]
        let material_selected=false;
        // 整套外观型材质接管岛体后，皮肤选择没有意义 → 隐藏皮肤区；
        // 仅外圈叠加型材质（跑马灯等）仍以皮肤为底 → 保留皮肤区并在材质下方说明。
        let material_overlay=self.material_overlay();
        let full_material=material_selected && !material_overlay;
        if !full_material {
            #[cfg(feature="sdk-js")]
            let plugin_skin=self.plugins.appearance_picker(ui,crate::local_plugins::appearance_assets::Kind::Skin,Some(&mut self.settings.skin));
            #[cfg(not(feature="sdk-js"))]
            let plugin_skin=false;
            if !plugin_skin {
                let skins:Vec<(Skin,&str)>=Skin::ALL.iter().filter(|s|**s!=Skin::PluginMaterial).map(|s|(*s,s.label())).collect();
                settings_control_row_right(ui,crate::t!("extras.skin"),|ui|{settings_segmented(ui,&mut self.settings.skin,&skins,64.0);});
            }
            settings_hint(ui,self.settings.skin.description());
            // 「配置液态玻璃」入口夹在皮肤与形状之间，且只在当前就是液态玻璃皮肤时出现。
            // 注意 is_glass() 只含毛玻璃浅/深，不含 Liquid，这里必须用 Skin::Liquid 判断。
            if self.settings.skin==Skin::Liquid {
                ui.horizontal(|ui|{
                    if ui.button(crate::t!("appearance_page.configure_liquid_glass")).clicked(){self.liquid_cfg_open=!self.liquid_cfg_open;}
                    settings_hint(ui,crate::t!("appearance_page.liquid_glass_hint"));
                });
            }
            if self.settings.skin.is_glass() {
                let mut blur=self.settings.glass_blur;
                setting_row(ui,crate::t!("extras.background_blur"),crate::t!("extras.requires_windows_transparency_effects_when_off_t"),&mut blur);
                self.settings.glass_blur=blur;
            }
        }
        #[cfg(all(windows, feature="sdk-js"))]
        {
            if !full_material { ui.separator(); }
            // 材质包由 D3D11 转译直接生效，不再要求开启兼容渲染（D3D12）或重启。
            let active=self.plugins.selected_material_id().map(str::to_owned);
            let mode=material_selected.then_some(!material_overlay);
            let _ = self.plugins.material_settings(ui,active.as_deref(),self.settings.render_compat,mode);
        }
        #[cfg(feature="sdk-js")]
        self.plugins.appearance_picker(ui,crate::local_plugins::appearance_assets::Kind::Icon,None);
        ui.separator();
        let shapes:Vec<(model::IslandShape,&str)>=model::IslandShape::ALL.iter().map(|s|(*s,s.label())).collect();
        settings_control_row_right(ui,crate::t!("extras.shape"),|ui|{settings_segmented(ui,&mut self.settings.island_shape,&shapes,64.0);});
        settings_hint(ui,self.settings.island_shape.description());
        ui.separator();
        settings_control_row(ui,crate::t!("extras.size"),56.0,|ui|{
            ui.horizontal_wrapped(|ui|{
                // 给百分比和恢复按钮留出空间，宽窗口仍使用原来的轨道长度。
                ui.spacing_mut().slider_width=(ui.available_width()-150.0).clamp(64.0,180.0);
                island_size_slider(ui,&mut self.settings.island_size);
                if ui.add_enabled(self.settings.island_size!=100,egui::Button::new(crate::t!("extras.reset"))).clicked(){self.settings.island_size=100;}
            }).response
        });
        settings_hint(ui,crate::t!("extras.resize_the_island_while_keeping_its_text_and_ico"));
    });
    settings_label(ui,crate::t!("extras.island_display_2"));
    settings_card(ui,|ui|{
        let mut minimal=self.settings.minimal;
        setting_row(ui,crate::t!("extras.minimal_mode"),crate::t!("extras.show_a_thin_line_when_collapsed"),&mut minimal);
        if minimal!=self.settings.minimal {self.set_minimal(minimal);}
        ui.separator();
        let mut pet=self.settings.pet;
        setting_row(ui,crate::t!("extras.daozai_mascot"),crate::t!("extras.show_the_mascot_when_collapsed_and_animate_it_du"),&mut pet);
        if pet!=self.settings.pet {self.set_pet(pet);}
        #[cfg(feature="sdk-js")]
        self.plugins.appearance_picker(ui,crate::local_plugins::appearance_assets::Kind::Pet,None);
        settings_advanced(ui,"settings-appearance-advanced",|ui|{
            setting_row(ui,crate::t!("extras.oled_pixel_shift"),crate::t!("extras.move_the_collapsed_island_a_few_pixels_to_reduce"),&mut self.settings.oled_shift);
        });
    });
    // ===== 岛体交互（所有皮肤通用）=====
    // 从「自定义与集成」搬来：展开动效/悬停延时对所有皮肤生效，与液态玻璃无关。
    // 「配置液态玻璃」按钮已移到上面的「岛体外观」卡（皮肤与形状之间）。
    settings_label(ui,crate::t!("appearance_page.island_interaction"));
    settings_card(ui,|ui|{
        let anims:Vec<(crate::model::OpenAnim,&str)>=crate::model::OpenAnim::ALL.iter().map(|a|(*a,a.label())).collect();
        settings_control_row_right(ui,crate::t!("appearance_page.open_animation"),|ui|{settings_segmented(ui,&mut self.settings.open_anim,&anims,52.0);});
        settings_hint(ui,self.settings.open_anim.description());
        ui.separator();
        setting_number(ui,crate::t!("appearance_page.hover_delay"),&mut self.settings.hover_delay_ms,0,500," ms",10.0);
        settings_hint(ui,crate::t!("appearance_page.hover_delay_hint"));
    });
    }
}
