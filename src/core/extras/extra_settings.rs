//! App 的 settings 相关方法。
use super::*;

impl App {
    /// 直接打开某个设置分组（索引对应 SETTINGS_GROUPS），供命令行/快捷方式直达。
    pub fn open_settings_group(&mut self, group: usize) {
        let groups = settings_groups();
        let last = groups.len() - 1;
        let (_, start, _, _) = &groups[group.min(last)];
        self.settings_category = group.min(last);
        self.settings_tab = *start;
        self.open_settings();
    }
    pub(crate) fn page_settings(&mut self, c: &Card) {
        let help = match self.settings_category {
            0 => "外观与系统",
            1 => "调整喝水、久坐与提醒时段",
            2 => "点击分钟数可直接输入，也可用加减微调",
            _ => "通知",
        };
        if self.settings_category != 1 {
            c.text(44.0, 44.0, help, 10.5, W::Regular, theme::GRAY, H::Left);
        }
        let before = format!("{:?}", self.settings);
        let edit_snapshot = self.settings.clone();
        self.settings_editing = false;
        match self.settings_category {
            0 => {
                let choices = [
                    ("吉祥物", self.settings.pet),
                    ("极简刘海", self.settings.minimal),
                    ("系统提示", self.settings.system_hud),
                    ("全屏隐藏", self.settings.hide_fullscreen),
                ];
                for (i, (name, on)) in choices.iter().enumerate() {
                    let x = 42.0 + (i % 2) as f32 * 169.0;
                    let y = 57.0 + (i / 2) as f32 * 27.0;
                    let text = format!("{}  {}", name, if *on { "开" } else { "关" });
                    if setting_button(c, x, y, 158.0, &text, *on, &format!("general-{i}")) {
                        match i {
                            0 => self.set_pet(!self.settings.pet),
                            1 => self.set_minimal(!self.settings.minimal),
                            2 => self.settings.system_hud = !self.settings.system_hud,
                            _ => self.settings.hide_fullscreen = !self.settings.hide_fullscreen,
                        }
                    }
                }
                c.text(
                    42.0,
                    116.0,
                    "岛仔收起时常驻；极简模式保留细线",
                    10.5,
                    W::Regular,
                    theme::GRAY,
                    H::Left,
                );
            }
            1 if self.health_time => self.health_time_page(c),
            1 => {
                // 与健康页同一套切换（标题旁的水滴 / 椅子）；四行一列，标签靠左、加减器靠右对齐。
                // 喝水三行、久坐一行加两句说明；最后一行「提醒时段」两边共用，位置不变。
                let sv = self.sit_view_t.pos.clamp(0.0, 1.0);
                let row_y = |i: usize| 38.0 + i as f32 * 22.0;
                for i in 1..4 {
                    c.fill(
                        44.0,
                        row_y(i) - 2.0,
                        326.0,
                        1.0,
                        0.5,
                        Color32::from_rgb(28, 28, 31),
                    );
                }
                if sv < 0.99 {
                    let wc = c.faded(1.0 - sv);
                    let wc = if self.sit_mode { wc.ghost() } else { wc };
                    for (i, label) in ["每日目标", "每次记录", "提醒间隔"].iter().enumerate()
                    {
                        wc.text(
                            44.0,
                            row_y(i) + 13.0,
                            label,
                            10.5,
                            W::Regular,
                            theme::GRAY,
                            H::Left,
                        );
                        let goal = self.water.goal_ml;
                        let mut liters = goal as f32 / 1000.0;
                        let value = match i {
                            0 => egui::DragValue::new(&mut liters)
                                .range(0.5..=6.0)
                                .speed(0.25)
                                .suffix(" L")
                                .min_decimals(1)
                                .max_decimals(2),
                            1 => egui::DragValue::new(&mut self.settings.serving_ml)
                                .range(50..=1000)
                                .speed(50.0)
                                .suffix(" ml"),
                            _ => egui::DragValue::new(&mut self.settings.water_minutes)
                                .range(5..=180)
                                .speed(5.0)
                                .suffix(" 分钟"),
                        };
                        let (d, field) =
                            stepper(&wc, 370.0, row_y(i), value, &format!("water-{i}"));
                    if field.gained_focus() {
                        note_number_edit_focus(c, ("health-number", format!("water-{i}")), &edit_snapshot);
                        self.pending.push(Cmd::Focus);
                    }
                    self.settings_editing |= field.has_focus();
                    if d != 0 {
                        clear_number_edit(&wc, ("health-number", format!("water-{i}")));
                        }
                        match i {
                            0 => {
                                self.water.goal_ml = ((liters * 1000.0).round() as i32 + d * 250)
                                    .clamp(500, 6000)
                                    as u32;
                                if self.water.goal_ml != goal {
                                    self.water.save();
                                }
                            }
                            1 => {
                                self.settings.serving_ml =
                                    (self.settings.serving_ml as i32 + d * 50).clamp(50, 1000)
                                        as u32
                            }
                            _ => {
                                self.settings.water_minutes =
                                    (self.settings.water_minutes as i32 + d * 5).clamp(5, 180)
                                        as u32
                            }
                        }
                    }
                }
                if sv > 0.01 {
                    let sc = c.faded(sv);
                    let sc = if self.sit_mode { sc } else { sc.ghost() };
                    sc.text(
                        44.0,
                        row_y(0) + 13.0,
                        "坐满多久提醒",
                        10.5,
                        W::Regular,
                        theme::GRAY,
                        H::Left,
                    );
                    let value = egui::DragValue::new(&mut self.settings.sit_minutes)
                        .range(15..=180)
                        .speed(5.0)
                        .suffix(" 分钟");
                    let (d, field) = stepper(&sc, 370.0, row_y(0), value, "sit");
                    if field.gained_focus() {
                        note_number_edit_focus(c, ("health-number", "sit"), &edit_snapshot);
                        self.pending.push(Cmd::Focus);
                    }
                    self.settings_editing |= field.has_focus();
                    if d != 0 {
                        self.settings.sit_minutes =
                            (self.settings.sit_minutes as i32 + d * 5).clamp(15, 180) as u32;
                    }
                    sc.text(
                        44.0,
                        row_y(1) + 13.0,
                        "专注计时进行中不打扰，专注结束后再提醒",
                        10.5,
                        W::Regular,
                        theme::GRAY,
                        H::Left,
                    );
                    sc.text(
                        44.0,
                        row_y(2) + 13.0,
                        "提醒后常驻，点击确认或起身后重新计时",
                        10.5,
                        W::Regular,
                        theme::GRAY,
                        H::Left,
                    );
                }
                // 最后一行两边共用：提醒时段 + 午休的摘要，点进二级页修改。
                let y = row_y(3);
                let r = c
                    .hit(40.0, y - 2.0, 334.0, 22.0, "health-time")
                    .on_hover_text("设置提醒时段和午休免打扰");
                let (hv, _) = c.hover_t(&r);
                if hv > 0.0 {
                    c.fill(
                        40.0,
                        y - 2.0,
                        334.0,
                        22.0,
                        8.0,
                        Color32::from_white_alpha((hv * 14.0) as u8),
                    );
                }
                c.text(
                    44.0,
                    y + 13.0,
                    "提醒时段",
                    10.5,
                    W::Regular,
                    theme::GRAY,
                    H::Left,
                );
                c.text(
                    356.0,
                    y + 13.0,
                    &self.health_time_summary(),
                    10.5,
                    W::Semibold,
                    theme::WHITE,
                    H::Right,
                );
                c.text(366.0, y + 13.5, "›", 14.0, W::Bold, theme::GRAY, H::Center);
                if r.clicked() {
                    self.health_time = true;
                }
            }
            2 => {
                for (i, name) in ["专注", "休息"].iter().enumerate() {
                    let y = 53.0 + i as f32 * 23.0;
                    c.text(48.0, y + 13.0, name, 10.5, W::Regular, theme::GRAY, H::Left);
                    let max = if i == 0 { 180 } else { 60 };
                    let mut value = if i == 0 { self.settings.focus_minutes } else { self.settings.rest_minutes };
                    let rect = c.rect(168.0, y, 76.0, 19.0);
                    let field = island_number_field(
                        c,
                        rect,
                        egui::DragValue::new(&mut value).range(1..=max).suffix(" 分钟"),
                        ("focus-duration", i),
                    );
                    if field.gained_focus() {
                        note_number_edit_focus(c, ("focus-duration", i), &edit_snapshot);
                        self.pending.push(Cmd::Focus);
                    }
                    self.settings_editing |= field.has_focus();
                    let (minus_ctl, plus_ctl) = if i == 0 {
                        (Ctl::FocusMinus0, Ctl::FocusPlus0)
                    } else {
                        (Ctl::FocusMinus1, Ctl::FocusPlus1)
                    };
                    if setting_button_liquid(self, c, 131.0, y, 27.0, "−", &format!("focus-minus-{i}"), minus_ctl) {
                        clear_number_edit(c, ("focus-duration", i));
                        value = value.saturating_sub(1).max(1);
                    }
                    if setting_button_liquid(self, c, 255.0, y, 27.0, "+", &format!("focus-plus-{i}"), plus_ctl) {
                        clear_number_edit(c, ("focus-duration", i));
                        value = (value + 1).min(max);
                    }
                    if i == 0 { self.settings.focus_minutes = value; } else { self.settings.rest_minutes = value; }
                }
                c.text(
                    315.0,
                    93.0,
                    "下次生效",
                    10.5,
                    W::Regular,
                    theme::GRAY,
                    H::Center,
                );
            }
            _ => {
                if setting_button(
                    c,
                    43.0,
                    56.0,
                    152.0,
                    if self.settings.notifications {
                        "提醒 · 开"
                    } else {
                        "提醒 · 关"
                    },
                    self.settings.notifications,
                    "set-notice",
                ) {
                    self.settings.notifications = !self.settings.notifications;
                }
                if setting_button(
                    c,
                    212.0,
                    56.0,
                    153.0,
                    if self.settings.system_notify && self.settings.sound {
                        "声音 · 开"
                    } else {
                        "声音 · 关"
                    },
                    self.settings.system_notify && self.settings.sound,
                    "set-sound",
                ) {
                    self.settings.sound = !(self.settings.system_notify && self.settings.sound);
                    if self.settings.sound {
                        self.settings.system_notify = true;
                    }
                }
                if setting_button(
                    c,
                    43.0,
                    84.0,
                    152.0,
                    if self.settings.read_notifications {
                        "断开系统通知"
                    } else {
                        "连接系统通知"
                    },
                    self.settings.read_notifications,
                    "set-listener",
                ) {
                    self.pending.push(if self.settings.read_notifications {
                        Cmd::DisconnectNotifications
                    } else {
                        Cmd::RequestNotifications
                    });
                }
                let status = c.fit(&self.listener_status, 10.5, W::Regular, 170.0);
                c.text(210.0, 97.0, &status, 10.5, W::Regular, theme::GRAY, H::Left);
            }
        }
        if before != format!("{:?}", self.settings) {
            self.settings.save();
        }
    }
    pub(crate) fn settings_feature_header(
        &mut self,
        ui: &mut egui::Ui,
        page: usize,
        description: &str,
        extra: impl FnOnce(&mut Self, &mut egui::Ui),
    ) -> bool {
        let ctx = &ui.ctx().clone();
        let on = self.module_on(page);
        let (mut enable, mut open) = (false, false);
        settings_card(ui, |ui| {
            ui.horizontal(|ui| {
                let icon = {
                    #[cfg(feature="sdk-js")]
                    { self.plugins.appearance_icon(page,false).unwrap_or_else(||settings_page_icon(page)) }
                    #[cfg(not(feature="sdk-js"))]
                    { settings_page_icon(page) }
                };
                if page == crate::app::BLUETOOTH_PAGE {
                    // 无线设备图标是白色蓝牙线稿，直接画在浅色卡片上会看不见：
                    // 对齐上游垫一块蓝色圆角底，再用白色图标。
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, rect.width() * 0.25, Color32::from_rgb(57, 118, 211));
                    egui::Image::new(icon).paint_at(ui, rect.shrink(rect.width() * 0.15));
                } else {
                    ui.add(egui::Image::new(icon).fit_to_exact_size(egui::vec2(36.0, 36.0)));
                }
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(
                        egui::RichText::new(PAGE_NAMES[page])
                            .size(15.0)
                            .strong()
                            .color(settings_color(
                                ctx,
                                Color32::WHITE,
                                Color32::from_rgb(30, 34, 41),
                            )),
                    );
                    ui.label(
                        egui::RichText::new(description)
                            .size(11.5)
                            .color(settings_color(
                                ctx,
                                Color32::from_gray(175),
                                Color32::from_gray(90),
                            )),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // 每个功能卡片同一个位置：开着时「打开」跳到岛上对应页面，关着时「开启」。
                    if on {
                        open = ui
                            .button("打开")
                            .on_hover_text(format!("在岛上打开「{}」", PAGE_NAMES[page]))
                            .clicked();
                        extra(self, ui);
                    } else {
                        enable = ui.button("开启").clicked();
                    }
                    settings_state_chip(ui, on);
                });
            });
            if !on {
                ui.label(
                    egui::RichText::new(format!(
                        "「{}」已关闭，不会在后台同步或提醒",
                        PAGE_NAMES[page]
                    ))
                    .size(12.0)
                    .color(settings_color(
                        ctx,
                        Color32::from_rgb(238, 181, 91),
                        Color32::from_rgb(139, 88, 12),
                    )),
                );
            }
        });
        if enable {
            self.set_page_visible(page, true);
        }
        if open {
            self.settings_open = false;
            if page == crate::app::CALENDAR_PAGE {
                self.open_calendar(None);
            } else {
                if page == crate::app::SHELF_PAGE {
                    self.shelf_tab = 0;
                }
                self.show_page(page);
            }
        }
        self.module_on(page)
    }
    /// 侧栏一个内置项：图标、选中底色、文字与点击。滚动区与固定底部共用。
    pub(super) fn settings_sidebar_builtin(
        &mut self, ui: &mut egui::Ui, (name, start, end): (&str, usize, usize),
        row_h: f32, row_gap: f32,
    ) {
        let icon = match start {
            0 => egui::include_image!("../../../assets/settings-icons/system/general.svg"),
            11 => egui::include_image!("../../../assets/settings-icons/system/quota.svg"),
            10 => egui::include_image!("../../../assets/settings-icons/system/pages.svg"),
            1 => egui::include_image!("../../../assets/settings-icons/system/music.svg"),
            2 => egui::include_image!("../../../assets/settings-icons/system/focus.svg"),
            4 => egui::include_image!("../../../assets/settings-icons/system/tasks.svg"),
            6 => egui::include_image!("../../../assets/settings-icons/system/notifications.svg"),
            12 => egui::include_image!("../../../assets/settings-icons/system/weather.svg"),
            7 => egui::include_image!("../../../assets/settings-icons/system/mail.svg"),
            8 => egui::include_image!("../../../assets/settings-icons/system/calendar.svg"),
            SETTINGS_TAB_APPEARANCE => egui::include_image!("../../../assets/settings-icons/system/appearance.svg"),
            SETTINGS_TAB_POSITION => egui::include_image!("../../../assets/settings-icons/system/position.svg"),
            SETTINGS_TAB_CUSTOM => egui::include_image!("../../../assets/settings-icons/system/browser.svg"),
            SETTINGS_TAB_WIRELESS => egui::include_image!("../../../assets/settings-icons/system/wireless.svg"),
            SETTINGS_TAB_PERFORMANCE => egui::include_image!("../../../assets/settings-icons/system/performance.svg"),
            SETTINGS_TAB_TIME_ISLAND => egui::include_image!("../../../assets/settings-icons/system/time-island.svg"),
            #[cfg(feature="sdk-js")]
            SETTINGS_TAB_PLUGINS => egui::include_image!("../../../assets/settings-icons/system/shelf.svg"),
            _ => egui::include_image!("../../../assets/settings-icons/system/about.svg"),
        };
        #[cfg(feature="sdk-js")]
        let icon = settings_tab_module(start)
            .and_then(|page| self.plugins.appearance_icon(page, true))
            .unwrap_or(icon);
        let selected = (start..=end).contains(&self.settings_tab);
        let ctx = ui.ctx().clone();
        let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row_h), egui::Sense::click());
        if selected || response.hovered() {
            let fill = if selected {
                settings_color(&ctx, Color32::from_rgb(43,43,46), Color32::from_rgb(214,221,232))
            } else {
                settings_color(&ctx, Color32::from_rgb(30,30,33), Color32::from_rgb(225,230,238))
            };
            ui.painter().rect_filled(rect, 7.0, fill);
        }
        let icon_bg = egui::Rect::from_center_size(egui::pos2(rect.left()+21.0, rect.center().y), egui::vec2(23.0,23.0));
        egui::Image::new(icon).paint_at(ui, icon_bg);
        let color = if selected {
            settings_color(&ctx, Color32::WHITE, Color32::from_rgb(30,34,41))
        } else {
            settings_color(&ctx, Color32::from_gray(225), Color32::from_gray(55))
        };
        ui.painter().with_clip_rect(rect.shrink2(egui::vec2(5.0,0.0))).text(
            egui::pos2(rect.left()+40.0, rect.center().y), egui::Align2::LEFT_CENTER, name,
            egui::FontId::proportional(13.0), color,
        );
        // 上游 v0.6.73：正式集市有新上架插件时，侧栏「插件」项画「上新」点，点了直达集市。
        #[cfg(all(windows, feature="sdk-js"))]
        let opened_listings = start == SETTINGS_TAB_PLUGINS && self.plugins.sidebar_market_listings(ui, &response);
        #[cfg(not(all(windows, feature="sdk-js")))]
        let opened_listings = false;
        if opened_listings || (response.clicked() && !selected) {
            self.settings_tab = start;
            #[cfg(feature="sdk-js")]
            { self.settings_plugin = None; }
        }
        ui.add_space(row_gap);
    }
    pub fn settings_ui(&mut self, ctx: &egui::Context, autostart: impl Into<crate::model::AutostartState>) {
        let autostart=autostart.into();
        if !self.settings_open {
            self.window_layout().close();
            self.weather_source.close();
        }
        self.updates.poll(ctx);
        // 上游 v0.6.73：设置页开着时每 15 分钟检查一次正式集市有没有新上架插件。
        #[cfg(all(windows, feature="sdk-js"))]
        ctx.request_repaint_after(self.plugins.poll_market_listings());
        // 更新脚本已就绪：交给外壳走完整退出（摘托盘 + exit），否则只关视窗时
        // 托盘还在、进程不退出，脚本替换 exe 会超时，UI 卡在「正在准备重启…」。
        if self.updates.take_exit_request() { self.pending.push(crate::app::Cmd::ExitForUpdate); }
        self.pending.append(&mut self.updates.take_cmds());
        self.updates.dialog_ui(ctx);
        self.pending.append(&mut self.updates.take_cmds());
        if !self.settings_open {
            return;
        }
        let id = egui::ViewportId::from_hash_of("daozai-settings");
        let focus_requested = std::mem::take(&mut self.settings_focus_requested);
        let opening = self.window_layout().open();
        ctx.show_viewport_immediate(id,egui::ViewportBuilder::default().with_title("岛仔设置").with_icon(theme::app_icon()).with_inner_size([690.0,560.0]).with_min_inner_size([600.0,450.0]).with_visible(false).with_active(false).with_window_level(egui::WindowLevel::Normal),|ctx,_|{
            let restored=opening && self.window_layout().restore(ctx);
            if !restored{self.window_layout().observe(ctx);}
            let dark=self.settings.settings_theme.dark(crate::settings_theme::system_dark(ctx));
            let egui_ctx=ctx.ctx().clone();
            let original_theme=egui_ctx.theme();
            let theme=if dark{egui::Theme::Dark}else{egui::Theme::Light};
            let original_style=egui_ctx.style_of(theme);
            let mut style=(*original_style).clone();
            style.visuals=if dark{egui::Visuals::dark()}else{egui::Visuals::light()};
            // 侧栏与正文之间的竖线、弹窗里的分隔线都用这条淡线；浅色模式不再是一条深灰粗线。
            // 侧栏边框已去掉，这里是唯一的一条：浅色模式一条淡线，深色模式不画线，靠两块底色区分。
            style.visuals.widgets.noninteractive.bg_stroke=if dark{egui::Stroke::NONE}else{egui::Stroke::new(1.0,Color32::from_rgb(226,229,234))};
            egui_ctx.set_style_of(theme,style.clone());
            egui_ctx.set_theme(if dark{egui::ThemePreference::Dark}else{egui::ThemePreference::Light});
            ctx.set_style(style);
            // 每帧重复 SetTheme 会让 DWM 重新应用窗口主题并重描阴影；只在真正变化时发送。
            if self.settings_window_theme_sent!=Some(dark) {
                ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(if dark{egui::SystemTheme::Dark}else{egui::SystemTheme::Light}));
                self.settings_window_theme_sent=Some(dark);
            }
            if self.settings.settings_theme==crate::settings_theme::SettingsTheme::System {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
            if focus_requested {
                // Glow 在首帧交换缓冲后执行窗口命令，避免先显示白色空窗口。
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            if ctx.input(|i|i.viewport().close_requested()){self.settings_open=false;self.quota_close_connection();self.calendar.form.dismiss_add_dialog();}
            let before=format!("{:?}",self.settings);
            // 上游 v0.6.70：有独立设置页的插件（如便签本）直接出现在侧栏「功能」分组里。
            #[cfg(feature="sdk-js")]
            let plugin_pages: Vec<(String,String)>=self.plugins.standalone_settings_pages()
                .map(|(id,name)|(id.to_owned(),name.to_owned())).collect();
            #[cfg(not(feature="sdk-js"))]
            let plugin_pages: Vec<(String,String)>=Vec::new();
            #[cfg(feature="sdk-js")]
            if self.settings_tab==SETTINGS_TAB_PLUGIN_DETAIL
                && !plugin_pages.iter().any(|(id,_)|self.settings_plugin.as_ref()==Some(id)) {
                self.settings_tab=SETTINGS_TAB_PLUGINS;
                self.settings_plugin=None;
            }
            let sidebar_fill=settings_color(ctx,Color32::from_rgb(29,29,32),Color32::from_rgb(237,239,243));
            egui::Panel::left("settings-sidebar").resizable(false).exact_size(180.0).frame(egui::Frame::new().fill(sidebar_fill).stroke(egui::Stroke::NONE).inner_margin(egui::Margin::symmetric(10,12))).show(ctx,|ui|{
                ui.add_space(2.0);
                // 上游 v0.6.70：功能列表可滚动，插件/关于/自定义与集成固定在底部。
                // 行高按窗口高度分配，但滚动区自己裁剪，窗口再矮也不会把项目压成不可点的小条。
                let groups=settings_groups();
                let per=(ui.available_height()-80.0)/(groups.len()+plugin_pages.len()) as f32;
                let row_h=(per-6.0).clamp(20.0,32.0);
                let row_gap=(per-3.0-row_h).clamp(0.0,3.0);
                let (main, bottom)=groups.split_at(groups.len()-SETTINGS_BOTTOM_ROWS);
                let footer_height=bottom.len() as f32*(row_h+row_gap+ui.spacing().item_spacing.y)+17.0;
                let main_height=(ui.available_height()-footer_height).max(0.0);
                egui::ScrollArea::vertical()
                    .id_salt("settings-sidebar-scroll")
                    .max_height(main_height)
                    .auto_shrink([false,false])
                    .show(ui, |ui| {
                        for (name,start,end,section) in main {
                            if !section.is_empty() {
                                ui.add_space(if *start==0 {2.0} else {8.0});
                                let color=settings_color(ui.ctx(),Color32::from_gray(150),Color32::from_gray(105));
                                ui.label(egui::RichText::new(*section).size(11.0).color(color));
                                ui.add_space(3.0);
                            }
                            self.settings_sidebar_builtin(ui,(*name,*start,*end),row_h,row_gap);
                        }
                        // [daozai-custom] 对齐上游：插件独立设置页排在内置功能页之后。
                        // 上游按 ordered_pages(page_order) 排，默认插件页在末尾；
                        // 原来这段挂在「功能」标题下，所以新插件会出现在音乐上面。
                            #[cfg(feature="sdk-js")]
                            {
                                for (id,name) in &plugin_pages {
                                    let selected=self.settings_tab==SETTINGS_TAB_PLUGIN_DETAIL
                                        && self.settings_plugin.as_ref()==Some(id);
                                    let icon=egui::include_image!("../../../assets/settings-icons/system/pages.svg");
                                    let response=ui.push_id(("plugin-settings-sidebar",id),|ui|{
                                        let ctx=ui.ctx().clone();
                                        let (rect,response)=ui.allocate_exact_size(egui::vec2(ui.available_width(),row_h),egui::Sense::click());
                                        if selected || response.hovered() {
                                            let fill=if selected {
                                                settings_color(&ctx,Color32::from_rgb(43,43,46),Color32::from_rgb(214,221,232))
                                            }else{
                                                settings_color(&ctx,Color32::from_rgb(30,30,33),Color32::from_rgb(225,230,238))
                                            };
                                            ui.painter().rect_filled(rect,7.0,fill);
                                        }
                                        let icon_bg=egui::Rect::from_center_size(egui::pos2(rect.left()+21.0,rect.center().y),egui::vec2(23.0,23.0));
                                        let used=if let Some(nav)=self.plugins.navigation_icon(id) {
                                            let [r,g,b]=nav.background();
                                            ui.painter().rect_filled(icon_bg,6.0,Color32::from_rgb(r,g,b));
                                            crate::plugin_canvas_ui::draw_navigation_icon(ui.painter(),icon_bg,nav.commands(),Color32::WHITE,nav.cache_key());
                                            true
                                        }else{false};
                                        if !used {egui::Image::new(icon).paint_at(ui,icon_bg);}
                                        let color=if selected {
                                            settings_color(&ctx,Color32::WHITE,Color32::from_rgb(30,34,41))
                                        }else{
                                            settings_color(&ctx,Color32::from_gray(225),Color32::from_gray(55))
                                        };
                                        // 上游侧栏插件行右端有「插件」小标签；文本裁剪相应让出 38px。
                                        let mut text_clip=rect.shrink2(egui::vec2(5.0,0.0));
                                        text_clip.max.x-=38.0;
                                        crate::local_plugins::sidebar_plugin_tag(ui,rect);
                                        ui.painter().with_clip_rect(text_clip).text(
                                            egui::pos2(rect.left()+40.0,rect.center().y),egui::Align2::LEFT_CENTER,name,
                                            egui::FontId::proportional(13.0),color);
                                        response
                                    }).inner;
                                    if selected && focus_requested && !ui.clip_rect().contains_rect(response.rect) {
                                        response.scroll_to_me(Some(egui::Align::Center));
                                    }
                                    if response.clicked() && !selected {self.open_plugin_settings(id);}
                                    ui.add_space(row_gap);
                                }
                            }
                    });
                ui.add_space(4.0);
                ui.painter().hline(ui.max_rect().x_range().shrink(4.0),ui.cursor().top(),egui::Stroke::new(1.0,
                    settings_color(ui.ctx(),Color32::from_rgb(46,46,51),Color32::from_rgb(218,222,229))));
                ui.add_space(9.0);
                for (name,start,end,_) in bottom {
                    self.settings_sidebar_builtin(ui,(*name,*start,*end),row_h,row_gap);
                }
            });
            let panel_fill=settings_color(ctx,Color32::from_rgb(25,25,27),Color32::from_rgb(246,247,249));
            let panel_frame=egui::Frame::new().fill(panel_fill).inner_margin(egui::Margin::symmetric(22,16));
            egui::CentralPanel::default().frame(panel_frame).show(ctx,|ui|{
                settings_apply_style(ui);
                #[cfg(feature="sdk-js")]
                let plugin=plugin_pages.iter().find(|(id,_)| {
                    self.settings_tab==SETTINGS_TAB_PLUGIN_DETAIL && self.settings_plugin.as_ref()==Some(id)
                });
                let title=settings_tab_title(self.settings_tab);
                #[cfg(feature="sdk-js")]
                let title=plugin.map_or(title,|(_,name)|name.as_str());
                ui.horizontal(|ui| {
                    let label=egui::RichText::new(title).size(18.0).strong().color(settings_color(ui.ctx(),Color32::WHITE,Color32::from_rgb(30,34,41)));
                    #[cfg(feature="sdk-js")]
                    if let Some((id,_))=plugin {
                        let can_open=self.plugins.status_pages().any(|(page,_)|page==id);
                        let title_width=(ui.available_width()-if can_open{106.0}else{0.0}).max(90.0);
                        ui.allocate_ui_with_layout(egui::vec2(title_width,24.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                            ui.scope(|ui|{
                                ui.set_max_width((title_width-58.0).max(20.0));
                                ui.add(egui::Label::new(label).truncate()).on_hover_text(title);
                            });
                            crate::local_plugins::plugin_tag(ui);
                        });
                        if can_open {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button(crate::t!("extras.open_page")).clicked() {
                                    self.settings_open = false;
                                    self.show_status_page(id);
                                }
                            });
                        }
                    } else {
                        ui.label(label);
                        if self.settings_tab==SETTINGS_TAB_PLUGINS {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|self.plugins.header_tabs(ui));
                        }
                    }
                });
                ui.add_space(6.0);
                // 合并页：健康（3）并入专注（2），置物（4→5）并入待办，旧序号仍能打开对应页面。
                let tab=match self.settings_tab {3=>2,5=>4,t=>t};
                // 插件正文只由「当前 tab + 当前插件」共同决定。旧代码只看 settings_plugin，
                // 切到内置页后残留的插件 id 会让标题变了但正文仍是便签/金价页。
                let scroll=egui::ScrollArea::vertical();
                #[cfg(feature="sdk-js")]
                let scroll=if let Some((id,_))=plugin {
                    scroll.id_salt(("settings-plugin-scroll",id))
                } else {
                    scroll.id_salt(("settings-scroll",tab))
                };
                #[cfg(not(feature="sdk-js"))]
                let scroll=scroll.id_salt(("settings-scroll",tab));
                scroll.auto_shrink([false,false]).show(ui,|ui|{
                    // 右侧给滚动条留出空隙，卡片和开关不会被它压住。
                    ui.set_width((ui.available_width()-12.0).max(240.0));
                    let ctx2=ui.ctx().clone();
                    #[cfg(feature="sdk-js")]
                    if let Some((id,_))=plugin {
                        self.plugins.standalone_settings(ui,id);
                        return;
                    }
                    match tab {
                    SETTINGS_TAB_PERFORMANCE=>{ self.tab_performance(ui); }
                    SETTINGS_TAB_WIRELESS=>{ self.tab_wireless(ui); }
                    #[cfg(feature="sdk-js")]
                    SETTINGS_TAB_PLUGINS=>{ self.tab_plugins(ui); }
                    12=>{ self.tab_weather(ui); }
                    11=>{ self.tab_quota(ui); }
                    SETTINGS_TAB_PAGES=>{ self.tab_pages(ui, &ctx2); }
                    0=>{ self.tab_general(ui, &ctx2, autostart); }
                    SETTINGS_TAB_APPEARANCE=>{ self.tab_appearance(ui, &ctx2); }
                    SETTINGS_TAB_POSITION=>{ self.tab_position(ui); }
                    1=>{ self.tab_music(ui); }
                    2=>{ self.tab_focus(ui); }
                    4=>{ self.tab_tasks(ui); }
                    6=>{ self.tab_notifications(ui); }
                    7=>{ self.tab_mail(ui); }
                    8=>{ self.tab_calendar(ui); }
                    SETTINGS_TAB_CUSTOM=>{ self.tab_custom(ui); }
                    SETTINGS_TAB_TIME_ISLAND=>{ self.tab_time_island(ui); }
                    _=>{ self.tab_about(ui); }
                    }
                });
                #[cfg(all(windows,feature="sdk-js"))]
                if tab==SETTINGS_TAB_PLUGINS && plugin.is_none() && self.plugins.market_visible(ui) {
                    let _scroll_output=egui::scroll_area::ScrollAreaOutput{id:egui::Id::unique("market-return-top"),inner_rect:egui::Rect::NOTHING,content_size:egui::Vec2::ZERO,state:egui::scroll_area::State::default(),inner:()};
                    self.plugins.market_return_top(ui,&_scroll_output);
                }
            });
            // 液态玻璃参数弹窗挂在视口顶层（而非某个 tab 的滚动区里），这样离开「外观」页时
            // 守卫能可靠地把 liquid_cfg_open 清掉、弹窗随之收起。
            liquid_glass_config_window(self,ctx);
            self.avoidance.dialog(ctx,&mut self.settings);
            // 设置窗口是独立视口，主岛的 toast 在这里看不到：把 say() 的消息画在窗口底部。
            // 按钮操作（装 hook / 卸载等）的成功失败都靠它反馈。
            if let Some((message,_elapsed))=self.toast_now() {
                #[allow(deprecated)]
                let toast_id = egui::Id::new("settings-toast");
                egui::Area::new(toast_id)
                    .anchor(egui::Align2::CENTER_BOTTOM,egui::vec2(0.0,-16.0))
                    .show(ctx,|ui|{
                        egui::Frame::new().fill(settings_color(ctx,Color32::from_rgb(38,38,42),Color32::from_rgb(250,250,252)))
                            .stroke(egui::Stroke::new(1.0,settings_color(ctx,Color32::from_gray(80),Color32::from_gray(200))))
                            .corner_radius(8.0).inner_margin(egui::Margin::symmetric(14,8)).show(ui,|ui|{
                                ui.label(egui::RichText::new(message).size(12.5).color(settings_color(ctx,Color32::WHITE,Color32::from_rgb(30,34,41))));
                            });
                    });
            }
            if before!=format!("{:?}",self.settings){self.settings.save();}
            ctx.set_style(original_style);
            egui_ctx.set_theme(original_theme);
        });
        if !self.settings_open {
            self.window_layout().close();
            self.weather_source.close();
        } else {
            self.weather_tutorial_ui(ctx);
        }
    }
}
