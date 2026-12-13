//! 设置相关 UI 测试：mail。
use super::super::*;

#[test]
fn v0649_settings_and_mail_accounts_survive_upgrade(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let _h=H::new();
    let directory=crate::model::config_dir();
    std::fs::create_dir_all(&directory).unwrap();
    let legacy=concat!("settings_theme=dark\npet=0\nminimal=1\nbrowser_minimal=1\n",
        "visible_pages=10111111\npage_order=5,2,0,1,3,4,6,7\nshow_battery=0\n",
        "system_hud=0\nread_notifications=1\nnotifications=0\nsound=1\n",
        "lyrics_enabled=0\nisland_lyrics=1\nlyric_delay_ms=-650\nhide_fullscreen=0\n",
        "focus_minutes=45\nrest_minutes=10\nwater_minutes=60\nserving_ml=300\nwater_start=8\nwater_end=23\n",
        "mail_enabled=0\nmail_code=0\nmail_interval=300\nmail_ics=30\ncalendar_prompt=0\ncalendar_auto_sync=0\n");
    std::fs::write(directory.join("settings.txt"),legacy).unwrap();
    let upgraded=crate::model::Settings::load();
    assert!(!upgraded.mail_code_only_notifications && !upgraded.mail_code_popup);
    assert!(upgraded.display_id.is_empty() && upgraded.avoid_apps.is_empty());
    assert!(upgraded.avoid_browsers && upgraded.bluetooth_notifications);
    assert!(!upgraded.clock_12h && !upgraded.notification_preview);
    assert_eq!(upgraded.clock_period,0);assert_eq!(upgraded.mail_code_hide_seconds,60);
    for _ in 0..2 {
        crate::model::Settings::load().save();
        let saved=std::fs::read_to_string(directory.join("settings.txt")).unwrap();
        for line in legacy.lines().filter(|line|!line.starts_with("visible_pages=")&&!line.starts_with("page_order=")){assert!(saved.lines().any(|value|value==line),"升级保存不能改变旧设置：{line}");}
        assert!(saved.lines().any(|value|value.starts_with("visible_pages=101111111")),"旧页面开关应保留，并默认开启天气页");
        assert!(saved.lines().any(|value|value=="page_order=5,2,0,1,3,4,6,7,8,9,10,11"),"旧顺序应保留，并把天气页接在最后");
    }
    std::fs::write(directory.join("mail-accounts.json"),br#"[{"email":"OldUser@qq.com","provider":"qq","enabled":true},{"email":"old@icloud.com","provider":"icloud","enabled":false}]"#).unwrap();
    let accounts=crate::mail::load_accounts();
    assert_eq!(accounts.len(),2);assert!(accounts.iter().all(|account|account.custom.is_none()));
    assert_eq!(accounts[0].credential_key(),"olduser@qq.com");
    assert_eq!(accounts[0].endpoint().unwrap(),("imap.qq.com".into(),993,"OldUser@qq.com".into()));
    assert!(!accounts[1].enabled);
    crate::mail::save_accounts(&accounts);assert_eq!(crate::mail::load_accounts(),accounts);
}

#[test]
fn mail_filter_lens_geometry_matches_text_layout_with_and_without_code(){
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let check = |with_code: bool| {
        let mut h = H::new();
        h.app.mail.accounts = vec![crate::mail::Account{
            custom: None, email: "a@qq.com".into(), provider: crate::mail::Provider::Qq,
            use_windows_proxy:false, enabled: true,
        }];
        if with_code {
            h.app.mail_event(crate::mail::Event::Mail { item: crate::mail::Item {
                received_unix: None, account: "a@qq.com".into(), from: "GitHub".into(),
                subject: "verify".into(), time: "09:41".into(), code: Some("482913".into()),
                html: String::new().into(), summary: "code".into(), links: vec![], meeting: None, uid: 42,
            }, new: true });
        }
        h.app.show_page(5);
        h.hover(H::local(300.0,60.0),0.4);
        let (list_x,tab_w,tab_gap,acct_x,acct_w)=h.app.mail_filter_layout();
        assert_eq!(list_x, if with_code{182.0}else{36.0});
        // 账号 chip 的 GPU 透镜必须与 CPU 文字/命中区同一矩形。
        let lens=h.app.ctl_geom(crate::app::Ctl::MailAccount).unwrap().0;
        assert!((lens.left()-acct_x).abs()<0.01 && (lens.width()-acct_w).abs()<0.01,
            "{with_code}: 账号 chip 透镜 {lens:?} 与布局 ({acct_x},{acct_w}) 不一致");
        // 全部 tab 的滑动透镜中心应落在该段文字中心。
        let tab_lens=h.app.ctl_geom(crate::app::Ctl::MailTab).unwrap().0;
        assert!((tab_lens.center().x-(list_x+tab_w/2.0)).abs()<0.01,
            "{with_code}: MailTab 透镜中心 {} 不在段中心 {}",tab_lens.center().x,list_x+tab_w/2.0);
        assert!((tab_lens.width()-tab_w).abs()<0.01,"{with_code}: MailTab 透镜宽度应等于段宽");
        // 三组控件水平不重叠。
        assert!(list_x+2.0*(tab_w+tab_gap) <= acct_x,"{with_code}: tab 与账号 chip 重叠");
    };
    check(false);
    check(true);
}

#[test]
fn top_bar_notice_covers_the_compact_mail_badge_and_detail(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.island_lyrics=true;
    h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),playing:true,position:7.0,duration:120.0,..Default::default()};
    h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:00]晚风吹过了山岗\n[01:00]下一句"));
    for _ in 0..60{h.frame(vec![]);}
    assert!(h.top_bar_notice.is_none());

    h.app.new_mail_alert("项目组 · 新邮件".into());
    for _ in 0..60{h.frame(vec![]);}
    assert!(h.app.compact_notices());
    let badge=h.ctx.read_response(egui::Id::unique(("card",true,"notice-badge"))).expect("应显示通知图标").interact_rect.center();
    let hit=h.top_bar_notice.expect("紧凑的邮件通知应提供置顶命中区");
    assert!(hit.contains(badge));
    assert!(!hit.contains(h.hit.center()),"邮件通知命中区应避开歌词");

    h.click_notice_badge();
    h.frame(vec![]);
    let detail=h.ctx.read_response(egui::Id::unique(("card",true,"notice-action"))).expect("邮件详情应提供查看按钮");
    let hit=h.top_bar_notice.expect("展开邮件详情后应继续提供通知命中区");
    assert!(hit.contains(badge) && hit.contains_rect(detail.interact_rect));
    h.click_text("查看");
    h.frame(vec![]);
    assert_eq!(h.app.page,crate::app::MAIL_PAGE);
    for _ in 0..90 { h.frame(vec![]); }
    assert!(h.top_bar_notice.is_none(),"邮件通知结束后应清空通知命中区");
}

