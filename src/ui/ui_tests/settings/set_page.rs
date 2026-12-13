//! 设置相关 UI 测试：page。
use super::super::*;

#[test]
fn calendar_combines_platforms_and_settings_tabs_do_not_filter_events() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    let feishu=crate::calendar::Config{provider:crate::calendar::Provider::Feishu,username:"飞书账号".into(),href:None,server:None};
    let ding=crate::calendar::Config{provider:crate::calendar::Provider::DingTalk,username:"钉钉账号".into(),..feishu.clone()};
    crate::calendar::save_config(&feishu).unwrap();crate::calendar::save_config(&ding).unwrap();
    h.app.calendar=crate::app::CalendarState::load();
    let day=chrono::Local::now().date_naive();
    let event=|uid:&str|crate::mail::Meeting{all_day:false,end:None,title:uid.into(),start:chrono::Local::now().timestamp()+60,at:"18:00".into(),uid:uid.into()};
    for (cfg,uid) in [(&feishu,"飞书会议"),(&ding,"钉钉会议")] {
        h.app.calendar_event(crate::calendar::Event::Synced{config:cfg.clone(),events:vec![event(uid)],at:"17:00".into()});
    }
    assert_eq!(h.app.calendar_entries(day).len(),2);
    h.frame(vec![]);
    for provider in [feishu.provider,ding.provider] {
        assert!(h.app.history.iter().any(|alert|alert.meeting.as_ref().is_some_and(|(_,source)|source==provider.label())),"所有平台都应提醒");
    }
    h.app.select_calendar_provider(feishu.provider);
    assert_eq!(h.app.calendar_entries(day).len(),2);
    assert_eq!(h.app.calendar.form.username,feishu.username);
    h.app.select_calendar_provider(crate::calendar::Provider::WeCom);
    assert_eq!(h.app.calendar_entries(day).len(),2);
    assert!(h.app.calendar.form.username.is_empty());
    h.app.request_calendar_month(true);
    h.app.calendar_event(crate::calendar::Event::MonthLoaded{config:feishu.clone(),month:crate::calendar::month_start(day),result:Ok(vec![event("飞书月历")])});
    assert!(h.app.calendar.view.loading,"另一平台尚未返回，仍应保持同步状态");
    h.app.calendar_event(crate::calendar::Event::MonthLoaded{config:ding.clone(),month:crate::calendar::month_start(day),result:Err("钉钉暂时不可用".into())});
    assert!(!h.app.calendar.view.loading);
    assert_eq!(h.app.calendar_entries(day).len(),2,"单平台失败不能清掉另一平台或自己的提醒缓存");
    let shared=event("同一个会议");
    for config in [&feishu,&ding] {
        h.app.calendar_event(crate::calendar::Event::MonthLoaded{config:config.clone(),month:crate::calendar::month_start(day),result:Ok(vec![shared.clone()])});
    }
    let entries=h.app.calendar_entries(day);
    assert_eq!(entries.len(),1);
    assert_eq!(entries[0].sources.len(),2,"同一个会议只显示一次，但保留两个平台的来源");
    h.app.select_calendar_provider(feishu.provider);
    h.app.forget_calendar();
    assert_eq!(h.app.calendar_entries(day).len(),1);
    h.app.calendar_event(crate::calendar::Event::Synced{config:feishu,events:vec![event("旧连接结果")],at:"17:01".into()});
    assert_eq!(h.app.calendar_entries(day).len(),1);
}

#[test]
fn shelf_drop_zone_leaves_normal_hover_and_text_selection_unchanged(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    for _ in 0..90{h.frame(vec![]);}let zone=h.file_drop_zone.unwrap();
    assert_eq!(zone.width(),PW);assert_eq!(zone.height(),96.0);
    let point=zone.right_bottom()-Vec2::splat(12.0);assert!(!h.hit.contains(point));
    h.hover(point,0.8);assert!(!h.app.open);
    h.frame(vec![egui::Event::PointerButton{pos:point,button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}]);
    h.hover(point,0.8);assert!(!h.app.open,"按住鼠标拖选文字不应打开置物架");
    h.frame(vec![egui::Event::PointerButton{pos:point,button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}]);
    h.app.settings.visible_pages[3]=false;h.frame(vec![]);assert!(h.file_drop_zone.is_none());
}

#[test]
fn shelf_file_drag_opens_below_the_island_and_cancellation_restores_the_page(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.go(1,1.0);for _ in 0..90{h.frame(vec![]);}
    let point=h.file_drop_zone.unwrap().right_bottom()-Vec2::splat(12.0);
    assert!(!h.hit.contains(point));h.cursor=Some(point);
    h.hovered_files.push(egui::HoveredFile{path:Some(crate::model::config_dir().join("拖入文件.txt")),..Default::default()});
    h.frame(vec![]);assert!(h.app.open && h.app.page==3 && h.app.drag_hot,"文件进入感应区应立即展开置物架");
    for _ in 0..60{h.frame(vec![]);}assert!(h.app.open);
    h.hovered_files.clear();h.cursor=None;for _ in 0..60{h.frame(vec![]);}
    assert!(!h.app.drag_hot && !h.app.open);assert_eq!(h.app.page,1);
    assert!(h.app.shelf.items.is_empty(),"取消拖入不应保存文件");
}

