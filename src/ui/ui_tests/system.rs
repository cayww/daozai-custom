//! system 相关 UI 测试。
use super::*;

#[test]
fn clipboard_search_toggles_on_the_active_tab_and_filters_lines() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.show_page(3);h.app.shelf_tab=1;
    {let mut hist=h.app.clipboard.lock();hist.items.clear();
     hist.push("会议纪要：周四评审","09:31");hist.push("验证码 482913","09:32");}
    h.hover(H::local(209.0,60.0),1.2);
    // 点面板右下侧的放大镜：浮出搜索输入框。
    h.click(H::local(397.0,115.0));
    assert!(h.app.clip_search_open,"点放大镜应浮出搜索框");
    h.frame(vec![]);
    // 过滤只影响显示，历史本身不动。
    h.app.clip_query="会议".into();
    h.frame(vec![]);
    assert_eq!(h.app.clipboard.lock().items.len(),2,"搜索不能删改历史");
    assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text().contains("验证码 482913"))),"过滤后不该再画不匹配的记录");
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text().contains("会议纪要"))),"命中的记录要留下");
    h.click(H::local(397.0,115.0));
    assert!(!h.app.clip_search_open,"再点一次应收起搜索");
    assert!(h.app.clip_query.is_empty(),"收起搜索要清空关键词");
}

/// 自研 winit 循环不执行 egui OpenUrl 命令；验证渲染层能把反馈链接摘出来交给外壳。
#[test]
fn open_url_commands_are_drained_for_native_shell(){
    let mut commands=vec![
        egui::OutputCommand::CopyText("keep".into()),
        egui::OutputCommand::OpenUrl(egui::OpenUrl::new_tab("https://example.test/device-support")),
    ];
    let urls=crate::app::drain_open_url_commands(&mut commands);
    assert_eq!(urls,vec!["https://example.test/device-support".to_string()]);
    assert_eq!(commands.len(),1,"非 OpenUrl 命令要原样保留");
    assert!(matches!(&commands[0],egui::OutputCommand::CopyText(text) if text=="keep"));
}

/// 架构守卫：自研渲染循环不执行 egui 的 OpenUrl/CopyText 命令（egui-winit 未启用
/// webbrowser/arboard），每个 handle_platform_output 之前都必须先把命令摘出来排队，
/// 否则插件里点链接、复制内容会静默失效。新增渲染路径时若忘了 drain，此测试会失败。
#[test]
fn every_platform_output_handler_drains_commands_first(){
    for path in [
        concat!(env!("CARGO_MANIFEST_DIR"), "/src/d3d11/runtime.rs"),
        concat!(env!("CARGO_MANIFEST_DIR"), "/src/shell/winit_runner.rs"),
    ] {
        let src=std::fs::read_to_string(path).unwrap();
        let lines:Vec<&str>=src.lines().collect();
        for (i,line) in lines.iter().enumerate() {
            if line.contains("handle_platform_output") && !line.contains("fn ") && !line.contains("//") {
                let before=lines[i.saturating_sub(30)..=i].join("\n");
                assert!(before.contains("drain_open_url_commands"),
                    "{path}:{} 的 handle_platform_output 前缺少 OpenUrl drain",i+1);
                assert!(before.contains("drain_copy_text_commands"),
                    "{path}:{} 的 handle_platform_output 前缺少 CopyText drain",i+1);
            }
        }
    }
}

/// 自研渲染循环必须从 run_ui 返回的 FullOutput 里摘 OpenUrl，不能从 ctx.output_mut() 读：
/// 后者在 pass 结束后已被取走，插件画布 hit.open（常用网站）会因此静默丢链接。
#[test]
fn open_url_lives_in_full_output_not_context_after_run(){
    let ctx=egui::Context::default();
    let mut output=ctx.run_ui(egui::RawInput::default(),|ui|{
        ui.ctx().open_url(egui::OpenUrl::new_tab("https://www.baidu.com"));
    });
    let from_full=crate::app::drain_open_url_commands(&mut output.platform_output.commands);
    assert_eq!(from_full,vec!["https://www.baidu.com".to_string()],"命令必须在 FullOutput 里");
}