#[test]
fn mail_hyperlink_click_requests_the_default_browser() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.mail.accounts=vec![crate::mail::Account{custom: None, email:"a@qq.com".into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true}];
    h.app.mail.recent=vec![crate::mail::Item {received_unix: None, account:"a@qq.com".into(),from:"产品团队".into(),subject:"评审文档".into(),time:"09:41".into(),code:None,html: String::new().into(), summary:"请查看以下文档。".into(),links:vec![crate::mail::Link{label:"查看文档".into(),url:"https://example.com/review?a=1&b=2".into()}],meeting:None,uid:10}];
    h.app.mail.open_uid=Some(("a@qq.com".into(),10));h.app.show_page(5);
    h.hover(H::local(300.0,60.0),1.0);
    let link=h.shapes.iter().find_map(|shape|match &shape.shape{egui::Shape::Text(text)if text.galley.text().contains("查看文档")=>Some(text.visual_bounding_rect()),_=>None}).expect("应展示邮件的超链接");
    h.click(link.center());
    assert!(h.cmds.iter().any(|cmd|matches!(cmd,crate::app::Cmd::OpenUrl(url)if url=="https://example.com/review?a=1&b=2")),"点击后应通过默认浏览器打开完整地址");
}

#[test]
fn code_copy_confirmation_stays_below_the_island_and_does_not_capture_hover() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for detail in [false,true] {
        let mut h=H::new();
        h.app.mail.accounts=vec![crate::mail::Account{custom: None, email:"a@qq.com".into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true}];
        h.app.mail.recent=vec![crate::mail::Item {received_unix: None, account:"a@qq.com".into(),from:"GitHub".into(),subject:"登录验证码".into(),time:"09:41".into(),code:Some("482913".into()),html: String::new().into(), summary:"请勿向他人透露验证码。".into(),links:vec![],meeting:None,uid:42}];
        for item in h.app.mail.recent.clone(){h.app.mail.privacy.observe(&item,true,h.app.t,chrono::Utc::now().timestamp());}
        if detail {h.app.mail.open_uid=Some(("a@qq.com".into(),42));}
        h.app.show_page(5);h.hover(H::local(300.0,60.0),4.2);
        let copy=H::local(80.0,if detail{212.0}else{70.0});
        h.click(copy);h.hover(copy,0.35);
        let confirmation=|h:&H|h.shapes.iter().find_map(|shape|match &shape.shape {
            egui::Shape::Text(text) if text.galley.text()=="验证码已复制"=>Some(text.visual_bounding_rect()),_=>None,
        });
        let bounds=confirmation(&h).expect("复制后应显示确认提示");
        assert!(bounds.top()>PH+4.0,"确认提示应在岛下方：{bounds:?}");
        assert!(h.region.contains_rect(bounds),"原生窗口区域应包含提示，避免被裁掉");
        assert!(!h.hit.intersects(bounds),"确认提示不应拦截鼠标或维持岛的展开");
        h.hover(Pos2::new(600.0,180.0),0.8);
        assert!(h.app.progress()<0.02);
        assert!(confirmation(&h).is_some(),"岛收起后确认提示仍应显示到正常结束");
        h.hover(Pos2::new(600.0,180.0),crate::app::TOAST_SECS as f64);
        assert!(confirmation(&h).is_none());
        assert!(h.region.bottom()<100.0,"提示结束后应释放额外窗口区域");
    }
}