#[test]
fn shelf_quick_drop_in_the_capture_zone_shows_the_added_file(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.frame(vec![]);
    let path=crate::model::config_dir().join("快速拖入.txt");std::fs::create_dir_all(path.parent().unwrap()).unwrap();std::fs::write(&path,"test").unwrap();
    h.cursor=Some(h.file_drop_zone.unwrap().right_bottom()-Vec2::splat(12.0));
    h.dropped_files.push(test_dropped_file(path.clone()));
    for _ in 0..90{h.frame(vec![]);}
    assert!(h.app.open && h.app.page==3);assert_eq!(h.app.shelf.items,vec![path.clone()]);assert!(path.exists());
    let mut h=H::new();for _ in 0..90{h.frame(vec![]);}
    h.cursor=Some(h.file_drop_zone.unwrap().right_bottom()-Vec2::splat(12.0));h.app.settings.visible_pages[3]=false;
    h.dropped_files.push(test_dropped_file(path));h.frame(vec![]);
    assert!(!h.app.open && !h.app.settings_open,"关闭置物架后应忽略拖入");
}

#[test]
fn hold_open_pin_keeps_shelf_expanded_and_nav_arrows_match_the_lens(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.show_page(crate::app::SHELF_PAGE);
    for _ in 0..90 {h.frame(vec![]);}
    // 置物架页的图钉出现后点击；即使移开鼠标也应保持展开。
    let pin=h.ctx.read_response(egui::Id::unique(("card",true,"hold-open"))).expect("置物架应显示保持展开图钉").interact_rect.center();
    h.click(pin);
    h.cursor=None;
    for _ in 0..120 {h.frame(vec![]);}
    assert!(h.app.open,"点图钉后鼠标移开仍应保持展开");
    // 箭头点击区（nav）与 GPU 透镜几何（ctl_geom）必须同锚点。
    for page in [crate::app::SHELF_PAGE,crate::app::CALENDAR_PAGE,crate::app::MAIL_PAGE] {
        h.app.show_page(page);
        for _ in 0..60 {h.frame(vec![]);}
        let expected=h.app.nav_arrow_y();
        let lens=h.app.ctl_geom(crate::app::Ctl::NavL).unwrap().0.center().y;
        assert!((lens-expected).abs()<0.01,"第 {page} 页透镜与箭头锚点不一致：{lens} vs {expected}");
    }
}

/// 上游 v0.6.70：设置侧栏的功能列表在滚动区里，插件/关于等固定在底部。
/// 最小高度下底部项仍可见，且功能项仍被渲染（在滚动区内）。
#[test]
fn settings_sidebar_scrolls_main_and_keeps_bottom_items_fixed(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.open_settings();h.ctx.set_embed_viewports(false);
    let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();
    egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
        let id=viewport.ids.this;
        let raw=egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(600.0,450.0))),
            viewports:std::iter::once((id,egui::ViewportInfo::default())).collect(),..Default::default()};
        *capture.lock().unwrap()=Some(ctx.run_ui(raw,|ctx|(viewport.viewport_ui_cb)(ctx)));
    });
    for _ in 0..3 {let _=h.ctx.run_ui(Default::default(),|ctx|h.app.settings_ui(ctx,false));}
    let frame=output.lock().unwrap().take().unwrap();
    let label_rect=|label:&str|frame.shapes.iter().find_map(|s|match &s.shape{
        egui::Shape::Text(t) if t.galley.text()==label && t.pos.x<180.0=>Some(t.visual_bounding_rect()),_=>None});
    let about=label_rect("关于").expect("侧栏应固定显示关于");
    let custom=label_rect("自定义与集成").expect("侧栏应固定显示自定义与集成");
    assert!(about.bottom()<=450.0 && custom.bottom()<=450.0,"底部项超出窗口");
    assert!(custom.top()>about.top(),"自定义与集成应排在关于下方");
    assert!(label_rect("系统性能").is_some(),"滚动区应保留功能列表项");
}

#[test]
fn wheel_overflowing_shelf_stays_at_both_edges(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    for count in [6,9]{
        h.app.shelf.items=(0..count).map(|i|std::path::PathBuf::from(format!("scroll-test-{i}.txt"))).collect();
        h.app.shelf_first=0;h.app.show_page(3);
        let last=count-5;
        for (delta,first) in [(40.0_f32,0),(-40.0,1),(-400.0,last),(-40.0,last),(40.0,last-1),(400.0,0),(40.0,0)]{
            h.hover(H::local(300.0,60.0),0.7);
            for _ in 0..(delta.abs() as usize/40){h.wheel(delta.signum()*40.0);}
            assert_eq!(h.app.page,3,"置物架溢出后连续滚动或停顿再滚都应留在本页，条数 {count}");
            assert_eq!(h.app.shelf_first,first);
        }
        for (delta,page) in [(-40.0,4),(40.0,2)]{
            h.hover(H::local(300.0,60.0),0.7);
            h.click(H::local(if delta<0.0 {398.0}else{21.0},68.0));
            assert_eq!(h.app.page,page,"置物架溢出后仍应允许箭头切页");
            h.app.show_page(3);h.hover(H::local(210.0,18.0),0.3);h.wheel(delta);
            assert_eq!(h.app.page,page,"置物架顶栏仍应允许滚轮翻页");
            h.app.show_page(3);
        }
    }
}