#[test]
fn mouse_passthrough_enabled_keeps_hover_expansion(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    assert!(h.app.active_mouse_passthrough_key().is_none());
    h.app.settings.mouse_passthrough = true;
    assert_eq!(h.app.active_mouse_passthrough_key().map(|key| key.name()), Some("Alt"));
    h.app.settings.mouse_passthrough_key = crate::model::MousePassthroughKey::parse("Ctrl");
    assert_eq!(h.app.active_mouse_passthrough_key().map(|key| key.name()), Some("Ctrl"));
    h.hover(H::local(209.5, 12.0), 1.0);
    assert!(h.app.progress() > 0.95, "开启鼠标穿透时，普通悬停仍应能展开岛仔");
}

#[test]
fn mouse_passthrough_setting_persists_across_settings_load(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    assert!(!h.app.mouse_passthrough_enabled());
    h.app.toggle_mouse_passthrough();
    assert!(h.app.mouse_passthrough_enabled());
    let path=crate::model::config_dir().join("settings.txt");
    let saved=std::fs::read_to_string(&path).expect("切换后应写出 settings.txt");
    assert!(saved.lines().any(|l|l=="mouse_passthrough=1"), "鼠标穿透开关应写入 settings.txt：{saved}");
    assert!(crate::model::Settings::load().mouse_passthrough, "重启重新加载应保持开启");
    // 快捷键与开关互不干扰：改键不改变开关状态。
    h.app.settings.mouse_passthrough_key=crate::model::MousePassthroughKey::parse("F9");
    assert!(h.app.mouse_passthrough_enabled());
    h.app.toggle_mouse_passthrough();
    assert!(!h.app.mouse_passthrough_enabled());
    let saved=std::fs::read_to_string(&path).unwrap();
    assert!(saved.lines().any(|l|l=="mouse_passthrough=0"), "关闭也应写入 settings.txt：{saved}");
    assert!(!crate::model::Settings::load().mouse_passthrough);
}

#[test]
fn copy_text_commands_are_drained_for_clipboard_writer(){
    let mut commands=vec![
        egui::OutputCommand::CopyText("MCP 配置".into()),
        egui::OutputCommand::OpenUrl(egui::OpenUrl::new_tab("https://example.test")),
    ];
    let texts=crate::app::drain_copy_text_commands(&mut commands);
    assert_eq!(texts,vec!["MCP 配置".to_string()]);
    assert_eq!(commands.len(),1,"非 CopyText 命令要原样保留");
}

#[test]
fn clicking_the_active_clipboard_tab_no_longer_opens_search() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.show_page(3);h.app.shelf_tab=1;
    assert!(!h.app.clip_search_open);
    // 第二个分栏（剪贴板）中心：shelf_tabs 从 x=13 起，第一栏约 50 宽。
    h.click(H::local(90.0,20.0));
    h.frame(vec![]);
    assert_eq!(h.app.shelf_tab,1,"仍在剪贴板分栏");
    assert!(!h.app.clip_search_open,"再点已选中的分栏不该展开搜索框");
}

#[test]
fn clipboard_image_entry_renders_without_panicking() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.show_page(3);h.app.shelf_tab=1;
    {
        let mut hist=h.app.clipboard.lock();
        hist.items.clear();
        hist.push_image(crate::clipboard::ImageMeta { file: "missing-thumb.png".into(), width: 1200, height: 800 }, "10:00");
    }
    h.hover(H::local(209.0,60.0),1.2);
    h.frame(vec![]);
    // 缩略图文件不存在时画占位块，条目文字与尺寸仍要出现。
    let drawn: Vec<String> = h.shapes.iter().filter_map(|s| if let egui::Shape::Text(t)=&s.shape {Some(t.galley.text().to_string())} else {None}).collect();
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text().contains("1200"))),
        "图片条目应显示尺寸描述，实际绘制：{drawn:?}");
    assert!(!drawn.iter().any(|text| text == "处理"), "图片条目不能提供「处理」按钮：{drawn:?}");
    // 点击条目本体不应崩溃；Windows 下会因为找不到 PNG 走复制失败分支。
    h.hover(H::local(209.0,60.0),0.5);
    h.click(H::local(200.0,44.0));
    h.frame(vec![]);
    assert_eq!(h.app.clipboard.lock().items.len(),1,"点击复制不应改动历史");
    // 文字条目仍应显示「处理」按钮（提取待办/翻译/润色）。
    { let mut hist=h.app.clipboard.lock(); hist.items.clear(); hist.push("会议纪要：周四评审","10:01"); }
    h.hover(H::local(209.0,60.0),0.5);
    h.frame(vec![]);
    let drawn: Vec<String> = h.shapes.iter().filter_map(|s| if let egui::Shape::Text(t)=&s.shape {Some(t.galley.text().to_string())} else {None}).collect();
    assert!(drawn.iter().any(|text| text == "处理"), "文字条目应显示「处理」按钮：{drawn:?}");
}