#[test]
fn mail_microsoft_settings_only_explains_unsupported_access(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.open_mail_settings();h.ctx.set_embed_viewports(false);
    h.app.mail.accounts.clear();h.app.mail.form.provider=crate::mail::Provider::Microsoft;h.app.mail.form.open=true;
    let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();
    egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
        let id=viewport.ids.this;
        let raw=egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(690.0,1300.0))),viewports:std::iter::once((id,egui::ViewportInfo::default())).collect(),..Default::default()};
        *capture.lock().unwrap()=Some(ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui)));
    });
    for _ in 0..3{let _=h.ctx.run_ui(Default::default(), |ui| h.app.settings_ui(ui.ctx(),false));}
    let child=output.lock().unwrap().take().unwrap();
    let texts=child.shapes.iter().filter_map(|s|match &s.shape{egui::Shape::Text(t)=>Some(t.galley.text()),_=>None}).collect::<Vec<_>>();
    assert!(texts.iter().any(|t|t.contains("OAuth")&&t.contains("暂不支持")),"应明确说明微软邮箱的支持状态");
    for absent in ["使用 Microsoft 登录","可留空，在浏览器选择账号","输入邮箱授权码","测试连接","保存并开始监控","应用 ID"]{
        assert!(!texts.iter().any(|t|t.contains(absent)),"暂不支持时不应出现误导入口：{absent}");
    }
    assert!(h.app.mail.accounts.is_empty());
    assert!(!h.app.pending.iter().any(|cmd|matches!(cmd,crate::app::Cmd::MailTest(..)|crate::app::Cmd::OpenUrl(_))));
}

#[test]
#[ignore="按需导出微软邮箱暂不支持提示的实际画面"]
fn mail_microsoft_settings_gallery(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_MAIL_GALLERY_DIR").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    for custom in [false,true]{
        let mut h=H::new();h.app.open_mail_settings();h.ctx.set_embed_viewports(false);
        h.app.mail.accounts.clear();
        h.app.mail.form.provider=if custom{crate::mail::Provider::Custom}else{crate::mail::Provider::Microsoft};
        h.app.mail.form.email="student@example.edu".into();h.app.mail.form.custom.host="outlook.office365.com".into();
        let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();
        egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
            let id=viewport.ids.this;let raw=egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(690.0,1300.0))),
                viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(1.5),..Default::default()})).collect(),..Default::default()};
            *capture.lock().unwrap()=Some(ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui)));
        });
        let mut raster=crate::preview_raster::Raster::new(1035,1950);
        for frame in 0..4{
            let root=h.ctx.run_ui(Default::default(), |ui| h.app.settings_ui(ui.ctx(),false));raster.update_textures(&root.textures_delta);
            let child=output.lock().unwrap().take().unwrap();raster.update_textures(&child.textures_delta);
            if frame==3{
                raster.buf.fill([0.08,0.08,0.09,1.0]);raster.draw(&h.ctx.tessellate(child.shapes,child.pixels_per_point),child.pixels_per_point);
                let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);image::save_buffer(dest.join(if custom{"microsoft-custom-unsupported.png"}else{"microsoft-unsupported.png"}),&rgba,1035,1950,image::ColorType::Rgba8).unwrap();
            }raster.free_textures(&child.textures_delta);
        }
    }
}