#[test]
fn navigation_wraps_between_nine_pages_and_notification_settings_remain_accessible() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.set_page_visible(11,false); // 测试假定原 9 页，关掉默认开启的时光岛
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);h.click(H::local(21.0,68.0));assert_eq!(h.app.page,8);
    h.hover(H::local(300.0,60.0),0.8);h.click(H::local(398.0,88.0));assert_eq!(h.app.page,0);
    h.app.open_settings_category(3);assert!(h.app.settings_open);assert_eq!(h.app.settings_tab,6);
}

#[test]
fn shelf_remove_keeps_original_file() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let file=crate::model::config_dir().join("保留文件.txt");std::fs::create_dir_all(file.parent().unwrap()).unwrap();std::fs::write(&file,"内容").unwrap();
    h.app.shelf.add(&file).unwrap();h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);h.app.go(3,1.0);h.hover(H::local(300.0,60.0),0.8);
    h.click(H::local(233.0,39.0));assert!(h.app.shelf.items.is_empty());assert!(file.exists());assert!(crate::model::Shelf::load().items.is_empty());
}

#[test]
fn shelf_duplicate_drop_reports_existing_files_and_preserves_the_current_page() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let dir=crate::model::config_dir();std::fs::create_dir_all(&dir).unwrap();
    let files:Vec<_>=(0..7).map(|i|{let path=dir.join(format!("文件-{i}.txt"));std::fs::write(&path,"内容").unwrap();path}).collect();
    h.app.on_drop(files.clone());h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);h.app.shelf_first=0;
    h.app.on_drop(vec![files[0].clone()]);h.hover(H::local(300.0,60.0),0.3);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="该文件已在置物架中")));
    h.app.on_drop(vec![files[0].clone(),files[1].clone()]);h.hover(H::local(300.0,60.0),0.3);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="这些文件已在置物架中")));
    assert_eq!(h.app.shelf_first,0,"重复添加不应将列表跳到最后");
    assert_eq!(h.app.shelf.items,files);assert_eq!(crate::model::Shelf::load().items,files);
}

#[test]
fn shelf_drop_distinguishes_new_duplicate_and_missing_files() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let dir=crate::model::config_dir();std::fs::create_dir_all(&dir).unwrap();
    let old=dir.join("已添加.txt");let new=dir.join("新文件.txt");let missing=dir.join("已移动.txt");
    for file in [&old,&new]{std::fs::write(file,"内容").unwrap();}
    h.app.on_drop(vec![old.clone()]);h.app.on_drop(vec![old.clone(),new.clone(),new.clone(),missing.clone()]);
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="已添加 1 个文件，2 个已存在，1 个无法添加")));
    assert_eq!(h.app.shelf.items,vec![old.clone(),new]);
    std::fs::remove_file(&old).unwrap();h.app.on_drop(vec![old]);h.hover(H::local(300.0,60.0),0.3);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="文件不存在或无法访问")));
}

#[test]
fn task_editor_saves_and_cancels_inside_island(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);
    h.app.todos.items.push(crate::model::TodoItem{text:"准备会议".into(),done_on:None,due:None,reminded:false,..Default::default()});h.app.go(4,1.0);h.hover(H::local(300.0,60.0),0.8);h.app.open_task_dialog(0);
    h.hover(H::local(300.0,60.0),0.2);assert!(h.app.is_editing());h.click(H::local(326.0,110.0));assert!(!h.app.is_editing());assert_eq!(h.app.todos.items[0].text,"准备会议");
    h.app.open_task_dialog(0);h.frame(vec![egui::Event::Key{key:egui::Key::Escape,physical_key:None,pressed:true,repeat:false,modifiers:Default::default()}]);assert!(!h.app.is_editing());
}

#[cfg(feature = "__upstream_tests_off__")]
#[test]
fn page_arrows_stay_at_same_position_across_pages_and_docks() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    use crate::model::Dock;

    for dock in [Dock::Top,Dock::Bottom,Dock::Left,Dock::Right] {
        let mut h=H::new();
        h.app.settings.dock=dock;
        h.app.settings.visible_pages.fill(true);
        let pages=h.app.settings.page_order;
        h.app.show_page(pages[0]);
        for _ in 0..100 {frame_control_draw(&mut h,None,vec![]);}

        let arrow_rects=|h:&H| ["nav-l","nav-r"].map(|id| {
            let rect=h.ctx.read_response(egui::Id::unique(("card",true,id)))
                .expect("展开后应显示翻页箭头").interact_rect;
            assert!((rect.size()-Vec2::splat(26.0)).length()<0.01);
            rect
        });
        let fixed=arrow_rects(&h);
        for (arrow,targets) in [(1,pages[1..].to_vec()),(0,pages[..pages.len()-1].iter().rev().copied().collect())] {
            let pos=fixed[arrow].center();
            frame_control_draw(&mut h,Some(pos),vec![egui::Event::PointerMoved(pos)]);
            for target in targets {
                for pressed in [true,false] {
                    frame_control_draw(&mut h,Some(pos),vec![egui::Event::PointerButton {
                        pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default(),
                    }]);
                }
                assert_eq!(h.app.page(),target,"{dock:?} 停靠时应能在同一个位置连续点击翻页");
                for _ in 0..20 {
                    frame_control_draw(&mut h,Some(pos),vec![]);
                    for (actual,expected) in arrow_rects(&h).into_iter().zip(fixed) {
                        assert!((actual.center()-expected.center()).length()<0.01,
                            "{dock:?} 停靠切到第 {target} 页时，翻页箭头位置发生移动");
                    }
                }
            }
        }
    }
}