#[test]
fn wheel_clipboard_stays_at_both_edges() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.show_page(3);
    h.app.shelf_tab=1;
    for count in [crate::pages::CLIP_ROWS+1] {
        h.app.clipboard.lock().items.clear();
        for i in 0..count { h.app.clipboard.lock().push(&i.to_string(), "09:00"); }
        let last=count.saturating_sub(crate::pages::CLIP_ROWS);
        for (delta, first) in [(40.0,0),(-40.0,last),(-40.0,last),(40.0,0),(40.0,0)] {
            h.hover(H::local(300.0,60.0),0.4);
            h.wheel(delta);
            assert_eq!(h.app.page,3);
            assert_eq!(h.app.clip_first,first);
        }
        for (delta,page) in [(-40.0,4),(40.0,2)]{
            h.app.show_page(3);h.hover(H::local(210.0,18.0),0.4);h.wheel(delta);
            assert_eq!(h.app.page,page,"剪贴板列表外仍应允许滚轮翻页");
        }
    }
}

#[test]
fn battery_module_can_disable_only_the_power_warning() {
    use crate::extras::PetState;
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.show_battery=false;
    h.power=(Some(10),false);h.frame(vec![]);
    assert_eq!(h.app.pet_state(),PetState::Awake);
    h.network=Some(false);h.frame(vec![]);
    assert_eq!(h.app.pet_state(),PetState::Worried);
}

#[test]
fn windows_notification_echo_does_not_duplicate_own_reminders(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.frame(vec![]);
    h.app.alert("喝水时间到了","喝点水吧",2,true);
    h.app.settings.read_notifications=true;h.app.receive_notification("Windows 通知".into(),"test".into(),"喝水时间到了 · 喝点水吧".into());assert_eq!(h.app.history.len(),1);
    assert_eq!(h.app.alerts.len(),1,"岛仔发出的系统通知不能再次进入岛内通知队列");
    h.app.notification_apps.items.push(("mail".into(),"邮件".into(),true));h.app.receive_notification("邮件".into(),"mail".into(),"收到一封新邮件".into());assert_eq!(h.app.alerts.len(),2);assert!(h.app.bell.until>h.app.t);
}

#[test]
fn phone_icon_stays_painted_while_performance_bar_widens(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.bluetooth_notifications=false;
    h.app.settings.visible_pages[crate::app::BLUETOOTH_PAGE]=true;
    h.app.settings.show_bluetooth=true;
    h.app.settings.bluetooth_resident_custom=true;
    h.app.settings.bluetooth_pinned=vec!["phone".into()];
    h.app.settings.show_performance=false;
    h.bt=vec![crate::bt::Device{id:"phone".into(),name:"手机".into(),battery:Some(83),kind:crate::bt::DeviceKind::Phone,..Default::default()}];
    // 收起态先跑够帧数，让手机 SVG 的纹理进 egui 缓存。
    for _ in 0..12 {h.frame(vec![]);}
    let phone_tex={
        let manager=h.ctx.tex_manager();
        let textures=manager.read();
        let found=*textures.allocated().find(|(_,meta)|meta.name.contains("smartphone-bold.svg"))
            .map(|(id,_)|id).expect("收起态应已加载手机图标纹理");
        found
    };
    let painted=|h:&H|h.shapes.iter().any(|s|matches!(&s.shape,
        egui::Shape::Mesh(mesh) if mesh.texture_id==phone_tex));
    assert!(painted(&h),"收起态应画出手机图标");
    // 开启「显示在岛上」：常驻条从短胶囊拉成超宽岛，手机图标不能中途消失一帧。
    h.app.settings.show_performance=true;
    h.app.settings.performance_bar=crate::performance::BarStyle::Custom;
    h.app.settings.performance_metrics=511;
    for frame in 0..90 {
        h.frame(vec![]);
        assert!(painted(&h),"常驻条拉宽第 {frame} 帧手机图标消失（肉眼会闪一下）");
    }
}