#[test]
fn long_mail_lists_only_layout_the_visible_rows(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.settings.pet=false;
    h.app.mail.accounts=vec![crate::mail::Account{custom: None, email:"work@qq.com".into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true}];
    h.app.mail.recent=(0..60).map(|i|crate::mail::Item {received_unix: None, account:"work@qq.com".into(),from:format!("发件人 {i}"),subject:format!("第 {i} 封邮件标题"),time:"09:41".into(),code:None,html: String::new().into(), summary:String::new().into(),links:vec![],meeting:None,uid:i}).collect();
    h.app.show_page(5);h.hover(H::local(300.0,60.0),1.0);
    let count=h.ctx.fonts(|fonts|fonts.num_galleys_in_cache());
    assert!(count<100,"60 封邮件不应全部排版，当前缓存了 {count} 个文字布局");
    for _ in 0..15{h.wheel(-40.0);h.hover(H::local(300.0,60.0),0.1);}
    assert_eq!(h.app.page,5,"列表虚拟化后仍应在邮箱页滚动");
}

#[test]
fn mail_report_open_settings_matrix() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.ctx.set_embed_viewports(false);
    for scale in [1.0,1.25,1.5,2.0] {
        for size in [egui::vec2(600.0,450.0),egui::vec2(690.0,560.0)] {
            egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
                let id=viewport.ids.this;
                let raw=egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,size)),viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(scale),..Default::default()})).collect(),..Default::default()};
                let _=ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui));
            });
            for count in [0,1,6] {
                h.app.mail.accounts=crate::mail::Provider::ALL.into_iter().take(count).enumerate().map(|(i,provider)|crate::mail::Account {custom: None, email:format!("probe{i}@example.invalid"),provider,use_windows_proxy:false,enabled:false}).collect();
                for provider in crate::mail::Provider::ALL {
                    h.app.mail.form.provider=provider;h.app.open_mail_settings();
                    for _ in 0..3 {let _=h.ctx.run_ui(Default::default(), |ui| h.app.settings_ui(ui.ctx(),false));}
                    assert!(h.app.settings_open);assert_eq!(h.app.settings_tab,7);
                    h.app.settings_open=false;let _=h.ctx.run_ui(Default::default(), |ui| h.app.settings_ui(ui.ctx(),false));
                }
            }
        }
    }
}

#[test]
fn hidden_mail_masks_every_display_field_and_reveal_is_temporary(){
 let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
 let i=crate::mail::Item{received_unix:None,account:"a@example.com".into(),from:"123456".into(),subject:"验证码 123456".into(),time:"09:41".into(),code:Some("123456".into()),html:"<h1>验证码</h1><p><strong>123456</strong></p>".into(), summary:"验证码 1 2 3-4 5 6".into(),links:vec![],meeting:None,uid:42};
 h.app.mail.privacy.observe(&i,true,0.0,100);h.app.t=61.0;
 let shown=h.app.display_mail(&i);assert!(shown.code.is_none());for text in [shown.from.as_str(),shown.subject.as_str(),shown.summary.as_ref()]{assert!(!text.contains('1'));}
 assert!(shown.html.is_empty(),"隐藏验证码时 HTML 原文也必须隐藏");
 assert!(!h.app.mail_body_lines(&shown).iter().any(|line|line.text.contains("123456")));
 h.app.reveal_mail_code(&i);let revealed=h.app.display_mail(&i);assert!(revealed.code.is_some());
 assert_eq!(revealed.html,i.html);assert!(h.app.mail_body_lines(&revealed).iter().any(|line|line.text.contains("123456")));
 h.app.t+=15.0;let hidden=h.app.display_mail(&i);assert!(hidden.code.is_none()&&hidden.html.is_empty());
}