#[test]
fn shelf_remove_icon_stays_centered_on_hover_and_preserves_the_file(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for ppp in [1.0,1.25,1.5,2.0]{
        let mut h=H::new();h.ctx.set_pixels_per_point(ppp);
        let path=crate::model::config_dir().join("设计说明.txt");std::fs::create_dir_all(path.parent().unwrap()).unwrap();std::fs::write(&path,"保留原文件").unwrap();
        h.app.shelf.items=vec![path.clone()];h.app.show_page(3);
        for pointer in [H::local(300.0,60.0),H::local(233.0,39.0)]{
            h.hover(pointer,1.0);
            let button=h.ctx.read_response(egui::Id::unique(("card",true,("shelf-remove",&path)))).unwrap().rect;
            let ink=h.shapes.iter().filter_map(|s|match &s.shape{
                egui::Shape::LineSegment{points,..} if points.iter().all(|p|button.shrink(2.0).contains(*p)) && (points[0].x-points[1].x).abs()>2.0 && (points[0].y-points[1].y).abs()>2.0=>Some(Rect::from_two_pos(points[0],points[1])),_=>None,
            }).fold(Rect::NOTHING,|a,b|a.union(b));
            assert!(ink.is_positive() && ink.center().distance(button.center())<0.4,"置物架移除图案应与按钮同心");
        }
        h.click(H::local(233.0,39.0));assert!(h.app.shelf.items.is_empty());assert!(path.exists());
    }
}

#[cfg(feature = "__upstream_tests_off__")]
#[test]
fn page_management_hiding_controls_sidebar_and_persists(){
    use crate::app::{FOCUS_PAGE,MUSIC_PAGE,WATER_PAGE};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings_tab=crate::extras::SETTINGS_TAB_PAGES;
    h.app.open_settings();
    h.ctx.set_embed_viewports(false);
    for _ in 0..3 {draw_page_management(&mut h,vec![]);}
    let sidebar_has=|h:&H,label:&str|page_management_text_rects(h,label).any(|rect|rect.right()<180.0);
    let toggle=|h:&mut H,page:&str|{
        let point=page_management_switch(h,page,true).0.center();
        click_page_management(h,point);
        draw_page_management(h,vec![]);
    };
    let act=|h:&mut H,page:&str,action:&str|{
        let title=page_management_row_title(h,page,true);
        let point=page_management_text_rects(h,action)
            .find(|rect|rect.left()>title.right() && (rect.center().y-title.center().y).abs()<24.0)
            .unwrap_or_else(||panic!("找不到 {page} 的操作 {action}")).center();
        click_page_management(h,point);
        draw_page_management(h,vec![]);
    };

    toggle(&mut h,"音乐");
    assert!(!h.app.module_on(MUSIC_PAGE));
    assert!(sidebar_has(&h,"音乐"),"普通关闭应保留设置入口");
    act(&mut h,"音乐","隐藏入口");
    assert!(!sidebar_has(&h,"音乐"));
    act(&mut h,"音乐","显示入口");
    assert!(!h.app.module_on(MUSIC_PAGE));
    assert!(sidebar_has(&h,"音乐"));

    toggle(&mut h,"音乐");
    h.app.show_page(MUSIC_PAGE);
    act(&mut h,"音乐","关闭并隐藏");
    assert!(!h.app.module_on(MUSIC_PAGE));
    assert_ne!(h.app.page(),MUSIC_PAGE);
    h.app.settings=crate::model::Settings::load();
    assert!(h.app.settings.hidden_settings_pages[MUSIC_PAGE]);
    assert!(!h.app.module_on(MUSIC_PAGE));
    draw_page_management(&mut h,vec![]);
    assert!(!sidebar_has(&h,"音乐"));
    assert!(sidebar_has(&h,"页面管理") && sidebar_has(&h,"功能") && sidebar_has(&h,"系统性能"));
    toggle(&mut h,"音乐");
    assert!(h.app.module_on(MUSIC_PAGE));
    assert!(!crate::model::Settings::load().hidden_settings_pages[MUSIC_PAGE]);
    assert!(sidebar_has(&h,"音乐"));

    act(&mut h,"专注","关闭并隐藏");
    assert!(h.app.settings.hidden_settings_pages[FOCUS_PAGE]);
    assert!(sidebar_has(&h,"专注与健康"),"健康仍需要共用入口");
    act(&mut h,"健康","关闭并隐藏");
    assert!(h.app.settings.hidden_settings_pages[WATER_PAGE]);
    assert!(!sidebar_has(&h,"专注与健康"));
    act(&mut h,"健康","显示入口");
    assert!(!h.app.module_on(WATER_PAGE) && !h.app.settings.hidden_settings_pages[WATER_PAGE]);
    assert!(sidebar_has(&h,"专注与健康"));

    h.app.settings.visible_pages.fill(false);
    h.app.set_page_visible(MUSIC_PAGE,true);
    h.app.set_page_settings_hidden(MUSIC_PAGE,true);
    assert!(h.app.module_on(MUSIC_PAGE) && !h.app.settings.hidden_settings_pages[MUSIC_PAGE]);
}