#[test]
fn closing_app_notification_clears_its_bell_and_keeps_queued_messages(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for lyrics in [false,true]{
        let mut h=H::new();h.app.settings.island_lyrics=lyrics;h.app.settings.read_notifications=true;h.app.settings.notification_preview=true;
        if lyrics {
            h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),playing:true,position:7.0,duration:120.0,..Default::default()};
            h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:00]晚风吹过了山岗"));
        }
        for _ in 0..60{h.frame(vec![]);}
        h.app.receive_notification("测试消息".into(),"notice.test".into(),"第一条消息".into());
        for _ in 0..60{h.frame(vec![]);}
        let bell=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Path(p)if p.points.len()==17=>Some(p.visual_bounding_rect().center()),_=>None}).unwrap();
        let close=h.ctx.read_response(egui::Id::unique(("card",true,"external-dismiss"))).unwrap().rect;
        assert!(bell.x>close.right(),"通知铃铛应位于岛内最右侧");
        h.app.receive_notification("测试消息".into(),"notice.test".into(),"第二条消息".into());
        h.click(close.center());
        assert!(h.app.notice.is_none());assert!(h.app.bell.until<=h.t,"关闭正文也应结束铃铛提醒");
        h.frame(vec![]);assert_eq!(h.app.notice.as_ref().unwrap().body,"第二条消息");
        for _ in 0..30{h.frame(vec![]);}
        h.click_text("关闭");h.cursor=None;
        for _ in 0..60{h.frame(vec![]);}
        assert!(h.app.notice.is_none());assert!(h.app.hud_notice.is_none());
        assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Circle(c)if c.fill==egui::Color32::from_rgb(255,72,72))),"关闭后不能残留铃铛红点");
    }
}

#[cfg(feature = "sdk-js")]
#[cfg(feature = "__upstream_tests_off__")]
#[test]
fn bottom_page_shortcuts_fit_the_performance_panel_with_all_pages_enabled() {
    use crate::app::{PAGE_NAMES, PERFORMANCE_PAGE};
    use crate::model::Dock;

    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for dock in [Dock::Top,Dock::Bottom] {
        let mut h=H::new();
        install_page_shortcuts_fixture(&mut h);
        h.app.plugins.enable(SHORTCUT_FIXTURE_ID,true).unwrap();
        h.app.settings.dock=dock;
        h.app.settings.visible_pages.fill(true);
        h.app.show_page(PERFORMANCE_PAGE);
        for _ in 0..100 {frame_control_draw(&mut h,None,vec![]);}
        let response=|kind:&str,page| h.ctx.read_response(egui::Id::unique(("card",true,(kind,page))))
            .expect("展开完整面板应显示快捷图标和页码点");
        let center_y=response("page-shortcut",PERFORMANCE_PAGE).interact_rect.center().y;
        for page in 0..PAGE_NAMES.len() {
            let icon=response("page-shortcut",page).interact_rect;
            let dot=response("dot",page).interact_rect;
            assert!(icon.width()>=25.0);
            assert!((icon.center().y-center_y).abs()<0.1 && (dot.center().y-center_y).abs()<0.1);
            assert!(icon.top()>=0.0 && dot.bottom()<=WIN_H);
        }
    }
}

#[test]
fn new_notification_sways_twice_then_stops_and_restarts_on_the_next_one() {
    for (i,expected_positive) in [true,false,true,false].into_iter().enumerate(){
        let angle=crate::paint::bell_swing(0.95*(i as f64*0.25+0.125));
        assert_eq!(angle>0.0,expected_positive);
    }
    assert_eq!(crate::paint::bell_swing(1.0),0.0);
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.frame(vec![]);
    h.app.settings.read_notifications=true;h.app.receive_notification("测试通知".into(),"test.notification".into(),"第一条".into());
    let first=h.app.bell.at;
    for _ in 0..90{h.frame(vec![]);}
    h.app.settings.read_notifications=true;h.app.receive_notification("测试通知".into(),"test.notification".into(),"第二条".into());
    assert!(h.app.bell.at>first+1.0);
    h.frame(vec![]);
    assert!(h.app.bell.until>h.t);
}

