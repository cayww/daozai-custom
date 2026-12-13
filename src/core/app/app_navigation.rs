//! App 的 navigation 相关方法。
use super::*;

impl App {
    /// 页码 → 设置分组。插件状态页不在 PAGE_SETTINGS_TABS 里，必须安全回退，
    /// 否则在便签等插件页点齿轮会因数组越界直接崩溃。
    pub(super) fn page_settings_tab(&self, page: usize) -> usize {
        PAGE_SETTINGS_TABS.get(page).copied().unwrap_or(crate::extras::SETTINGS_TAB_PAGES)
    }

    /// 打开某个页面的设置：插件状态页走插件自己的设置页，其余走对应内置分组。
    pub(crate) fn open_page_settings(&mut self, page: usize) {
        #[cfg(feature="sdk-js")]
        if let Some(id) = page.checked_sub(PAGE_NAMES.len())
            .and_then(|index| self.status_pages.get(index)).map(|(id, _)| id.clone())
        {
            self.open_plugin_settings(&id);
            return;
        }
        self.settings_plugin = None;
        self.settings_tab = self.page_settings_tab(page);
        self.open_settings();
    }

    pub fn show_page(&mut self,page:usize) {
        if !self.module_on(page) {
            self.open_page_settings(page);
            return;
        }
        self.notice=None;
        self.go(page,1.0);
        self.expand_page();
        self.forced_open_until=self.t+4.0;
    }

    /// 展开岛体并平滑调到目标尺寸；插件临时查看也走这里保证动画一致。
    pub(super) fn expand_page(&mut self) {
        if self.mouse_passthrough { return; }
        if !self.open && self.page == crate::app::TIME_ISLAND_PAGE {
            self.time_island = Default::default();
        }
        self.open=true;
        let target_h=self.expanded_height();
        self.tune_open(PW,target_h);
    }

    pub fn mouse_passthrough(&self) -> bool {
        self.mouse_passthrough
    }

    pub fn toggle_mouse_passthrough(&mut self) {
        self.mouse_passthrough = !self.mouse_passthrough;
        if self.mouse_passthrough {
            self.page_scroll_area = None;
            self.hover_since = None;
            self.hover_open_area = None;
            self.forced_open_until = 0.0;
        }
    }

    pub fn filter_mouse_passthrough_input(&self, input: &mut egui::RawInput) {
        if !self.mouse_passthrough || input.viewport_id != egui::ViewportId::ROOT { return; }
        // 截帧结果和设置窗口仍需正常处理。
        input.events.retain(|event| matches!(event, egui::Event::WindowFocused(_)));
        input.hovered_files.clear();
        input.dropped_files.clear();
    }

    pub fn page(&self) -> usize {
        self.page
    }

    /// 打开健康提醒设置里的「提醒时段」二级页（演示录制用）。
    pub fn show_health_time(&mut self) { self.health_time = true; }

    /// 切到饮水页的久坐屏，并假定已连续久坐 minutes 分钟（演示录制用）。
    pub fn show_sit_view(&mut self, minutes: f64) {
        self.show_page(WATER_PAGE);
        self.sit_mode = true;
        self.sit_start = self.t - minutes * 60.0;
    }

    /// 当前是否为插件状态页（页码排在内置页之后）。
    #[allow(dead_code)]
    pub(crate) fn is_plugin_status_page(&self) -> bool { self.page >= PAGE_NAMES.len() }

    #[allow(dead_code)]
    pub(crate) fn set_page_settings_hidden(&mut self,page:usize,hidden:bool) {
        if hidden && self.module_on(page) {self.set_page_visible(page,false);}
        self.settings.hidden_settings_pages[page]=hidden && !self.module_on(page);
    }

    pub(super) fn status_page_count(&self) -> usize {
        #[cfg(feature="sdk-js")]
        { self.status_pages.len() }
        #[cfg(not(feature="sdk-js"))]
        { 0 }
    }