#[cfg(feature = "sdk-js")]
#[test]
fn page_management_page_shortcuts_use_plugin_controls() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.settings_theme=crate::settings_theme::SettingsTheme::Dark;
    h.app.settings_tab=crate::extras::SETTINGS_TAB_PAGES;
    h.app.settings.show_page_shortcuts=true;
    h.app.open_settings();
    h.ctx.set_embed_viewports(false);
    for _ in 0..12 {draw_page_management(&mut h,vec![]);}
    let find_title=|h:&H,label:&str| h.shapes.iter().find_map(|shape|match &shape.shape {
        egui::Shape::Text(text) if text.galley.text()==label=>Some(text.visual_bounding_rect()),
        _=>None,
    });
    let arrow_label="隐藏左右翻页箭头";
    assert!(find_title(&h,arrow_label).is_none(),"未安装插件时应隐藏箭头开关");
    install_page_shortcuts_fixture(&mut h);
    h.app.plugins.enable(SHORTCUT_FIXTURE_ID,true).unwrap();
    for _ in 0..12 {draw_page_management(&mut h,vec![]);}
    let shortcut_title=find_title(&h,"快捷切换图标").expect("页面管理应显示已启用插件的图标设置");
    let arrows_title=find_title(&h,arrow_label).expect("页面管理应显示已启用插件的箭头设置");
    for title in [shortcut_title,arrows_title] {
        assert!(h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(text)
            if text.galley.text()=="插件" && text.visual_bounding_rect().left()>=title.right()
                && (text.visual_bounding_rect().center().y-title.center().y).abs()<8.0)),
            "快捷切换设置标题旁应有插件小标");
    }
    let switch_center=|h:&H,title:Rect,fill| h.shapes.iter().find_map(|shape|match &shape.shape {
        egui::Shape::Rect(rect) if rect.fill==fill && (rect.rect.width()-38.0).abs()<0.1
            && (rect.rect.center().y-title.center().y).abs()<24.0 => Some(rect.rect.center()),
        _=>None,
    });
    let click_switch=|h:&mut H,pos| {
        for pressed in [true,false] {
            draw_page_management(h,vec![egui::Event::PointerMoved(pos),egui::Event::PointerButton{
                pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default(),
            }]);
        }
    };
    let purple=egui::Color32::from_rgb(140,127,208);
    let pos=switch_center(&h,arrows_title,egui::Color32::from_gray(86)).expect("隐藏箭头开关应默认为灰色");
    click_switch(&mut h,pos);
    for _ in 0..12 {draw_page_management(&mut h,vec![]);}
    assert!(switch_center(&h,arrows_title,purple).is_some(),"隐藏箭头开关开启后应变紫色");
    assert!(h.app.settings.show_page_shortcuts,"隐藏箭头不应改变快捷图标显示");
    let settings=std::fs::read_to_string(crate::model::config_dir().join("settings.txt")).unwrap();
    assert!(settings.lines().any(|line|line=="hide_page_arrows=1"),"切换开关后应保存隐藏箭头偏好");

    let pos=switch_center(&h,shortcut_title,purple).expect("快捷切换图标开启时应用紫色开关");
    click_switch(&mut h,pos);
    assert!(!h.app.settings.show_page_shortcuts);
    assert!(h.app.plugins.active_page_shortcut_colors().is_some(),"隐藏图标时插件仍启用");
    h.app.plugins.enable(SHORTCUT_FIXTURE_ID,false).unwrap();
    draw_page_management(&mut h,vec![]);
    assert!(find_title(&h,arrow_label).is_none(),"停用插件后应隐藏箭头开关");
}