#[test]
fn wechat_notifications_work_without_toast_permission_and_stop_when_disabled(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.frame(vec![]);
    h.app.receive_wechat_reminder();assert!(h.app.alerts.is_empty());
    h.app.settings.wechat_notifications=true;
    h.app.settings.save();assert!(crate::model::Settings::load().wechat_notifications);
    assert!(!h.app.settings.read_notifications);
    h.app.receive_wechat_reminder();h.app.tick_alerts();
    let notice=h.app.notice.as_ref().unwrap();
    assert_eq!(notice.title,"微信");assert_eq!(notice.body,"有新消息 · 请到微信查看");
    assert!(h.app.history.is_empty());
    assert!(!h.app.pending.iter().any(|c|matches!(c,crate::app::Cmd::Notify(..))));
    h.app.settings.wechat_notifications=false;h.app.tick_alerts();assert!(h.app.notice.is_none());
    h.app.settings.wechat_notifications=true;h.app.settings.notifications=false;
    h.app.receive_wechat_reminder();assert!(h.app.alerts.is_empty());
}

#[test]
fn notification_preview_masks_fullwidth_and_zero_width_codes(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.settings.read_notifications=true;h.app.settings.notification_preview=true;
    for body in ["验证码 １２３４５６，请勿泄露","验证码 12\u{200b}3456，请勿泄露"] {
        h.app.receive_notification("测试".into(),"external.test".into(),body.into());
        assert_eq!(h.app.alerts.back().unwrap().body,"验证码 ••••••，请勿泄露");
    }
}

/// 内存实测：模拟长时间听歌（不断出现新汉字）并浏览各页面，输出进程内存、字形图集和贴图占用。
/// 运行：DAOZAI_ATLAS=4096 DAOZAI_PPP=1.5 cargo test --lib memory_profile -- --ignored --nocapture --test-threads=1
#[test]
#[ignore="内存实测，按需运行"]
fn memory_profile_long_listening_session(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let side:usize=std::env::var("DAOZAI_ATLAS").ok().and_then(|s|s.parse().ok()).unwrap_or(4096);
    let ppp:f32=std::env::var("DAOZAI_PPP").ok().and_then(|s|s.parse().ok()).unwrap_or(1.5);
    let songs:usize=std::env::var("DAOZAI_SONGS").ok().and_then(|s|s.parse().ok()).unwrap_or(120);
    // 匿名内存≈Windows 的私有内存；文件映射（程序代码、系统字体）可在进程间共享，不计入私有内存。
    fn rss()->String{
        let status=std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let kb=|key:&str|status.lines().find_map(|l|l.strip_prefix(key)?.trim().trim_end_matches(" kB").trim().parse::<f64>().ok()).unwrap_or(0.0)/1024.0;
        format!("匿名={:>6.1}MB 文件映射={:>6.1}MB",kb("RssAnon:"),kb("RssFile:"))
    }
    fn report(label:&str,h:&H){
        let [w,hgt]=h.ctx.fonts(|f|f.font_image_resolution());
        let tex:usize=h.ctx.tex_manager().read().allocated().map(|(_,m)|m.bytes_used()).sum();
        let galleys=h.ctx.fonts(|f|f.num_galleys_in_cache());
        // 图集在 CPU 端按 f32 存覆盖率，显卡端再按 RGBA 存一份。
        println!("{label:<16} {} 图集={w}x{hgt}（CPU≈{:.1}MB）贴图合计={:.1}MB 文字缓存={galleys}",rss(),(w*hgt*4) as f64/1048576.0,tex as f64/1048576.0);
    }
    println!("{:<16} {}","测试进程基线",rss());
    let mut h=H::new();h.app.settings.island_lyrics=true;h.app.show_lyrics=true;
    println!("{:<16} {}","创建界面后",rss());
    let mut seed=12345u64;let mut next=||{seed=seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);(seed>>33) as u32};
    let run=|h:&mut H,media:&crate::smtc::NowPlaying|{
        h.t+=1.0/60.0;
        let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(crate::app::CANVAS_W,WIN_H))),time:Some(h.t),max_texture_side:Some(side),
            viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(ppp),..Default::default()})).collect(),..Default::default()};
        let env=Env{t:h.t,clock:"09:41:00".into(),today:"2026-10-28".into(),date:"10月28日 周三".into(),media:media.clone(),cursor:h.cursor,bt_ready:true,..Default::default()};
        let app=&mut h.app;
        let out=h.ctx.run_ui(raw, |ui|{let _=app.frame(ui,Rect::from_min_size(ui.max_rect().min,Vec2::new(WIN_W,WIN_H)),&env);});
        h.shapes=out.shapes;
    };
    let idle=crate::smtc::NowPlaying::default();
    for _ in 0..30 {run(&mut h,&idle);}
    report("启动后",&h);
    for page in 0..8 {h.app.show_page(page);for _ in 0..20 {run(&mut h,&idle);}}
    report("浏览8个页面后",&h);
    for song in 0..songs {
        // 常用字约 3000 个：每首歌 40 句、每句 8–12 字，从中随机取，接近真实歌词的用字分布。
        let lines:Vec<String>=(0..40).map(|_|(0..8+next()%5).map(|_|char::from_u32(0x4E00+next()%3000).unwrap()).collect()).collect();
        let lrc=lines.iter().enumerate().map(|(i,l)|format!("[{:02}:{:02}.00]{l}\n",i*3/60,i*3%60)).collect::<String>();
        let title=format!("测试歌曲{song}");
        h.app.set_lyrics(&title,"歌手",200.0,crate::lyrics::parse_lrc(&lrc));
        if song==songs/2 {h.app.show_page(0);}
        for i in 0..40 {
            let media=crate::smtc::NowPlaying{title:title.clone(),artist:"歌手".into(),duration:200.0,position:i as f64*3.0+0.5,playing:false,..Default::default()};
            for _ in 0..2 {run(&mut h,&media);}
        }
        if (song+1)%20==0 {report(&format!("听完{}首",song+1),&h);}
    }
}