    /// 可导航的页：内置可见页 + 插件状态页。
    pub(super) fn navigation_pages(&self) -> impl Iterator<Item=usize> + '_ {
        #[cfg(feature="sdk-js")]
        let status_pages = self.status_pages.as_slice();
        #[cfg(not(feature="sdk-js"))]
        let status_pages = &[];
        Self::visible_navigation_pages(&self.settings, status_pages)
    }

    pub(crate) fn navigation_page_name(&self, page: usize) -> &str {
        let names = if crate::locale::is_english() { &PAGE_NAMES_ENGLISH } else { &PAGE_NAMES };
        if let Some(name)=names.get(page) {return name;}
        #[cfg(feature="sdk-js")]
        if let Some((_,name))=self.status_pages.get(page-PAGE_NAMES.len()) {return name;}
        crate::t!("app.pages")
    }

    pub(super) fn active_page_shortcut_colors(&self) -> Option<&std::collections::BTreeMap<String, [u8; 3]>> {
        #[cfg(feature="sdk-js")]
        { self.plugins.active_page_shortcut_colors() }
        #[cfg(not(feature="sdk-js"))]
        { None }
    }

    pub(super) fn page_shortcuts_enabled(&self) -> bool {
        self.settings.show_page_shortcuts
            && self.active_page_shortcut_colors().is_some()
            && self.navigation_pages().nth(1).is_some()
    }

    #[cfg(feature="sdk-js")]
    pub(super) fn sync_status_pages(&mut self) {
        let current_pages:Vec<(&str,&str)>=self.plugins.status_pages().collect();
        if self.status_pages.iter().map(|(id,name)|(id.as_str(),name.as_str())).eq(current_pages.iter().copied()) { return; }
        let pages:Vec<_>=current_pages.into_iter().map(|(id,name)|(id.to_owned(),name.to_owned())).collect();
        // 数字页码只用于绘制和翻页；安装/停用其他插件时按 ID 找回原来的页。
        let remap=|page:usize| {
            if page<PAGE_NAMES.len() { return Some(page); }
            let (id,_)=self.status_pages.get(page-PAGE_NAMES.len())?;
            pages.iter().position(|(other,_)|other==id).map(|i|PAGE_NAMES.len()+i)
        };
        let current=remap(self.page);
        let previous=remap(self.page_from);
        self.drag_saved=self.drag_saved.and_then(remap);
        // 插件列表变化时，用原插件 ID 找回临时查看前的页码。
        let saved=self.pinned_return_page.map(remap);
        self.status_pages=pages;
        self.pinned_return_page=saved.map(|page|page.filter(|&page|self.module_on(page))
            .unwrap_or_else(||self.navigation_pages().next().unwrap_or(0)));
        if let Some(page)=current {
            self.page=page;
            self.page_from=previous.unwrap_or(page);
        } else {
            let fallback=self.pinned_return_page.take()
                .unwrap_or_else(||self.navigation_pages().next().unwrap_or(0));
            self.plugins.clear_pinned_entry();
            self.page=fallback;
            self.page_from=self.page;
            self.page_from_offset=0.0;
            self.page_from_opacity=0.0;
            self.page_from_title_opacity=0.0;
            self.page_to_offset=0.0;
            self.page_t0=self.t-1.0;
            self.subpage=None;
            self.cancel_edit();
        }
        self.dots_target();
    }

    #[cfg(feature="sdk-js")]
    pub(crate) fn show_status_page(&mut self, id: &str) {
        // 输入状态灯这类常驻组件没有独立状态页，点击直接打开它的设置。
        if self.plugins.is_pinned_component(id) {
            self.open_plugin_settings(id);
            return;
        }
        self.sync_status_pages();
        if let Some(index)=self.status_pages.iter().position(|(source,_)|source==id) {
            self.show_page(PAGE_NAMES.len()+index);
        }
    }

    pub(crate) fn set_page_visible(&mut self,page:usize,visible:bool) {
        if !visible && self.settings.visible_pages.iter().filter(|enabled|**enabled).count()==1
            && self.settings.visible_pages[page] { return; }
        self.settings.visible_pages[page]=visible;
        #[cfg(feature="sdk-js")]
        if !visible {
            match page {
                TODO_PAGE=>self.plugins.pause_owner("tasks"),
                CALENDAR_PAGE=>self.plugins.pause_owner("calendar"),
                QUOTA_PAGE=>self.plugins.pause_owner("quota"),
                _=>{}
            }
        }
        // 关闭日历模块要终止在途月同步，否则重新开启后 loading 一直是 true，
        // request_calendar_month(false) 会因去重直接返回，日程永远不再刷新。
        if !visible && page==CALENDAR_PAGE {
            self.calendar.view.loading=false;
            for feed in &mut self.calendar.feeds {feed.month.loading=false;}
            self.calendar.testing=false;
            self.calendar.form.open=false;
            self.pending.retain(|cmd|!matches!(cmd,Cmd::CalendarSync|Cmd::CalendarMonth(..)));
        }
        // 关掉专注模块时一并停止正在进行的计时，避免页面不可见却到点弹提醒。
        if !visible && page==FOCUS_PAGE {self.pomo.running=false;}
        if !self.module_on(self.page) {
            let first=self.navigation_pages().next();
            if let Some(first)=first { self.go(first,1.0); }
        }
    }

    pub(super) fn navigate_page(&mut self,next:bool) {
        let pages:Vec<_>=self.navigation_pages().collect();
        let Some(pos)=pages.iter().position(|&page|page==self.page) else {return;};
        let offset=if next {1}else{pages.len()-1};
        let target=pages[(pos+offset)%pages.len()];
        self.go(target,if next {1.0}else{-1.0});
    }

    pub(super) fn turn_to_page(&mut self, page: usize, dir: f32) {
        if page == self.page { return; }
        if self.drag_departing {
            self.drag_departing=false;
            self.drag_saved=None;
        }
        self.music_volume_open=false;
        self.subpage=None;
        let elapsed = self.page_e();
        let outgoing = self.page_outgoing_opacity(elapsed);
        let returning = outgoing > 0.5 && page == self.page_from;
        let next_offset = if returning { self.page_from_offset } else { dir * PAGE_SLIDE };
        // 连续切页时保留较亮的一页淡出。若切回它，让它从原位置接回正文。
        if outgoing > 0.5 && !returning {
            self.page_from_opacity = outgoing;
            self.page_from_title_opacity = self.page_outgoing_title_opacity(elapsed);
        } else {
            self.page_from_offset = self.page_slide_offset(elapsed);
            self.page_from_opacity = 1.0 - outgoing;
            self.page_from_title_opacity = Self::page_header_alpha(elapsed);
            self.page_from = self.page;
        }
        self.page = page;
        if page==crate::app::TIME_ISLAND_PAGE {self.time_island=Default::default();}
        if page==CALENDAR_PAGE {self.request_calendar_month(false);}
        self.page_to_offset = next_offset;
        self.page_t0 = self.t;
        self.dots_target();
        self.cancel_edit();
    }

    pub(super) fn page_e(&self) -> f32 {
        (self.t - self.page_t0) as f32
    }

    pub(super) fn page_slide_offset(&self, elapsed: f32) -> f32 {
        self.page_to_offset * (1.0 - smoothstep(0.0, PAGE_TURN_DURATION, elapsed))
    }

    pub(super) fn page_outgoing_opacity(&self, elapsed: f32) -> f32 {
        if self.page_from == self.page || !self.module_on(self.page_from) { return 0.0; }
        self.page_from_opacity * (1.0 - smoothstep(0.0, 0.20, elapsed))
    }

    pub(super) fn page_outgoing_title_opacity(&self, elapsed: f32) -> f32 {
        self.page_from_title_opacity * (1.0 - smoothstep(0.0, 0.10, elapsed))
    }

    pub(super) fn page_slide_alpha(elapsed: f32) -> f32 {
        smoothstep(0.03, 0.28, elapsed)
    }

    pub(super) fn page_header_alpha(elapsed: f32) -> f32 {
        smoothstep(0.10, 0.23, elapsed)
    }

    /// 浏览器里正在播放的网页媒体（视频 / 播客 / 有声书）走视频展开页。
    /// 网页音乐若补齐了歌手和专辑，is_music() 为真，仍走原来的音乐页。
    pub(crate) fn video_page(&self)->bool{
        self.player.now.is_island_media() && self.player.now.is_browser() && !self.player.now.is_music()
    }

    pub(crate) fn battery_visible(&self)->bool {self.battery_ring_count()>0}

    /// 滚轮导航：抑制内容区滚动，累积到阈值后滚列表或翻页，并清掉本帧滚轮事件。
    pub(super) fn handle_wheel_navigation(&mut self, ctx: &egui::Context, env: &Env, win: Rect, scroll: f32, inside: bool) {
        let cursor=env.cursor.unwrap()-self.content_origin(win).to_vec2();
        #[cfg(feature="sdk-js")]
        let status_scroll=self.plugin_canvas_frame.as_ref().is_some_and(|(page, frame)| {
            let pointer = env.cursor.unwrap();
            *page==self.page && (frame.canvas_scroll.is_some_and(|area|area.contains(pointer))
                || frame.form_scroll_areas.iter().any(|area|area.contains(pointer)))
        }) || self.page.checked_sub(PAGE_NAMES.len())
            .and_then(|index|self.status_pages.get(index))
            .and_then(|(id,_)|{
                let (_,status,health)=self.plugins.status_page(id)?;
                if health!=crate::plugin_status::StatusHealth::Ready { return None; }
                crate::plugin_status_ui::status_scroll_area(status?,self.plugins.status_layout(id)?)
            }).is_some_and(|area|area.contains(cursor));
        #[cfg(not(feature="sdk-js"))]
        let status_scroll=false;
        let mail_reading=inside && self.page==5 && self.mail.open_uid.is_some();
        let mail_list=self.page==5 && !self.mail.accounts.is_empty() && self.mail.open_uid.is_none() && self.mail_list_bounds().contains(cursor);
        let music_volume=self.page==0 && !self.video_page() && (Rect::from_min_max(Pos2::new(354.0,106.0),Pos2::new(380.0,130.0)).contains(cursor)
            || self.music_volume_open && self.music_volume_bounds().contains(cursor));
        if mail_reading || mail_list || music_volume || status_scroll {self.wheel.reset();}
        else {
            // 累积高精度滚轮的小幅输入；停顿或反向时丢弃上一段余量。
            if let Some(next)=self.wheel.push(self.t,scroll) {
                let clipboard_tab=self.page==3 && self.shelf_tab==1;
                let clipboard_body=clipboard_tab && Rect::from_min_max(Pos2::new(42.0,31.0),Pos2::new(377.0,124.0)).contains(cursor);
                let list=match self.page {
                    CALENDAR_PAGE=>self.calendar_scroll(cursor,env),
                    4 if Rect::from_min_max(Pos2::new(196.0,31.0),Pos2::new(377.0,124.0)).contains(cursor)
                        =>Some((&mut self.todo_first,self.todo_scroll_max)),
                    3 if clipboard_body
                        =>Some((&mut self.clip_first,self.clipboard.lock().items.len().saturating_sub(crate::pages::CLIP_ROWS))),
                    3 if !clipboard_tab && Rect::from_min_max(Pos2::new(36.0,28.0),Pos2::new(383.0,128.0)).contains(cursor)
                        =>Some((&mut self.shelf_first,self.shelf.items.len().saturating_sub(5))),
                    _=>None,
                };
                let content_scrolls=list.as_ref().is_some_and(|(_,max)|*max>0);
                let scrolled=list.is_some_and(|(first,max)|{
                    let target=crate::core::frame::scroll_target(*first,max,next);
                    let changed=target!=*first;*first=target;changed
                });
                // 内容溢出时滚动列表并停在边界；未溢出时滚轮翻页。
                if !scrolled && !content_scrolls && !self.todo_choosing && self.t-self.wheel_page_at>=0.08 {
                    self.navigate_page(next);
                    self.wheel_page_at=self.t;
                }
                // 等价旧 raw_scroll_delta 清零：移除本帧滚轮事件。
                crate::core::frame::clear_wheel_events(&ctx);
            }
        }
    }

    pub(crate) fn expanded_height(&self)->f32 {
        #[cfg(windows)]
        if self.plugin_notice_detail_open() { return crate::plugin_notice_ui::DETAIL_HEIGHT; }
        // 通知页 / 审批页是覆盖页，不能随底层页面高度变化，否则滚轮或切页会让面板忽大忽小。
        if self.notifications_open { return PH + 96.0; }
        // 审批 suggestions 可能排成两行按钮，基础高度放不下会被底部裁掉。
        if self.approval_open { return PH + 96.0; }
        self.page_content_height() + if self.page_shortcuts_enabled() { PAGE_SHORTCUT_ROW_H } else { 0.0 }
    }

    /// 页面正文高度（不含底栏快捷切换行）。截图里"控件压住底部图标"的根因就是
    /// 本地曾直接用 PH=140 而漏掉上游的 BLUETOOTH_PAGE=194 / 性能页 360 等特例。
    pub(super) fn page_content_height(&self)->f32 {
        #[cfg(feature="sdk-js")]
        {
            if let Some(index)=self.page.checked_sub(PAGE_NAMES.len()) {
                let page=self.status_pages.get(index);
                #[cfg(windows)]
                if self.codex_panel.opened && page.is_some_and(|(id, _)| id == crate::codex_live_ui::SAMPLE_ID) {
                    return crate::codex_live_ui::PAGE_HEIGHT;
                }
                let height=page.map_or(
                    crate::plugin_status_ui::STATUS_PAGE_H, |(id,_)|self.plugins.status_height(id),
                );
                #[cfg(windows)]
                let height = height + page.map_or(0.0, |(id, _)| {
                    let attribution = if self.plugins.source_attribution(id).is_some() { crate::plugin_status_ui::ATTRIBUTION_HEIGHT } else { 0.0 };
                    let file_drop = if self.plugins.file_drop_spec(id).is_some() { crate::sdk_spike::local::plugin_file_drop::BAR_HEIGHT } else { 0.0 };
                    attribution + file_drop
                });
                return height;
            }
            if self.page==TODO_PAGE && self.plugins.has_card(){return PH+46.0;}
        }
        crate::page_view::view(self.page).map_or(PH, |view| (view.height)(self))
    }

    /// 翻页过渡中新页内容的水平位移。与 body() 里 `nc.shifted(page_slide_offset(e),..)`
    /// 的条件严格一致（in_tx：`page_from!=page && page_e()<PAGE_TURN_DURATION`），GPU 控件玻璃
    /// 用它平移透镜，跟页内容逐像素对齐；过渡结束后内容与透镜同时归位。
    pub(crate) fn page_slide_tx(&self)->f32{
        if self.page_from!=self.page && self.page_e()<PAGE_TURN_DURATION {self.page_slide_offset(self.page_e())}else{0.0}
    }

    /// 箭头图标与 GPU 液态透镜必须共用这一处判据；以前 `nav()` 看了
    /// `hide_page_arrows`，`ctl_geom()` 没看，隐藏箭头后透镜留在原地。
    pub(super) fn nav_arrows_visible(&self)->bool{
        self.nav_shown() && (!self.page_shortcuts_enabled() || !self.settings.hide_page_arrows)
    }

    pub(super) fn page_title(&self, page: usize, c: &Card) {
        #[cfg(feature="sdk-js")]
        if page>=PAGE_NAMES.len() {
            let accent=self.status_pages.get(page-PAGE_NAMES.len())
                .and_then(|(id,_)|self.plugins.status_title_accent(id));
            crate::plugin_status_ui::draw_title(
                c,self.navigation_page_name(page),accent,self.island_overlay_fill(),
            );
            return;
        }
        let base = 25.0;
        let view = crate::page_view::view(page).unwrap_or_else(crate::page_view::fallback_view);
        let Some((a, b, col)) = (view.title)(self, c) else { return; };
        let wa = c.text(15.0, base, a, size::TITLE, W::Bold, theme::WHITE, H::Left);
        if !b.is_empty() {
            c.text(15.0 + wa + 1.5, base, b, size::TITLE, W::Bold, col, H::Left);
        }
    }

    pub(super) fn render_page(&mut self, page: usize, c: &Card, header: &Card, env: &Env, cmds: &mut Vec<Cmd>) {
        #[cfg(all(windows, feature="sdk-js"))]
        if page == self.page && self.codex_live.is_configured()
            && page.checked_sub(PAGE_NAMES.len()).and_then(|index| self.status_pages.get(index))
                .is_some_and(|(id, _)| id == crate::codex_live_ui::SAMPLE_ID && self.plugins.codex_live_granted(id))
        {
            let visible = self.open && !env.fullscreen_hidden && !env.screen_locked;
            if visible {
                self.codex_panel.heading(c, self.codex_live.pending().len());
            }
            if self.codex_panel.opened {
                let show_details = visible && !self.status_values_blocked(env);
                let response = self.codex_panel.draw(c, &mut self.codex_live, show_details);
                if c.live {
                    self.plugin_form_focused = response.focused;
                    if response.request_focus { cmds.push(Cmd::Focus); }
                    self.plugin_canvas_frame = Some((page, crate::plugin_status_ui::InteractionResponse {
                        canvas_scroll: response.scroll_area,
                        ..Default::default()
                    }));
                }
                return;
            }
        }
        #[cfg(feature="sdk-js")]
        if let Some((id,_))=page.checked_sub(PAGE_NAMES.len()).and_then(|index|self.status_pages.get(index)) {
            let backdrop=crate::plugin_status_ui::StatusBackdrop{
                palette:self.island_palette(),island:self.island_overlay_fill(),
            };
            let visible=self.open && !env.fullscreen_hidden && !env.screen_locked;
            let page_card=if visible {c.clone()} else {c.ghost()};
            // 敏感值与按钮分别判断：截图/录屏隐藏敏感值时，按钮仍可点击。
            let hide_sensitive=!self.open || self.status_values_blocked(env);
            let block_actions=!self.open || crate::plugin_status_ui::plugin_actions_blocked(env);
            let interaction=self.plugins.draw_status_controls(&page_card,id,backdrop,hide_sensitive,block_actions);            #[cfg(windows)]
            if let Some((label,url,time))=self.plugins.source_attribution(id) {
                let top=self.plugins.status_height(id);
                crate::plugin_status_ui::draw_attribution(&page_card,id,top,label,url,time);
            }
            #[cfg(windows)]
            if self.plugins.file_drop_spec(id).is_some() {
                let mut top = self.plugins.status_height(id);
                if self.plugins.source_attribution(id).is_some() { top += crate::plugin_status_ui::ATTRIBUTION_HEIGHT; }
                let hovering = self.active_file_drop(env) == Some(id.as_str())
                    && env.cursor.is_some_and(|cursor| c.painter.clip_rect().contains(cursor))
                    && c.ui.input(|input| !input.raw.hovered_files.is_empty());
                let nav_space = if self.page_shortcuts_enabled() { PAGE_SHORTCUT_ROW_H + 24.0 } else { 31.0 };
                let footer = c.to_local(c.painter.clip_rect().max).y - nav_space;
                self.plugin_file_drop.draw(&page_card, &self.plugins, id, (top - 4.0).min(footer), hovering);
            }
            if c.live {
                self.plugin_form_focused=interaction.focused;
                if interaction.gained_focus {cmds.push(Cmd::Focus);}
                self.plugin_canvas_frame=Some((page,interaction));
            }
            return;
        }
        let view = crate::page_view::view(page).unwrap_or_else(crate::page_view::fallback_view);
        (view.draw)(self, c, header, env, cmds);
    }
}