#[cfg(feature = "__upstream_tests_off__")]
#[test]
fn page_management_resident_switches_follow_their_modules(){
    use crate::app::{BLUETOOTH_PAGE,PAGE_NAMES,QUOTA_PAGE,WEATHER_PAGE};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.settings_theme=crate::settings_theme::SettingsTheme::Dark;
    h.app.settings_tab=10;h.app.open_settings();h.ctx.set_embed_viewports(false);
    h.app.settings.show_clock=true;
    h.app.settings.show_battery=true;
    h.app.settings.show_weather=true;
    h.app.settings.visible_pages=[true;11];
    h.app.settings.show_bluetooth=false;
    h.app.quota.config.compact=true;
    h.app.quota.config.save();
    for _ in 0..3 {draw_page_management(&mut h,vec![]);}

    let selected=|h:&H,rect:Rect|{
        h.shapes.iter().find_map(|s|match &s.shape{
            egui::Shape::Circle(c) if c.radius==7.0&&c.center.y==rect.center().y&&rect.contains(c.center)
                =>Some(c.center.x>rect.center().x),
            _=>None,
        }).expect("找不到开关圆点")
    };

    // 逐项使用页面管理的开关，检查退出当前页面、保存以及重新进入。
    for (page,name) in PAGE_NAMES.iter().enumerate() {
        h.app.show_page(page);
        draw_page_management(&mut h,vec![]);
        let point=page_management_switch(&h,name,true).0.center();
        click_page_management(&mut h,point);
        assert!(!h.app.module_on(page),"{name} 应可关闭");
        assert_ne!(h.app.page(),page,"关闭 {name} 时应退出当前页");
        assert!(!crate::model::Settings::load().visible_pages[page]);
        click_page_management(&mut h,point);
        assert!(h.app.module_on(page),"{name} 应可重新开启");
        assert!(crate::model::Settings::load().visible_pages[page]);
        h.app.show_page(page);
        assert_eq!(h.app.page(),page,"重新开启后应能进入 {name}");
    }

    let residents=[(WEATHER_PAGE,"天气",true),(BLUETOOTH_PAGE,"无线设备电量",false),(QUOTA_PAGE,"AI 额度",true)];
    draw_page_management(&mut h,vec![]);
    let active_fills=residents.map(|(_,label,_)|page_management_switch(&h,label,false).1);
    for (page,_,_) in residents {
        let point=page_management_switch(&h,PAGE_NAMES[page],true).0.center();
        click_page_management(&mut h,point);
        assert!(!h.app.module_on(page));
    }
    for ((_,label,preferred),active_fill) in residents.into_iter().zip(active_fills) {
        let (rect,fill)=page_management_switch(&h,label,false);
        assert_eq!(selected(&h,rect),preferred,"{label} 功能关闭后应保留开关圆点位置");
        assert_eq!(fill,egui::Visuals::dark().gray_out(active_fill),"{label} 应按原轨道颜色淡化");
        click_page_management(&mut h,rect.center());
        assert_eq!(selected(&h,page_management_switch(&h,label,false).0),preferred,"{label} 置灰后应无法切换");
    }
    let saved=crate::model::Settings::load();
    assert!(saved.show_weather && !saved.show_bluetooth && crate::quota::Config::load().compact);
    assert!(h.app.settings.show_weather && !h.app.settings.show_bluetooth && h.app.quota.config.compact);
    for label in ["时间","电量"] {
        let rect=page_management_switch(&h,label,false).0;
        click_page_management(&mut h,rect.center());
    }
    assert!(!h.app.settings.show_clock && !h.app.settings.show_battery,"系统组件应独立于功能页");

    for (page,label,preferred) in residents {
        let point=page_management_switch(&h,PAGE_NAMES[page],true).0.center();
        click_page_management(&mut h,point);
        assert!(h.app.module_on(page));
        draw_page_management(&mut h,vec![]);
        let rect=page_management_switch(&h,label,false).0;
        assert_eq!(selected(&h,rect),preferred,"{label} 重新开启功能后应恢复原有常驻偏好");
        click_page_management(&mut h,rect.center());
    }
    let saved=crate::model::Settings::load();
    assert!(!saved.show_weather && saved.show_bluetooth && !crate::quota::Config::load().compact);
}

#[test]
fn clock_residency_switch_in_page_management_saves(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    fn draw(h:&mut H,raster:&mut crate::preview_raster::Raster,events:Vec<egui::Event>){
        let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();h.t+=0.02;let time=h.t;
        egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
            let id=viewport.ids.this;
            *capture.lock().unwrap()=Some(ctx.run_ui(egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(780.0,1400.0))),time:Some(time),events:events.clone(),viewports:std::iter::once((id,egui::ViewportInfo::default())).collect(),..Default::default()}, |ui| (viewport.viewport_ui_cb)(ui)));
        });
        let root=h.ctx.run_ui(Default::default(), |ui| h.app.settings_ui(ui.ctx(),false));let child=output.lock().unwrap().take().unwrap();
        raster.update_textures(&root.textures_delta);raster.update_textures(&child.textures_delta);h.shapes=child.shapes;
    }
    for dark in [true,false] {
        let mut h=H::new();h.app.settings.settings_theme=if dark{crate::settings_theme::SettingsTheme::Dark}else{crate::settings_theme::SettingsTheme::Light};
        h.app.settings_tab=10;h.app.open_settings();h.ctx.set_embed_viewports(false);
        let mut raster=crate::preview_raster::Raster::new(780,1400);
        assert!(h.app.settings.show_clock,"已有配置默认保持时间常驻");
        for _ in 0..3{draw(&mut h,&mut raster,vec![]);}
        let title=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()=="时间"=>Some(t.visual_bounding_rect()),_=>None}).expect("状态组件应提供时间开关");
        let point=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Rect(r)if (r.rect.width()-34.0).abs()<0.01&&(r.rect.height()-20.0).abs()<0.01&&r.rect.center().y>title.top()&&r.rect.center().y<title.bottom()+24.0=>Some(r.rect.center()),_=>None}).unwrap();
        for expected in [false,true] {
            for pressed in [true,false]{draw(&mut h,&mut raster,vec![egui::Event::PointerMoved(point),egui::Event::PointerButton{pos:point,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()}]);}
            draw(&mut h,&mut raster,vec![]);
            assert_eq!(h.app.settings.show_clock,expected);assert_eq!(crate::model::Settings::load().show_clock,expected,"常驻时间开关应自动保存");
            let preview=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text().contains(':')&&t.galley.job.sections.first().is_some_and(|s|(s.format.font_id.size-crate::theme::size::PILL_CLOCK).abs()<0.01)=>Some(t.fallback_color.a()),_=>None}).expect("常驻排列应保留时间的位置");
            assert_eq!(preview==255,expected,"关闭时间后排列预览应置灰");
            if let Some(dest)=std::env::var_os("DAOZAI_CLOCK_RESIDENCY_PREVIEW") {
                let dest=std::path::PathBuf::from(dest);std::fs::create_dir_all(&dest).unwrap();
                raster.buf.fill([0.08,0.08,0.09,1.0]);raster.draw(&h.ctx.tessellate(h.shapes.clone(),1.0),1.0);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                image::save_buffer(dest.join(format!("settings-{}-{}.png",if dark{"dark"}else{"light"},if expected{"on"}else{"off"})),&rgba,780,1400,image::ColorType::Rgba8).unwrap();
            }
        }
    }
}