#[test]
fn exited_messenger_unreads_clear_their_badges_and_notifications(){
    use crate::app::{Messenger,Unread};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.settings.wechat_notifications=true;h.app.settings.read_notifications=true;
    h.app.receive_wechat_reminder_from(100,11);h.frame(vec![]);
    assert_eq!(h.app.notice.as_ref().and_then(|notice|notice.messenger()),Some(Messenger::Wechat));
    h.app.receive_wechat_reminder_from(200,22);h.app.receive_wechat_reminder_from(300,33);
    h.app.receive_notification("QQ".into(),"QQ".into(),"测试".into());
    for (pid,window) in [(200,22),(100,11)]{
        h.app.discard_unread(Unread{source:Messenger::Wechat,pid,window});h.frame(vec![]);
        assert!(h.app.pending_messengers.contains(&Unread{source:Messenger::Wechat,pid:300,window:33}));
        assert_eq!(h.app.notice.as_ref().and_then(|notice|notice.messenger()),Some(Messenger::Wechat));
    }
    h.app.discard_unread(Unread{source:Messenger::Wechat,pid:300,window:33});h.frame(vec![]);
    assert_eq!(h.app.pending_messengers,[Unread::of(Messenger::Qq)]);
    assert!(h.app.alerts.iter().all(|notice|notice.messenger()!=Some(Messenger::Wechat)));
    assert_ne!(h.app.notice.as_ref().and_then(|notice|notice.messenger()),Some(Messenger::Wechat));
    h.app.discard_unread(Unread::of(Messenger::Qq));h.frame(vec![]);
    assert!(h.app.pending_messengers.is_empty());
    assert!(h.app.alerts.iter().all(|notice|notice.messenger()!=Some(Messenger::Qq)));
    assert_ne!(h.app.notice.as_ref().and_then(|notice|notice.messenger()),Some(Messenger::Qq));
}

