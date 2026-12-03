//! [daozai-custom] 设置页解耦：音乐(1)。
//! 从 extras.rs::settings_ui 机械搬运，行为不变。插件 UI 调用点随本页一起搬入。

use eframe::egui;
use egui::Color32;
use crate::app::{App, Cmd, PAGE_NAMES};
use crate::extras::*;
#[allow(unused_imports)]
use crate::extras::{
    setting_number, number_stepper, setting_choices, settings_advanced, switch,
    settings_toggle_chip, settings_separator, island_size_slider, bridge_card_body,
    phone_link_snapshot, phone_link_installed,
    TIME_RANGE_HOURS_W, TIME_RANGE_CLOCK_W,
};
use crate::settings_theme::color as settings_color;

impl crate::app::App {
    pub(crate) fn tab_music(&mut self, ui: &mut egui::Ui) {
    let on=self.settings_feature_header(ui,crate::app::MUSIC_PAGE,crate::t!("extras.playback_controls_and_synced_lyrics"),|_,_|{});
    ui.add_enabled_ui(on,|ui|{
        settings_label(ui,crate::t!("extras.lyrics"));
        settings_card(ui,|ui|{
            setting_row(ui,crate::t!("extras.lyrics_on_the_island"),crate::t!("extras.show_the_current_lyric_while_collapsed_or_show_a"),&mut self.settings.island_lyrics);
            ui.separator();
            setting_row(ui,crate::t!("extras.lyrics_in_expanded_view"),crate::t!("extras.scroll_synced_lyrics_beside_playback_controls"),&mut self.settings.lyrics_enabled);
            self.show_lyrics=self.settings.lyrics_enabled;
            #[cfg(feature="sdk-js")]
            self.plugins.appearance_picker(ui,crate::sdk_spike::local::appearance_assets::Kind::Lyrics,None);
            // 上游 v0.6.73：插件提供歌词样式时，允许分别控制收起态与展开页。
            #[cfg(feature="sdk-js")]
            if self.plugins.lyrics_surface(true).is_some() {
                setting_row(ui,crate::t!("extras.island_lyric_styling"),crate::t!("extras.use_the_selected_plugin_style_when_collapsed"),&mut self.settings.island_lyric_style);
            }
            #[cfg(feature="sdk-js")]
            if self.plugins.lyrics_surface(false).is_some() {
                setting_row(ui,crate::t!("extras.expanded_lyric_styling"),crate::t!("extras.use_the_selected_plugin_style_in_the_expanded_vi"),&mut self.settings.expanded_lyric_style);
            }
            ui.separator();
            let mut advance=-self.settings.lyric_delay_ms as f64/1000.0;
            if setting_number(ui,crate::t!("extras.timing_offset"),&mut advance,-5.0,5.0,crate::t!("extras.sec"),0.1){self.settings.lyric_delay_ms=(-advance*1000.0).round()as i32;}
            settings_hint(ui,crate::t!("extras.use_positive_values_to_show_lyrics_sooner_and_ne"));
        });
    });
    }
}