#[test]
#[ignore = "按需导出：浅色皮肤下每个页面的展开态，用于排查配色"]
fn skin_gallery_pages(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_SKIN_PREVIEW_DIR").expect("需指定预览目录"));
    std::fs::create_dir_all(&dest).unwrap();
    let skins=std::env::var("DAOZAI_SKINS").unwrap_or_else(|_|"glass_light,cream,classic".into());
    for skin in skins.split(',').map(crate::model::Skin::parse) {
        for page in 0..9usize {
            let mut h=H::new();h.app.settings.skin=skin;h.app.settings.island_shape=crate::model::IslandShape::Pill;
            h.quota_accounts(2);
            h.app.todos.items.push(crate::model::TodoItem{text:"整理岛仔皮肤反馈".into(),done_on:None,due:Some("2026-11-05 10:00".into()),reminded:false,..Default::default()});
            h.app.todos.items.push(crate::model::TodoItem{text:"已完成的事项".into(),done_on:Some("2026-11-04".into()),due:None,reminded:false,..Default::default()});
            h.media=crate::smtc::NowPlaying{title:"Paper Boats".into(),artist:"The Lanterns".into(),position:64.0,duration:201.0,playing:true,..Default::default()};
            let (w,hgt)=((crate::app::CANVAS_W*2.0) as usize,(WIN_H*2.0) as usize);
            let mut raster=crate::preview_raster::Raster::new(w,hgt);
            for frame in 0..140 {
                let t=frame as f64/60.0;
                if frame==40 { if page==8 {h.app.open_calendar_editor(None);} else {h.app.show_page(page);} }
                let env=Env{t,clock:"22:46:00".into(),today:"2026-11-04".into(),date:"11月4日 周三".into(),media:h.media.clone(),cursor:Some(Pos2::new(WIN_W/2.0,20.0)),backdrop:Some([0.8,0.84,0.88]),glass_blur:true,..Default::default()};
                let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(crate::app::CANVAS_W,WIN_H))),time:Some(t),
                    viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
                let output=h.ctx.run_ui(raw, |ui|{let win=Rect::from_min_size(ui.max_rect().min,Vec2::new(WIN_W,WIN_H));h.app.frame(ui,win,&env);});
                raster.update_textures(&output.textures_delta);
                if frame==139 {
                    raster.buf.fill([0.80,0.84,0.88,1.0]);
                    raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
                    let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                    let image=image::RgbaImage::from_raw(w as u32,hgt as u32,rgba).unwrap();
                    image::imageops::crop_imm(&image,160,0,960,500).to_image().save(dest.join(format!("page-{}-{page}.png",skin.key()))).unwrap();
                }
                raster.free_textures(&output.textures_delta);
            }
        }
    }
}