#[test]
fn messenger_notifications_keep_separate_badges_until_the_client_is_viewed(){
    use crate::app::{Cmd,Messenger,Unread};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.settings.wechat_notifications=true;h.app.settings.read_notifications=true;
    h.frame(vec![]);h.app.receive_wechat_reminder();
    for _ in 0..60{h.frame(vec![]);}
    h.click_text("查看");assert!(h.cmds.contains(&Cmd::ViewMessenger(Unread::of(Messenger::Wechat))));
    h.click_text("关闭");assert!(h.app.notice.is_none());
    h.cursor=None;h.app.receive_notification("QQ".into(),"QQ".into(),"小林 · 测试".into());
    for _ in 0..360{h.frame(vec![]);}
    assert!(h.app.notice.is_none());
    let sources=|h:&H|h.app.pending_messengers.iter().map(|u|u.source).collect::<Vec<_>>();
    assert_eq!(sources(&h),[Messenger::Wechat,Messenger::Qq]);
    // 收起时两条未读叠成一个入口，点它展开面板，再在旁边的胶囊里逐个点开。
    h.frame(vec![]);
    let stack=h.ctx.read_response(egui::Id::unique(("card",true,"messenger-stack"))).expect("叠放入口可点击").rect.center();
    h.click(stack);for _ in 0..60{h.frame(vec![]);}
    assert!(h.app.open);
    for source in [Messenger::Wechat,Messenger::Qq]{
        h.frame(vec![]);
        let pos=h.ctx.read_response(egui::Id::unique(("card",true,source.name()))).expect("胶囊图标可点击").rect.center();
        h.cmds.clear(); h.click(pos);assert!(h.cmds.contains(&Cmd::ViewMessenger(Unread::of(source))),"{source:?} {pos:?} {:?}",h.cmds);
        h.app.viewed_messenger(source);h.frame(vec![]);
    }
    assert!(h.app.pending_messengers.is_empty());
    h.app.receive_wechat_reminder();h.app.receive_wechat_reminder();
    assert_eq!(sources(&h),[Messenger::Wechat]);
    h.app.settings.wechat_notifications=false;h.frame(vec![]);assert!(h.app.pending_messengers.is_empty());
}

#[test]
fn messenger_notifications_align_with_system_banner(){
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.wechat_notifications=true;
    h.app.settings.read_notifications=true;
    h.frame(vec![]);h.app.receive_wechat_reminder();
    for _ in 0..360{h.frame(vec![]);}
    h.app.receive_notification("ChatGPT".into(),"ChatGPT".into(),"测试".into());
    for _ in 0..60{h.frame(vec![]);}
    let rect=|name|h.ctx.read_response(egui::Id::unique(("card",true,name))).unwrap().rect;
    let badge=rect("微信");let close=rect("external-dismiss");
    assert!(badge.left()>close.right());
    assert!((badge.center().y-close.center().y).abs()<1.1);
}

/// 通知来源页两种模式都要能渲染：全部应用（显示应用列表）与仅 QQ（隐藏列表）。
#[test]
fn notification_source_page_renders_in_both_modes(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings_open=true;
    h.app.settings_category=5; // 「通知、邮箱与日程」分组
    h.app.settings_tab=6;
    h.ctx.set_embed_viewports(false);
    // 三种状态：全部应用 / 仅 QQ / 停止监听（都要能渲染且不显示应用开关）。
    for (read,qq_only) in [(true,false),(true,true),(false,false),(false,true)] {
        h.app.settings.read_notifications=read;
        h.app.settings.qq_only=qq_only;
        for _ in 0..2 {
            let time=h.t;
            let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();
            egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
                let id=viewport.ids.this;
                *capture.lock().unwrap()=Some(ctx.run_ui(egui::RawInput{time:Some(time),viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(690.0,560.0))),viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(1.0),..Default::default()})).collect(),..Default::default()}, |ui| (viewport.viewport_ui_cb)(ui)));
            });
            let _root=h.ctx.run_ui(egui::RawInput{time:Some(time),..Default::default()}, |ui| h.app.settings_ui(ui.ctx(),false));
            assert!(output.lock().unwrap().is_some(),"read={read} qq_only={qq_only} 时设置页应完成渲染");
            h.t+=1.0/60.0;
        }
    }
}

/// 手机连接通知不再有独立的「短信与来电」开关：只受通知读取总开关约束。
#[test]
fn phone_notifications_follow_read_notifications_only(){
    let mut h=H::new();
    h.app.settings.read_notifications=true;
    let phone_id="Microsoft.YourPhone_8wekyb3d8bbwe!App";
    for qq_only in [false,true] {
        h.app.settings.qq_only=qq_only;
        assert!(h.app.accepts_notification(phone_id,true),
            "qq_only={qq_only}：手机连接通知应始终按普通通知处理");
        assert_eq!(h.app.accepts_notification("D:/x/Steam.exe",false),!qq_only,
            "qq_only={qq_only}：非 QQ 应用应只受监听范围控制");
    }
    h.app.settings.read_notifications=false;
    assert!(!h.app.accepts_notification(phone_id,true),"未开启通知读取时手机通知不接收");
}

#[test]
fn toast_stays_readable_after_a_modal_file_dialog_blocks_the_ui_loop(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.frame(vec![]);
    h.app.say("已修好所有网易云快捷方式，重启客户端后生效");
    // 选文件会打开模态对话框，阻塞 UI 循环；回来时 Env::t 已经跳过十几秒。
    // 起点必须对齐到阻塞后的第一帧，否则提示一帧就被判过期、用户完全看不到。
    h.t+=12.0;
    h.frame(vec![]);
    let (message,elapsed)=h.app.toast_now().expect("阻塞后提示仍应可见");
    assert!(message.contains("已修好"));
    assert!(elapsed<0.5,"提示起点应对齐到阻塞后的第一帧，实际 {elapsed}");
    // 停留时间要够把最长的一句读完，且最终会自己消失。
    h.t+=3.0;h.frame(vec![]);
    assert!(h.app.toast_now().is_some(),"3 秒后仍应可读");
    h.t+=4.0;h.frame(vec![]);
    assert!(h.app.toast_now().is_none(),"超过 6 秒后应消失");
}

#[test]
fn phone_notification_receive_path_also_registers_app(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.frame(vec![]);
    h.app.settings.read_notifications=true;
    h.app.settings.notifications=true;
    let before=h.app.phone_apps.items.len();
    // WinRT 监听器实际走的是 receive_notification_from（不经过 notify_phone）
    h.app.receive_notification_from(
        "手机连接".into(),
        "Microsoft.YourPhone_8wekyb3d8bbwe!App".into(),
        "小红书 · 有人回复了你".into(),
        None,
    );
    assert_eq!(h.app.phone_apps.items.len(),before+1,"手机通知必须自动登记新App到名单");
    assert_eq!(h.app.phone_apps.items.last().unwrap().0,"小红书");
    // 同一 App 再来一条不重复登记
    h.app.receive_notification_from(
        "手机连接".into(),
        "Microsoft.YourPhone_8wekyb3d8bbwe!App".into(),
        "小红书 · 又一条".into(),
        None,
    );
    assert_eq!(h.app.phone_apps.items.len(),before+1,"同一App不能重复登记");
    // 非手机通道不登记
    h.app.receive_notification_from("QQ".into(),"QQ".into(),"新App名 · 消息".into(),None);
    assert_eq!(h.app.phone_apps.items.len(),before+1,"非手机通道不应登记到手机名单");
}

/// 超长常驻岛变短时，窗口区域必须按动画中尚未缩回的岛宽取大，
/// 否则前几帧玻璃两端会被系统裁掉，等弹簧到位才恢复（用户 2026-11-28 反馈）。
#[test]
fn wide_bar_shrink_keeps_window_region_around_the_animating_glass() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.visible_pages[crate::app::PERFORMANCE_PAGE]=true;
    h.app.settings.skin=crate::model::Skin::Liquid;
    h.app.settings.island_shape=crate::model::IslandShape::Pill;
    h.app.settings.performance_bar=crate::performance::BarStyle::Dashboard;
    h.app.settings.performance_metrics=crate::performance::Metric::ALL.iter().map(|m|m.bit()).fold(0u16,|a,b|a|b);
    h.app.settings.show_performance=true;
    for _ in 0..180 {h.frame(vec![]);}
    assert!(h.app.w.pos>crate::app::PW,"前置条件：常驻条应比展开面板宽");

    h.app.settings.show_performance=false;
    for i in 0..30 {
        h.frame(vec![]);
        let b=crate::gpu_glass::uniforms().body_rect;
        let body=Rect::from_min_size(Pos2::new(b[0],b[1]),Vec2::new(b[2],b[3]));
        assert!(h.region.contains_rect(body),
            "第 {i} 帧窗口区域必须包住玻璃：region={:?} body={:?} w={:.1}",h.region,body,h.app.w.pos);
    }
}