#[test]
fn side_dock_file_drag_opens_the_shelf_and_drop_saves_it(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let (w,hgt)=(crate::side_dock::SIDE_W,crate::side_dock::SIDE_H);
    let path=crate::model::config_dir().join("侧边拖入.txt");std::fs::create_dir_all(path.parent().unwrap()).unwrap();std::fs::write(&path,"x").unwrap();
    for dock in [crate::model::Dock::Left,crate::model::Dock::Right] {
        let mut h=H::new();h.app.settings.dock=dock;
        let edge=if dock==crate::model::Dock::Left{10.0}else{w-10.0};
        let at=Pos2::new(edge,hgt/2.0);
        let frame=|h:&mut H,hovered:bool,dropped:bool|{
            h.t+=1.0/60.0;
            let env=Env{t:h.t,clock:"09:41:00".into(),cursor:Some(at),..Default::default()};
            let mut raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(w,hgt))),time:Some(h.t),focused:true,..Default::default()};
            if hovered {raw.hovered_files.push(egui::HoveredFile{path:Some(path.clone()),..Default::default()});}
            if dropped {raw.dropped_files.push(test_dropped_file(path.clone()));}
            let app=&mut h.app;let mut out=None;
            let _=h.ctx.run_ui(raw, |ui|{out=Some(app.frame(ui,Rect::from_min_size(ui.max_rect().min,Vec2::new(w,hgt)),&env));});
            out.unwrap()
        };
        let out=frame(&mut h,false,false);
        let zone=out.file_drop_zone.expect("置物架开启时侧边也有拖放感应区");
        assert!(zone.contains(at),"{dock:?} 感应区应覆盖贴边的胶囊：{zone:?}");
        frame(&mut h,true,false);
        assert!(h.app.drag_hot && h.app.page==3,"{dock:?} 文件拖到胶囊上应切到置物架");
        for _ in 0..40 {frame(&mut h,true,false);}
        assert!(h.app.open);
        frame(&mut h,false,true);
        assert!(h.app.shelf.items.contains(&path),"{dock:?} 松手后应放进置物架");
        h.app.shelf.items.clear();h.app.shelf.save();
    }
}

#[test]
fn shelf_menu_last_action_fits_inside_window_and_works(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.shelf.items=vec![r"folder\menu-test.zip".into()];
    h.app.show_page(3);
    let point=H::local(209.5,101.0);
    h.hover(point,1.2);
    for pressed in [true,false]{
        h.frame(vec![egui::Event::PointerButton{pos:point,button:egui::PointerButton::Secondary,pressed,modifiers:Default::default()}]);
    }
    h.hover(point,1.5);
    assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==r"folder\menu-test.zip")));
    let label=h.shapes.iter().find_map(|s|match &s.shape{
        egui::Shape::Text(t) if t.galley.text()=="从置物架移除"=>Some(Rect::from_min_size(t.pos,t.galley.size())),
        _=>None,
    }).expect("右键菜单应显示移除操作");
    assert!(h.top_bar_notice.is_none(),"置物架菜单不能触发通知置顶");
    assert!(h.region.contains_rect(h.app.shelf_menu_rect.unwrap() + h.ctx.style_of(egui::Theme::Dark).visuals.popup_shadow.margin()));
    assert!(h.app.shelf_menu_rect.unwrap().contains_rect(label));
    h.hover(label.center(),1.0);
    assert!(h.app.open);
    h.click(label.center());
    assert!(h.app.shelf.items.is_empty());
}

#[test]
fn every_module_settings_tab_maps_to_its_page(){
    // tab 编号与 SETTINGS_GROUPS 对齐：19=系统性能（原 15 已被「自定义与集成」占用）。
    // tab 编号已与上游对齐：15=系统性能、16=无线设备、19=自定义与集成（不映射功能页）。
    let titles=["常规","音乐与歌词","专注","健康提醒","待办","置物","通知","邮箱","日程","关于","页面管理","AI 额度","天气","外观","位置","系统性能","无线设备","插件","插件详情","自定义与集成","时光岛"];
    let mut pages:Vec<_>=(0..titles.len()).filter_map(crate::extras::settings_tab_module).collect();
    for tab in 0..titles.len() {
        if let Some(page)=crate::extras::settings_tab_module(tab) {assert!(crate::app::PAGE_NAMES[page].chars().next()==titles[tab].chars().next(),"{} ↔ {}",titles[tab],crate::app::PAGE_NAMES[page]);}
    }
    pages.sort();assert_eq!(pages,(0..crate::app::PAGE_NAMES.len()).collect::<Vec<_>>(),"每个功能页面各有一个设置分页");
}

/// 上游 v0.6.70 回归：从插件设置页切回内置页时，必须清掉 settings_plugin，
/// 否则正文继续画便签/金价插件页（截图里只换了标题）。
#[test]
fn builtin_settings_navigation_clears_stale_plugin_page() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings_plugin=Some("daozai.notes".into());
    h.app.settings_tab=crate::extras::SETTINGS_TAB_PLUGIN_DETAIL;
    h.app.open_page_settings(crate::app::MAIL_PAGE);
    assert!(h.app.settings_plugin.is_none(),"切回内置页必须清空插件页状态");
    assert_eq!(h.app.settings_tab,crate::app::PAGE_SETTINGS_TABS[crate::app::MAIL_PAGE]);
    assert!(h.app.settings_open);
}

/// 时光岛设置页必须画自己的说明，不能落到关于页（tab 20 曾有此回归）。
#[test]
fn time_island_settings_tab_renders_its_own_body() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    let out = h.ctx.run_ui(egui::RawInput::default(), |ui| {
        h.app.tab_time_island(ui);
    });
    let has = |label: &str| out.shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Text(t) if t.galley.text() == label));
    assert!(has("关联功能"), "时光岛设置页应画出「关联功能」，实际正文未渲染");
    assert!(!has("关于岛仔"), "时光岛设置页不应显示关于页内容");
}
