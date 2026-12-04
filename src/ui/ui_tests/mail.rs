//! mail 相关 UI 测试。
use super::*;

#[test]
fn local_calendar_editor_makes_storage_scope_visible_with_connected_accounts() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let cfg=crate::calendar::Config{provider:crate::calendar::Provider::Feishu,username:"test".into(),href:None,server:None};
    crate::calendar::save_config(&cfg).unwrap();h.app.calendar=crate::app::CalendarState::load();
    let remote=crate::mail::Meeting{all_day:false,title:"飞书会议".into(),start:chrono::Local::now().timestamp()+3600,end:None,at:String::new(),uid:"remote-event".into()};
    h.app.calendar.events.push(remote.clone());
    h.app.open_calendar(None);h.hover(H::local(300.0,40.0),1.0);
    h.click(H::local(124.0,18.0));h.hover(H::local(300.0,40.0),0.3);
    assert!(h.app.calendar.draft.is_some());
    let visible=|h:&H,text:&str|h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(t) if t.galley.text()==text));
    assert!(visible(&h,"仅保存在本机"));assert!(visible(&h,"保存到本机"));
    h.click(H::local(334.0,199.0));h.frame(vec![]);
    assert!(!h.app.calendar.draft.as_ref().unwrap().error.is_empty());
    assert!(visible(&h,"仅保存在本机"),"填写错误时仍需说明保存范围");
    h.app.calendar.draft.as_mut().unwrap().title="自己的安排".into();
    h.click(H::local(334.0,199.0));h.frame(vec![]);
    assert!(h.app.calendar.draft.is_none());assert_eq!(h.app.calendar.local.len(),1);
    assert_eq!(crate::local_calendar::load().unwrap()[0].event.title,"自己的安排");
    assert_eq!(h.app.calendar.events.len(),1);assert_eq!(h.app.calendar.events[0].uid,remote.uid);
    assert_eq!(crate::calendar::load_config().unwrap(),cfg);
    let uid=h.app.calendar.local[0].event.uid.clone();h.app.open_calendar_editor(Some(&uid));h.frame(vec![]);
    assert!(visible(&h,"仅保存在本机"));assert!(visible(&h,"保存到本机"));
}

#[test]
fn local_calendar_can_create_edit_reload_and_remind_without_accounts() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.open_calendar(None);h.app.open_calendar_editor(None);
    assert!(h.app.is_editing());
    h.app.save_calendar_editor();assert!(h.app.calendar.local.is_empty());
    assert!(!h.app.calendar.draft.as_ref().unwrap().error.is_empty());
    let start=chrono::Local::now()+chrono::Duration::minutes(5);
    let end=start+chrono::Duration::hours(1);
    let draft=h.app.calendar.draft.as_mut().unwrap();draft.title="自己的安排".into();
    draft.start_date=start.format("%Y-%m-%d").to_string();draft.start_time=start.format("%H:%M").to_string();
    draft.end_date=end.format("%Y-%m-%d").to_string();draft.end_time=end.format("%H:%M").to_string();
    h.app.save_calendar_editor();
    assert!(h.app.calendar.draft.is_none());assert_eq!(h.app.calendar.local.len(),1);
    let uid=h.app.calendar.local[0].event.uid.clone();
    assert_eq!(crate::local_calendar::load().unwrap()[0].event.title,"自己的安排");
    let entries=h.app.calendar_entries(start.date_naive());assert_eq!(entries.len(),1);assert!(matches!(entries[0].sources.as_slice(),[crate::calendar_ui::Source::Local]));
    h.frame(vec![]);
    assert!(h.app.history.iter().any(|alert|alert.meeting.as_ref().is_some_and(|(event,source)|event.uid==uid && source=="本机日程")));
    h.app.open_calendar_editor(Some(&uid));h.app.calendar.draft.as_mut().unwrap().title="改后的安排".into();h.app.save_calendar_editor();
    let saved=crate::local_calendar::load().unwrap();assert_eq!(saved.len(),1);assert_eq!(saved[0].event.uid,uid);assert_eq!(saved[0].event.title,"改后的安排");
    h.app.open_calendar_editor(Some(&uid));h.hover(H::local(300.0,40.0),1.0);
    h.click(H::local(84.0,199.0));assert_eq!(h.app.calendar.local.len(),1,"删除先确认");
    h.click(H::local(84.0,199.0));assert!(h.app.calendar.local.is_empty());assert!(crate::local_calendar::load().unwrap().is_empty());
}

#[test]
fn quality_late_calendar_response_does_not_restore_disconnected_account() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let config=crate::calendar::Config{provider:crate::calendar::Provider::Feishu,username:"old".into(),href:None,server:None};
    h.app.forget_calendar();
    h.app.calendar_event(crate::calendar::Event::Synced{config:config.clone(),events:vec![],at:"12:00".into()});
    assert!(!h.app.calendar.connected && h.app.calendar.last_sync.is_empty());
    h.app.calendar.config=Some(crate::calendar::Config{username:"new".into(),..config.clone()});
    h.app.calendar.connected=true;
    h.app.calendar_event(crate::calendar::Event::Failed{config,message:"旧连接失败".into()});
    assert!(h.app.calendar.connected && h.app.calendar.error.is_empty());
}

#[test]
fn quality_removed_mail_accounts_ignore_in_flight_results() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.mail_event(crate::mail::Event::Status{account:"removed@example.com".into(),status:crate::mail::Status::Ready});
    h.app.mail_event(crate::mail::Event::Mail{item:crate::mail::Item {received_unix: None, account:"removed@example.com".into(),from:"发件人".into(),subject:"延迟邮件".into(),time:String::new(),code:None,html: String::new().into(), summary:String::new().into(),links:vec![],meeting:None,uid:1},new:true});
    assert!(h.app.mail.status.is_empty() && h.app.mail.recent.is_empty());
    assert!(h.app.bell.until<=h.t);
}

#[test]
fn kiro_connection_save_failure_keeps_the_original_account_and_cache(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.app.settings_open=true;h.app.quota.connect_open=true;
    let snapshot=kiro_snapshot(900.0,1000.0);let owner=snapshot.kiro.as_ref().unwrap().owner.clone();
    let account=crate::quota::Account{id:"kiro".into(),provider:crate::quota::Provider::Kiro,alias:"工作".into(),source:"old.json".into(),slot:Some(owner),enabled:true,pinned:true};
    h.app.quota.config.accounts.push(account.clone());h.app.quota.rows.insert(account.id.clone(),Ok(snapshot.clone()));let saved=h.app.quota.config.clone();
    let(connect,tx)=crate::quota::kiro::Connect::pending(Some(account));h.app.quota.kiro_connecting=Some(connect);
    tx.send(Ok(crate::quota::kiro::Connected{source:"new.json".into(),label:"新备注".into(),snapshot})).unwrap();
    let original=std::env::var_os("DAOZAI_DATA_DIR").unwrap();std::fs::create_dir_all(&original).unwrap();let blocked=std::path::PathBuf::from(&original).join("kiro-blocked");std::fs::write(&blocked,"blocked").unwrap();std::env::set_var("DAOZAI_DATA_DIR",&blocked);
    h.app.quota_tick();std::env::set_var("DAOZAI_DATA_DIR",original);
    assert_eq!(h.app.quota.config,saved);assert!(h.app.quota.note.contains("配置目录"));assert_eq!(h.app.quota.rows["kiro"].as_ref().unwrap().windows[0].amount.as_ref().unwrap().remaining,900.0);
}

#[test]
fn quota_accounts_switch_independently_and_hide_with_the_page() {
    use crate::quota::{Account,Provider};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    for id in ["personal","work"] {h.app.quota.config.accounts.push(Account{id:id.into(),provider:Provider::Codex,alias:id.into(),source:format!("{id}.json").into(),slot:None,enabled:true,pinned:true});}
    h.app.quota.config.selected="personal".into();
    h.app.quota_event(crate::quota::Event{id:"personal".into(),result:crate::quota::parse(Provider::Codex,&serde_json::json!({"rate_limit":{"secondary_window":{"used_percent":20,"limit_window_seconds":604800}}}))});
    h.app.quota_event(crate::quota::Event{id:"work".into(),result:Err("登录已失效".into())});
    assert_eq!(h.app.quota.rows["personal"].as_ref().unwrap().windows[0].remaining,80.0);
    assert!(h.app.quota.rows["work"].is_err());assert_eq!(h.app.quota_bar_indices().len(),2);
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);h.app.show_page(6);h.hover(H::local(300.0,60.0),0.7);
    h.click(H::local(202.0,39.0));assert_eq!(h.app.quota.config.selected,"work");
    assert_eq!(crate::quota::Config::load().selected,"work");
    h.app.set_page_visible(6,false);assert!(h.app.quota_bar_indices().is_empty());assert_ne!(h.app.page,6);
    h.app.quota.config.accounts.retain(|a|a.id!="work");h.app.quota_event(crate::quota::Event{id:"work".into(),result:Ok(Default::default())});
    assert!(h.app.quota.rows["work"].is_err(),"移除账号后不得接收晚到的额度数据");
}

#[test]
fn alphabetic_mail_codes_reach_the_card_without_changing_case() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for (kind,value) in ["text/plain","text/html"].into_iter().flat_map(|kind|["AbCdEf","WWWWWWWW"].map(|value|(kind,value))) {
        let mut h=H::new();
        h.app.mail.accounts=vec![crate::mail::Account{custom:None,email:"test@qq.com".into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true}];
        let body=if kind=="text/html"{format!("<p>Your verification code:</p><p><b>{value}</b></p>")}else{format!("Your verification code:\n{value}")};
        let raw=format!("From: Example <security@example.invalid>\r\nSubject: Your verification code\r\nContent-Type: {kind}; charset=utf-8\r\n\r\n{body}");
        let parsed=crate::mail::parse_message(raw.as_bytes());
        let code=crate::mail::code_of(&parsed);
        assert_eq!(code.as_deref(),Some(value));
        h.app.mail_event(crate::mail::Event::Mail{new:true,item:crate::mail::Item{html:String::new().into(),received_unix:None,account:"test@qq.com".into(),from:"Example".into(),subject:parsed.subject.clone(),time:"09:41".into(),code,summary:crate::mail::body_of(&parsed).into(),links:vec![],meeting:None,uid:43}});
        h.app.show_page(5);h.hover(H::local(300.0,70.0),1.0);
        let text=h.shapes.iter().find_map(|s|match &s.shape {egui::Shape::Text(t) if t.galley.text()==value=>Some(t),_=>None}).expect("字母验证码应出现在大卡上");
        assert!(text.galley.size().x<=120.5,"最长字母码不能挤入邮件列表：{}",text.galley.size().x);
        if value=="AbCdEf"{assert!(text.galley.job.sections.iter().any(|s|s.format.font_id.size>=23.0));}
        h.cmds.clear();h.click(H::local(60.0,70.0));
        assert!(h.cmds.iter().any(|c|matches!(c,crate::app::Cmd::CopyOtp(copied) if copied==value)));
        h.t+=61.0;h.frame(vec![]);
        assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==value)));
    }
}

#[test]
fn regression_microsoft_traditional_mail_creates_code_card() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for kind in ["text/plain","text/html"] {
        let mut h=H::new();
        h.app.mail.accounts=vec![crate::mail::Account{custom:None,email:"test@qq.com".into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true}];
        let body="我們收到您要申請一次性驗證碼來與 Microsoft 帳戶搭配使用。\n您的一次性驗證碼為：431872\n僅在官方網站或應用程式上輸入此代碼。不要與任何人分享。";
        let body=if kind=="text/html" {format!("<p>{}</p>",body.replace('\n',"</p><p>"))}else{body.into()};
        let raw=format!("From: Microsoft <account-security@example.invalid>\r\nSubject: 您的一次性驗證碼\r\nMIME-Version: 1.0\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n{body}");
        let parsed=crate::mail::parse_message(raw.as_bytes());
        let code=crate::mail::code_of(&parsed);
        assert_eq!(code.as_deref(),Some("431872"),"{kind} 邮件应提取出验证码");
        h.app.mail_event(crate::mail::Event::Mail{new:true,item:crate::mail::Item{html:String::new().into(),received_unix:None,account:"test@qq.com".into(),from:parsed.from.clone(),subject:parsed.subject.clone(),time:"08:59".into(),code,summary:crate::mail::body_of(&parsed).into(),links:vec![],meeting:None,uid:42}});
        h.app.show_page(5);h.hover(H::local(300.0,70.0),1.0);
        assert!(h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(t) if t.galley.text()=="431872"&&t.galley.job.sections.iter().any(|s|s.format.font_id.size>=23.0))),"新收到的繁体验证码应出现在大卡里");
        h.cmds.clear();h.click(H::local(60.0,70.0));
        assert!(h.cmds.iter().any(|cmd|matches!(cmd,crate::app::Cmd::CopyOtp(value) if value=="431872")),"大卡应支持点击复制");
        h.t+=61.0;h.frame(vec![]);
        assert!(!h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(t) if t.galley.text()=="431872")),"繁体验证码同样应按隐私设置自动隐藏");
    }
}

#[test]
fn mail_page_shows_code_and_copies_on_click() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    h.app.mail.accounts = vec![crate::mail::Account{
        custom: None, email: "a@qq.com".into(),
        provider: crate::mail::Provider::Qq,
        use_windows_proxy:false,enabled: true,
    }];
    h.app.mail_event(crate::mail::Event::Mail {
        item: crate::mail::Item {
            received_unix: None, account: "a@qq.com".into(),
            from: "GitHub".into(),
            subject: "verify".into(),
            time: "09:41".into(),
            code: Some("482913".into()),
            html: String::new().into(), summary: "Enter 482913 to finish signing in.".into(),
            links: vec![],
            meeting: None,
            uid: 42,
        },
        new: true,
    });
    assert!(h.app.bell.until > 0.0, "新邮件应点亮铃铛");
    assert!(h.app.alerts.iter().any(|a|a.title=="新邮件"&&a.page==5),"新邮件应进入通知队列，不能只有收起时才可见的铃铛");
    h.app.show_page(5);
    h.hover(Pos2::new(WIN_W / 2.0, 12.0), 0.6);
    h.hover(H::local(300.0, 60.0), 0.4);
    h.click(H::local(60.0, 70.0));
    assert!(
        h.cmds.iter().any(|c| matches!(c, crate::app::Cmd::CopyOtp(t) if t == "482913")),
        "点验证码应复制: {:?}",
        h.cmds
    );
}

#[test]
fn mail_page_with_verification_code_keeps_filter_controls_from_overlapping(){
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    h.app.mail.accounts = vec![crate::mail::Account{
        custom: None, email: "a@qq.com".into(),
        provider: crate::mail::Provider::Qq,
        use_windows_proxy:false,enabled: true,
    }];
    h.app.mail_event(crate::mail::Event::Mail {
        item: crate::mail::Item {
            received_unix: None, account: "a@qq.com".into(),
            from: "GitHub".into(), subject: "verify".into(), time: "09:41".into(),
            code: Some("482913".into()), html: String::new().into(),
            summary: "Enter 482913 to finish signing in.".into(), links: vec![], meeting: None, uid: 42,
        }, new: true,
    });
    h.app.show_page(5);
    h.hover(H::local(300.0,60.0),0.6);
    // 验证码大卡出现后邮件列表右移，顶部三个过滤控件不能叠在一起。
    assert!(h.app.mail_list_bounds().left()>100.0,"测试前提：验证码大卡应让邮件列表右移");
    for _ in 0..3 { h.frame(vec![]); }
    let band=|h:&H,texts:&[&str]|->Option<(f32,f32)>{
        let mut min=f32::INFINITY; let mut max=f32::NEG_INFINITY; let mut found=false;
        for s in &h.shapes {
            if let egui::Shape::Text(t)=&s.shape {
                if texts.iter().any(|x|t.galley.text().starts_with(x)) {
                    min=min.min(t.visual_bounding_rect().left());
                    max=max.max(t.visual_bounding_rect().right()); found=true;
                }
            }
        }
        found.then_some((min,max))
    };
    let all=band(&h,&["全部 "]).expect("「全部 N」tab 应绘制");
    let acct=band(&h,&["账号"]).expect("账号筛选 chip 应绘制");
    let read=band(&h,&["已读"]).expect("「已读」按钮应绘制");
    assert!(all.1<=acct.0,"「全部 N」tab 与账号 chip 不能重叠：{all:?} vs {acct:?}");
    assert!(acct.1<=read.0,"账号 chip 与「已读」不能重叠：{acct:?} vs {read:?}");
}

#[test]
fn mail_code_banner_copies_and_restores_the_avoidance_strip() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = mail_code_banner_harness();
    let page = h.app.page;
    h.browser_at_top = Some(false);
    h.frame(vec![]);

    // 邮件先到达应用，再由当前帧确认浏览器已经进入避让。
    let item = mail_code_banner_item(42);
    h.app.mail_event(crate::mail::Event::Mail { item: item.clone(), new: true });
    h.browser_at_top = Some(true);
    for _ in 0..45 { h.frame(vec![]); }
    assert!(h.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text)
        if text.galley.text() == "482731" && text.fallback_color == crate::theme::GREEN
        && text.galley.job.sections[0].format.font_id.size >= 23.0)));
    assert!((h.hit.width() - 270.0).abs() < 1.0 && (h.hit.height() - 60.0).abs() < 1.0);
    assert!(h.app.history.iter().any(|alert| alert.title == "新邮件"));
    assert!(h.app.history.iter().all(|alert| !alert.body.contains("482731")));
    assert!(h.app.alerts.iter().all(|alert| !alert.body.contains("482731")));

    h.click_text("复制");
    assert!(h.cmds.iter().any(|cmd| matches!(cmd, crate::app::Cmd::Copy(value) if value == "482731")));
    h.frame(vec![]);
    assert!(!mail_code_banner_visible(&h));
    h.t += 5.0; // 本地定制：验证码铃铛按 otp_seconds 保持，先让它过期
    for _ in 0..45 { h.frame(vec![]); }
    assert!(h.hit.height() < 10.0, "点击复制后应恢复细线的点击范围");
    assert!(!h.app.open && h.app.page == page, "通知不能展开或切换主岛");

    h.app.mail_event(crate::mail::Event::Mail { item, new: true });
    h.frame(vec![]);
    assert!(!mail_code_banner_visible(&h), "同一邮箱的同一封邮件只弹一次大卡");
    assert!(!h.app.alerts.iter().chain(h.app.notice.iter()).any(|alert|
        matches!(&alert.source, crate::extras::AlertSource::MailCode(_, _))));
}

#[test]
fn mail_code_banner_dismisses_on_fullscreen_lock_departure_or_timeout() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for ending in ["全屏", "锁屏", "退出避让", "超时"] {
        let mut h = mail_code_banner_harness();
        h.app.mail_event(crate::mail::Event::Mail { item: mail_code_banner_item(42), new: true });
        for _ in 0..45 { h.frame(vec![]); }
        assert!(mail_code_banner_visible(&h));
        match ending {
            "全屏" => h.fullscreen = true,
            "锁屏" => h.screen_locked = true,
            "退出避让" => h.browser_at_top = Some(false),
            _ => h.t += 8.0,
        }
        h.frame(vec![]);
        assert!(!mail_code_banner_visible(&h), "{ending}后应立即撤下验证码");

        h.fullscreen = false;
        h.screen_locked = false;
        h.browser_at_top = Some(true);
        h.t += 5.0; // 本地定制：验证码铃铛按 otp_seconds 保持，先让它过期
        for _ in 0..90 { h.frame(vec![]); }
        assert!(!mail_code_banner_visible(&h), "{ending}后恢复避让时不补弹");
        assert!(h.hit.height() < 10.0);
    }
}

#[test]
fn mail_code_banner_respects_opt_in_and_mail_privacy() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    assert!(!crate::model::Settings::default().mail_code_popup);
    for case in ["未开启", "手动极简", "验证码已隐藏", "普通邮件", "关闭全部提醒"] {
        let mut h = mail_code_banner_harness();
        let mut item = mail_code_banner_item(42);
        match case {
            "未开启" => h.app.settings.mail_code_popup = false,
            "手动极简" => {
                h.browser_at_top = Some(false);
                h.app.settings.minimal = true;
            }
            "验证码已隐藏" => item.received_unix = Some(1),
            "普通邮件" => {
                item.code = None;
                item.from = "账号中心".into();
                item.subject = "登录动态".into();
                item.summary = "".into();
            }
            _ => h.app.settings.notifications = false,
        }
        h.app.mail_event(crate::mail::Event::Mail { item, new: true });
        for _ in 0..45 { h.frame(vec![]); }
        assert!(!mail_code_banner_visible(&h), "{case}时不显示明文");
        assert_eq!(h.app.notice.as_ref().is_some_and(|alert| alert.title == "新邮件"),
            case != "关闭全部提醒", "{case}");
        assert!(h.app.history.iter().all(|alert| !alert.body.contains("482731")));
    }
}

#[test]
fn mail_code_only_notifications_filter_new_mail_across_accounts() {
    use crate::mail::{Account, Event, Item, Provider};
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    let addresses = ["work@example.com", "home@example.com"];
    h.app.mail.accounts = addresses.iter().map(|&email| Account {
        email: email.into(), provider: Provider::Qq, enabled: true, custom: None,
        use_windows_proxy: false,
    }).collect();
    assert!(!h.app.settings.mail_code_only_notifications);
    h.app.settings.mail_code = false;
    for (index, (only_codes, account, subject, new, should_alert)) in [
        (false, addresses[0], "订阅周报", true, true),
        (true, addresses[0], "春招岗位更新", true, false),
        (true, addresses[1], "电子账单", true, false),
        (true, addresses[1], "登录验证码 482913", true, true),
        (true, addresses[0], "登录验证码 654321", false, false),
    ].into_iter().enumerate() {
        h.app.settings.mail_code_only_notifications = only_codes;
        let raw = format!("Subject: {subject}\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n");
        let parsed = crate::mail::parse_message(raw.as_bytes());
        let item = Item {
            account: account.into(), subject: parsed.subject.clone(), code: crate::mail::code_of(&parsed),
            uid: index as u32 + 1, from: "测试".into(), time: "09:41".into(), received_unix: None,
            html: String::new().into(), summary: String::new().into(), links: vec![], meeting: None,
        };
        let alerts = h.app.alerts.len();
        let bell_until = h.app.bell.until;
        h.app.t += 10.0;
        h.app.mail_event(Event::Mail { item, new });
        assert_eq!(h.app.mail.recent.len(), index + 1);
        assert_eq!(h.app.mail.recent[0].subject, subject);
        assert_eq!(h.app.alerts.len() - alerts, usize::from(should_alert), "{subject}");
        assert_eq!(h.app.bell.until > bell_until, should_alert, "{subject}");
    }
    h.app.settings.save();
    assert!(crate::model::Settings::load().mail_code_only_notifications);
}

#[test]
fn mail_row_opens_summary_and_back_returns() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    h.app.mail.accounts = vec![crate::mail::Account{
        custom: None, email: "a@qq.com".into(),
        provider: crate::mail::Provider::Qq,
        use_windows_proxy:false,enabled: true,
    }];
    h.app.mail_event(crate::mail::Event::Mail {
        item: crate::mail::Item {
            received_unix: None, account: "a@qq.com".into(),
            from: "GitHub".into(),
            subject: "verify".into(),
            time: "09:41".into(),
            code: Some("482913".into()),
            html: String::new().into(), summary: "Enter 482913 to finish signing in.".into(),
            links: vec![],
            meeting: None,
            uid: 42,
        },
        new: true,
    });
    h.app.show_page(5);
    h.hover(Pos2::new(WIN_W / 2.0, 12.0), 0.6);
    h.hover(H::local(300.0, 62.0), 0.4);
    h.click(H::local(300.0, 62.0));
    assert_eq!(h.app.mail.open_uid, Some(("a@qq.com".to_string(), 42)), "点邮件行应展开摘要");
    h.hover(H::local(350.0, 48.0), 0.4);
    h.click(H::local(350.0, 48.0));
    assert_eq!(h.app.mail.open_uid, None, "点返回应回到列表");
}

#[test]
fn calendar_notice_opens_the_calendar_instead_of_mail() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    assert!(h.app.settings.calendar_auto_sync);
    h.app.settings.calendar_auto_sync=false;
    h.app.settings.save();
    assert!(!crate::model::Settings::load().calendar_auto_sync,"自动同步选择应持久保存");
    let start=chrono::Local::now().timestamp()+600;
    h.app.calendar.config=Some(crate::calendar::Config{provider:crate::calendar::Provider::Feishu,username:"demo".into(),href:None,server:None});
    h.app.calendar_event(crate::calendar::Event::Synced{config:h.app.calendar.config.clone().unwrap(),events:vec![crate::mail::Meeting{ all_day:false, end:None,title:"产品评审".into(),start,at:"10-31 15:00".into(),uid:"calendar-review".into()}],at:"10-31 14:50".into()});
    for _ in 0..60 {h.frame(vec![]);}
    h.click_notice_badge();
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="查看")),"会议提醒按钮使用「查看」");
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="产品评审")),"会议名称应独立显示");
    h.click_text("查看");
    assert!(!h.app.settings_open,"会议提醒不应打开设置页");
    assert_eq!(h.app.page,7,"查看会议必须展开岛上的日程页");
    assert!(h.app.open);
    let date=chrono::DateTime::from_timestamp(start,0).unwrap().with_timezone(&chrono::Local).date_naive();
    assert_eq!(h.app.calendar.view.day,date);
    assert_eq!(h.app.calendar.view.focus.as_deref(),Some(crate::calendar::dedupe_key(&h.app.calendar.events[0])).as_deref());
    assert_ne!(h.app.page,5);
}

#[test]
fn mail_meeting_notice_opens_its_calendar_day() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.mail.recent.push(crate::mail::Item {received_unix: None, account:"demo@example.com".into(),from:"项目组".into(),subject:"会议邀请".into(),html: String::new().into(), summary:String::new().into(),links:vec![],code:None,time:"14:50".into(),uid:9,
        meeting:Some(crate::mail::Meeting{ all_day:false, end:None,title:"产品评审".into(),start:chrono::Local::now().timestamp()+600,at:"10-31 15:00".into(),uid:"mail-review".into()})});
    for _ in 0..60 {h.frame(vec![]);}
    h.click_text("查看");
    assert_eq!(h.app.page,7);
    assert!(h.app.open);
    assert_ne!(h.app.page,5);
    let entries=h.app.calendar_entries(h.app.calendar.view.day);
    assert_eq!(entries.len(),1);
    assert!(matches!(entries[0].sources[0],crate::calendar_ui::Source::Mail("demo@example.com")));
    assert!(!h.app.settings_open);
}

#[test]
fn calendar_reminder_fires_once_and_dedupes_with_mail() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    h.app.mail.accounts=vec![crate::mail::Account{custom: None, email:"a@qq.com".into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true}];
    h.app.calendar.config=Some(crate::calendar::Config{provider:crate::calendar::Provider::Feishu,username:"demo".into(),href:None,server:None});
    h.app.settings.calendar_prompt = false;
    let start = chrono::Local::now().timestamp() + 600;
    let at = "10-30 10:00".to_string();
    let meeting = |title: &str| crate::mail::Meeting { all_day:false, end:None, title: title.into(), start, at: at.clone(), uid: "evt-shared-1".into() };
    // 邮件里先来一份，日历再来同一个 UID + DTSTART：只弹一次。
    h.app.mail_event(crate::mail::Event::Mail {
        item: crate::mail::Item {
            received_unix: None, account: "a@qq.com".into(),
            from: "腾讯企业邮".into(),
            subject: "周会".into(),
            time: "09:41".into(),
            code: None,
            html: String::new().into(), summary: String::new().into(),
            links: vec![],
            meeting: Some(meeting("周会")),
            uid: 7,
        },
        new: true,
    });
    h.app.calendar_event(crate::calendar::Event::Synced {
        config:h.app.calendar.config.clone().unwrap(),
        events: vec![meeting("周会（飞书）")],
        at: "10-30 09:00".into(),
    });
    h.frame(vec![]);
    h.frame(vec![]);
    let hits = h.app.history.iter().filter(|a| a.title == "会议提醒").count();
    assert_eq!(hits, 1, "同一场会只提醒一次");
    assert_eq!(h.app.history.iter().find(|a|a.title=="会议提醒").unwrap().page,7,"会议提醒应指向岛内日程页");
    // 再同步一次、再过几帧，也不重复。
    h.app.calendar_event(crate::calendar::Event::Synced { config:h.app.calendar.config.clone().unwrap(),events: vec![meeting("周会（飞书）")], at: "10-30 09:05".into() });
    h.frame(vec![]);
    assert_eq!(h.app.history.iter().filter(|a| a.title == "会议提醒").count(), 1);
}

#[test]
fn page_resize_mail_quota_wheel_keeps_clock_and_titles_anchored() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.island_size=105;
    h.app.settings.clock_12h=false;
    h.app.settings.clock_seconds=false;
    h.app.settings.clock_period=0;
    h.app.settings.show_battery=false;
    h.app.settings.visible_pages.fill(true);
    h.app.show_page(5);
    h.hover(H::local(210.0,18.0),1.0);
    let baseline=|h:&H,label:&str|h.shapes.iter().find_map(|shape|match &shape.shape{
        egui::Shape::Text(t) if t.galley.text()==label && t.pos.y<30.0=>{
            let glyph=t.galley.rows.first()?.glyphs.first()?;
            Some(t.pos+Vec2::new(0.0,glyph.pos.y))
        },
        _=>None,
    });
    let clock=baseline(&h,"09:41").unwrap();
    let title=baseline(&h,"邮箱").unwrap();
    for (delta,page,label) in [(-40.0,6,"AI"),(40.0,5,"邮箱")] {
        h.wheel(delta);
        assert_eq!(h.app.page,page);
        for _ in 0..40 {
            let position=baseline(&h,"09:41").expect("切页时钟应逐帧可见");
            assert!(position.distance(clock)<0.1,"时钟从 {clock:?} 移到了 {position:?}");
            for name in ["邮箱","AI"] {
                if let Some(position)=baseline(&h,name) {
                    assert!(position.distance(title)<0.1,"标题 {name} 从 {title:?} 移到了 {position:?}");
                }
            }
            h.frame(vec![]);
        }
        assert!(baseline(&h,label).is_some());
    }
}

#[test]
fn low_power_notice_dismisses_without_opening_the_mail_page() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.frame(vec![]);h.app.alert("电量偏低","剩余 18% · 请连接电源",5,false);
    for _ in 0..60{h.frame(vec![]);}
    h.click_text("知道了");
    assert!(h.app.notice.is_none());
    assert_eq!(h.app.page,0,"低电量提示只需确认关闭");
}

#[test]
fn mail_details_show_the_receiving_account_when_two_accounts_share_a_uid() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.mail.accounts=vec![crate::mail::Account{custom: None, email:"first@qq.com".into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true},crate::mail::Account{custom: None, email:"work@icloud.com".into(),provider:crate::mail::Provider::ICloud,use_windows_proxy:false,enabled:true}];
    h.app.mail.recent=["first@qq.com","work@icloud.com"].into_iter().map(|account|crate::mail::Item {received_unix: None, account:account.into(),from:"产品团队".into(),subject:"评审安排".into(),time:"09:41".into(),code:None,html: String::new().into(), summary:"请查看会议安排。".into(),links:vec![],meeting:None,uid:42}).collect();
    h.app.show_page(5);h.hover(H::local(300.0,60.0),1.0);
    for (row,account) in ["first@qq.com","work@icloud.com"].into_iter().enumerate(){
        h.hover(H::local(280.0,64.0+row as f32*21.5),0.6);h.click(H::local(280.0,64.0+row as f32*21.5));h.hover(H::local(300.0,90.0),0.1);
        assert_eq!(h.app.mail.open_uid,Some((account.into(),42)));
        assert!(h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(text)if text.galley.text()==format!("收件邮箱：{account}"))),"详情必须明确标出这封邮件所属的收件邮箱");
        h.click(H::local(350.0,48.0));
    }
}

#[test]
fn scrolling_mail_details_keeps_the_current_message_open() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.mail.accounts=vec![crate::mail::Account{custom: None, email:"work@qq.com".into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true}];
    h.app.mail.recent=vec![crate::mail::Item {received_unix: None, account:"work@qq.com".into(),from:"产品团队".into(),subject:"项目方案".into(),time:"09:41".into(),code:None,html: String::new().into(), summary:"需要滚动阅读的邮件正文。".repeat(20).into(),links:vec![],meeting:None,uid:42}];
    h.app.mail.open_uid=Some(("work@qq.com".into(),42));h.app.show_page(5);h.hover(H::local(270.0,150.0),1.0);
    let body_clip=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text().starts_with("需要滚动阅读")=>Some(s.clip_rect),_=>None}).expect("正文应显示");
    assert!(body_clip.height()>=80.0,"详情正文应有足够阅读空间，而不是仅能容纳一行");
    h.frame(vec![egui::Event::MouseWheel{unit:egui::MouseWheelUnit::Point,delta:egui::vec2(0.0,-120.0),phase:egui::TouchPhase::Move,modifiers:Default::default(),source:egui::MouseWheelSource::Unknown}]);
    assert_eq!(h.app.page(),5,"邮件正文滚动不能切换功能页");
    assert_eq!(h.app.mail.open_uid,Some(("work@qq.com".into(),42)));
}

#[test]
fn full_mail_reader_keeps_the_entire_body_and_scrolls_independently(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let body=format!("开头：这是第一段。\n\n{}\n最后一段：全文结束", "这是一段需要阅读的完整邮件正文。\n\n".repeat(200));
    let html=body.split('\n').map(|line|format!("<p>{line}</p>")).collect::<String>();
    let item=crate::mail::Item {received_unix: None, account:"work@qq.com".into(),from:"产品团队".into(),subject:"完整方案".into(),time:"09:41".into(),code:None,html:html.into(), summary:body.clone().into(),links:vec![],meeting:None,uid:42};
    h.app.mail.accounts=vec![crate::mail::Account{custom: None, email:item.account.clone(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true}];
    h.app.mail.recent=vec![item];h.app.mail.open_uid=Some(("work@qq.com".into(),42));h.app.show_page(5);h.hover(H::local(300.0,90.0),1.0);
    h.click(H::local(293.0,48.0));assert_eq!(h.app.mail.reading.as_ref().unwrap().summary.as_ref(),body);
    h.app.mail.recent.clear();
    let render=|h:&mut H,events|{
        h.ctx.set_embed_viewports(true);h.t+=1.0/60.0;
        let out=h.ctx.run_ui(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(700.0,620.0))),time:Some(h.t),events,focused:true,..Default::default()}, |ui| h.app.mail_reader_ui(ui.ctx()));h.shapes=out.shapes;
    };
    // 正文按块渲染：视口外的块不生成文字形状，所以「末尾可见」只能滚动到底再断言。
    let text_top=|h:&H,needle:&str|h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()==needle=>Some(t.visual_bounding_rect().top()),_=>None});
    let wheel=|dy:f32|vec![egui::Event::PointerMoved(egui::pos2(350.0,300.0)),egui::Event::MouseWheel{unit:egui::MouseWheelUnit::Point,delta:egui::vec2(0.0,dy),phase:egui::TouchPhase::Move,modifiers:Default::default(),source:egui::MouseWheelSource::Unknown}];
    render(&mut h,vec![]);render(&mut h,vec![]);
    let first=text_top(&h,"开头：这是第一段。").expect("首屏应显示正文开头");
    assert!(text_top(&h,"最后一段：全文结束").is_none(),"长邮件末尾应在首屏之外");
    for _ in 0..5{render(&mut h,wheel(-400.0));}
    let moved=text_top(&h,"开头：这是第一段。");
    assert!(moved.is_none_or(|top|top<first-100.0),"阅读窗口的滚轮应向下滚动正文");
    for _ in 0..60{render(&mut h,wheel(-400.0));}
    assert!(text_top(&h,"最后一段：全文结束").is_some(),"滚动到底应能看到邮件末尾");
    assert!(h.app.mail.reading.is_some(),"新邮件列表变化不能打断已经打开的正文");
}

#[test]
#[ignore="按需导出多格式邮件正文的实际画面"]
fn mail_reader_rich_html_gallery(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_MAIL_GALLERY_DIR").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    let mut h=H::new();h.ctx.set_embed_viewports(true);
    let html=r#"<html><head><style>body{font-family:Arial}</style></head><body>
        <div style="display:none;max-height:0;overflow:hidden">&#8203;&#8203; 这是一段只为收件箱预览存在的填充文字 &#8203;</div>
        <table role="presentation" cellpadding="0" cellspacing="0" width="100%"><tr><td><img src="https://example.com/logo.png" alt="logo"> 通知中心</td><td>在浏览器中查看</td></tr></table>
        <h1>订单已确认</h1>
        <p>您好，<strong>订单 A20261107</strong> 已支付成功，我们会在 24 小时内发货。</p>
        <p><img src="https://example.com/order.png" alt="订单物流状态截图" width="600"></p>
        <h3>订单明细</h3>
        <table><tr><th>商品</th><th>数量</th><th>金额</th></tr><tr><td>机械键盘</td><td>1</td><td>¥499</td></tr><tr><td>腕托</td><td>2</td><td>¥78</td></tr></table>
        <h3>接下来会发生什么</h3>
        <ol><li>仓库拣货并出库</li><li>快递揽收后短信通知</li><li>签收后 7 天内可申请退换</li></ol>
        <ul><li>发票为电子发票，发货后发到本邮箱</li><li>如需修改地址，请在发货前回复本邮件</li></ul>
        <blockquote>注意：本邮件由系统自动发送，请勿直接回复。</blockquote>
        <hr>
        <p>感谢支持 · <a href="https://example.com/orders">查看订单详情</a></p>
    </body></html>"#;
    h.app.mail.reading=Some(crate::mail::Item{received_unix:None,account:"reader@example.com".into(),from:"通知中心".into(),
        subject:"订单 A20261107 已确认".into(),time:"11-07 09:41".into(),code:None,
        html:html.into(),
        summary:"订单已确认 您好，订单 A20261107 已支付成功，我们会在 24 小时内发货。订单明细 商品 数量 金额 机械键盘 1 ¥499 腕托 2 ¥78".into(),
        links:vec![crate::mail::Link{label:"查看订单详情".into(),url:"https://example.com/orders".into()}],meeting:None,uid:7});
    let (w,height)=(700,620);let ppp=1.5;
    let mut raster=crate::preview_raster::Raster::new((w as f32*ppp)as usize,(height as f32*ppp)as usize);
    for f in 0..=8{
        let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(w as f32,height as f32))),time:Some(f as f64/60.0),viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(ppp),..Default::default()})).collect(),..Default::default()};
        let out=h.ctx.run_ui(raw, |ui| h.app.mail_reader_ui(ui.ctx()));raster.update_textures(&out.textures_delta);
        if f==8{raster.buf.fill([0.0,0.0,0.0,1.0]);raster.draw(&h.ctx.tessellate(out.shapes,out.pixels_per_point),out.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);image::save_buffer(dest.join("mail-reader-rich.png"),&rgba,(w as f32*ppp)as u32,(height as f32*ppp)as u32,image::ColorType::Rgba8).unwrap();}
        raster.free_textures(&out.textures_delta);
    }
}

#[test]
fn mail_plain_text_keeps_literal_stars_in_the_reader(){
    let h=H::new();h.ctx.set_embed_viewports(true);
    let lines=crate::mail_format::lines("","保留 ** 原始字符");
    let out=h.ctx.run_ui(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(700.0,620.0))),..Default::default()}, |ui|{
        egui::CentralPanel::default().show(ui,|ui|crate::mail_reader::body_ui(ui,&lines,14.0));
    });
    assert!(out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()=="保留 ** 原始字符")));
}

#[test]
fn mail_detail_and_reader_keep_their_own_cached_body(){
    let mut h=H::new();
    let item=|uid,body:&str|crate::mail::Item{html:format!("<p>{body}</p>").into(),summary:body.to_string().into(),uid,
        account:"test@example.com".into(),from:String::new(),subject:String::new(),time:String::new(),code:None,received_unix:None,links:vec![],meeting:None};
    let first=item(1,"第一封邮件");let second=item(2,"第二封邮件");
    let before=h.app.mail_body_lines(&first);h.app.mail_body_lines(&second);
    let after=h.app.mail_body_lines(&first);
    assert!(std::sync::Arc::ptr_eq(&before,&after),"详情与独立阅读窗口不能让另一封邮件的排版缓存每帧失效");
}

#[test]
fn mail_microsoft_custom_host_and_address_disable_password_actions(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.open_mail_settings();h.ctx.set_embed_viewports(false);h.app.mail.accounts.clear();
    let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();
    let events=std::sync::Arc::new(Mutex::new(Vec::new()));let input=events.clone();
    egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
        let id=viewport.ids.this;
        let raw=egui::RawInput{viewport_id:id,focused:true,events:std::mem::take(&mut *input.lock().unwrap()),
            screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(690.0,1300.0))),
            viewports:std::iter::once((id,egui::ViewportInfo::default())).collect(),..Default::default()};
        *capture.lock().unwrap()=Some(ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui)));
    });
    for (provider,email,host) in [(crate::mail::Provider::Custom,"student@example.edu","outlook.office365.com"),(crate::mail::Provider::Qq,"user@hotmail.com","")]{
        h.app.mail.form.provider=provider;h.app.mail.form.email=email.into();h.app.mail.form.custom.host=host.into();h.app.mail.form.open=true;
        h.app.mail.form.password.clear();h.app.mail.note.clear();
        for _ in 0..3{let _=h.ctx.run_ui(Default::default(), |ui| h.app.settings_ui(ui.ctx(),false));}
        let child=output.lock().unwrap().take().unwrap();
        assert!(child.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()==crate::mail::MICROSOFT_UNSUPPORTED)));
        for label in ["测试连接","保存并开始监控"]{
            let point=child.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()==label=>Some(t.visual_bounding_rect().center()),_=>None}).unwrap();
            for pressed in [true,false]{
                *events.lock().unwrap()=vec![egui::Event::PointerMoved(point),egui::Event::PointerButton{pos:point,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()}];
                let _=h.ctx.run_ui(Default::default(), |ui| h.app.settings_ui(ui.ctx(),false));
            }
            assert!(h.app.mail.note.is_empty(),"微软云连接的按钮应停用，点击不应再提示填写授权码");
        }
        assert!(h.app.mail.accounts.is_empty());
        assert!(!h.app.pending.iter().any(|cmd|matches!(cmd,crate::app::Cmd::MailTest(..)|crate::app::Cmd::MailSync)));
    }
}

#[test]
fn mailbox_scroll_reaches_older_mail_without_changing_pages() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.mail.accounts=vec![crate::mail::Account{custom: None, email:"test@qq.com".into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true}];
    h.app.mail.recent=(1..=8).map(|uid|crate::mail::Item {received_unix: None, account:"test@qq.com".into(),from:format!("来源 {uid}"),subject:format!("邮件 {uid}"),time:"11-03 09:41".into(),code:Some(format!("{uid:06}")),html: String::new().into(), summary:String::new().into(),links:vec![],meeting:None,uid}).collect();
    for item in h.app.mail.recent.clone(){h.app.mail.privacy.observe(&item,true,h.app.t,chrono::Utc::now().timestamp());}
    h.app.show_page(5);h.hover(H::local(200.0,90.0),1.0);
    h.frame(vec![egui::Event::MouseWheel{unit:egui::MouseWheelUnit::Point,delta:egui::vec2(0.0,-900.0),phase:egui::TouchPhase::Move,modifiers:Default::default(),source:egui::MouseWheelSource::Unknown}]);
    h.hover(H::local(200.0,90.0),0.6);
    assert_eq!(h.app.page(),5,"滚动邮箱列表不能切换页面");
    let row=h.ctx.read_response(egui::Id::unique(("card",true,("mail-row",8u32,"test@qq.com")))).expect("第八封邮件应可访问");
    h.click(row.rect.center());
    assert_eq!(h.app.mail.open_uid,Some(("test@qq.com".into(),8)));
}

#[test]
#[ignore="按需检查邮箱列表和验证码来源的实际画面"]
fn mailbox_readability_gallery(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_MAIL_PREVIEW").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    for variant in 0..5 {
        let multiple=variant==1;let detail=variant==2;
        let mut h=H::new();h.app.settings.pet=false;h.app.settings.mail_sync_operations=true;
        h.app.mail.accounts=vec![crate::mail::Account{custom: None, email:"work@qq.com".into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true}];
        if multiple {h.app.mail.accounts.push(crate::mail::Account{custom: None, email:"personal@gmail.com".into(),provider:crate::mail::Provider::Gmail,use_windows_proxy:false,enabled:true});}
        h.app.mail.recent=[("GitHub","登录验证码 · 本次登录有效期 10 分钟",Some("274630")),("Figma","产品设计评审 · 查看本轮修改意见",None),("Notion","确认你的邮箱地址",Some("815926")),("产品团队","周五项目安排与交付清单",None),("Microsoft","你的账户安全通知",None)].into_iter().enumerate().map(|(i,(from,subject,code))|crate::mail::Item {html:String::new().into(),received_unix: None, account:if multiple&&i%2==1{"personal@gmail.com"}else{"work@qq.com"}.into(),from:from.into(),subject:subject.into(),time:format!("11-03 09:{:02}",41-i),code:code.map(str::to_string),summary:String::new().into(),links:vec![],meeting:None,uid:i as u32+1}).collect();
        if detail {
            h.app.mail.recent[0].summary="你好，\n\n你的登录验证码是 274630，有效期为 10 分钟。\n\n如果这不是你本人的操作，请忽略这封邮件。请勿将验证码透露给他人。\n\n这封邮件由系统自动发送，无需回复。".into();
            h.app.mail.open_uid=Some(("work@qq.com".into(),1));
        }
        if variant==4{for item in h.app.mail.recent.clone(){h.app.mail.privacy.observe(&item,true,0.0,chrono::Utc::now().timestamp());}}
        for account in h.app.mail.accounts.clone(){
            h.app.mail.manage.identities.insert(account.email.clone(),account.clone());
            let entries=h.app.mail.recent.iter().filter(|m|m.account==account.email).map(|m|(m.uid,m.uid%2==0)).collect();
            h.app.mail.manage.data.insert((account.email,crate::mail_manage::Folder::Inbox),crate::mail_manage::Snapshot{validity:7,entries,items:vec![]});
        }
        if variant==3{
            h.app.mail.manage.trash=h.app.mail.recent.iter().take(2).cloned().map(|mut m|{m.code=None;m}).collect();
            h.app.mail.manage.trash_open=true;
            h.app.mail.manage.data.insert(("work@qq.com".into(),crate::mail_manage::Folder::Trash),crate::mail_manage::Snapshot{validity:9,entries:vec![(1,true),(2,true)],items:vec![]});
        }
        h.app.show_page(5);
        let ppp=1.5;let mut raster=crate::preview_raster::Raster::new((crate::app::CANVAS_W*ppp)as usize,(WIN_H*ppp)as usize);
        for frame in 0..100 {
            let t=frame as f64/60.0;let env=Env{t,clock:"09:41:00".into(),cursor:Some(H::local(if variant==1{350.0}else{200.0},64.0)),..Default::default()};
            let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(crate::app::CANVAS_W,WIN_H))),time:Some(t),events:vec![egui::Event::PointerMoved(H::local(if variant==1{350.0}else{200.0},64.0))],viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(ppp),..Default::default()})).collect(),..Default::default()};
            let out=h.ctx.run_ui(raw, |ui|{h.app.frame(ui,Rect::from_min_size(Pos2::ZERO,egui::vec2(WIN_W,WIN_H)),&env);});
            raster.update_textures(&out.textures_delta);
            if frame==99 {raster.buf.fill([0.05,0.07,0.10,1.0]);raster.draw(&h.ctx.tessellate(out.shapes,out.pixels_per_point),out.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);let image=image::RgbaImage::from_raw((crate::app::CANVAS_W*ppp)as u32,(WIN_H*ppp)as u32,rgba).unwrap();image::imageops::crop_imm(&image,((WIN_W-PW)/2.0*ppp-10.0)as u32,0,(PW*ppp+20.0)as u32,if detail{370}else{225}).to_image().save(dest.join(if detail{"邮件详情.png"}else if variant==3{"回收站.png"}else if variant==4{"验证码分栏.png"}else if multiple{"悬停操作.png"}else{"邮箱列表.png"})).unwrap();}
            raster.free_textures(&out.textures_delta);
        }
    }
}

#[test]
fn mailbox_large_code_card_preserves_copy_and_identifies_source(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.mail.accounts=["work@qq.com","personal@gmail.com"].into_iter().map(|email|crate::mail::Account{custom: None, email:email.into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true}).collect();
    h.app.mail.recent=[("work@qq.com","GitHub","274630"),("personal@gmail.com","Notion","815926")].into_iter().map(|(account,from,code)|crate::mail::Item {received_unix: None, account:account.into(),from:from.into(),subject:"登录验证码".into(),time:"09:41".into(),code:Some(code.into()),html: String::new().into(), summary:String::new().into(),links:vec![],meeting:None,uid:42}).collect();
    for item in h.app.mail.recent.clone(){h.app.mail.privacy.observe(&item,true,h.app.t,chrono::Utc::now().timestamp());}
    h.app.show_page(5);h.hover(H::local(200.0,90.0),1.0);
    assert!(h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(t) if t.galley.text()=="GitHub")));
    h.cmds.clear();h.click(H::local(60.0,70.0));
    assert!(h.cmds.iter().any(|cmd|matches!(cmd,crate::app::Cmd::CopyOtp(value) if value=="274630")));
    assert!(h.app.mail.open_uid.is_none(),"复制验证码不能误开邮件详情");
    assert_eq!(h.app.expanded_height(),PH,"邮箱沿用录屏里的面板尺寸");
}

#[test]
fn ignored_mail_event_hides_stops_reminders_persists_and_restores() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let now=chrono::Local::now();
    // 取日程真正落在的那一天：23:5x 跑测试时「10 分钟后」已经是明天，按今天断言会假失败。
    let start=now.timestamp()+600;
    let day=chrono::DateTime::from_timestamp(start,0).unwrap().with_timezone(&chrono::Local).date_naive();
    let meeting=crate::mail::Meeting{all_day:false,title:"测试邀请".into(),start,end:None,at:String::new(),uid:"ignore-me".into()};
    h.app.mail.recent.push(crate::mail::Item {received_unix: None, account:"test@qq.com".into(),from:"测试".into(),subject:"邀请".into(),time:String::new(),code:None,html: String::new().into(),summary:String::new().into(),links:vec![],meeting:Some(meeting.clone()),uid:99});   h.app.toggle_mail_event(&meeting);
    assert!(h.app.calendar_entries(day).is_empty());
    assert!(crate::model::Settings::load().ignored_mail_events.contains(&crate::calendar::dedupe_key(&meeting)));
    h.frame(vec![]);assert!(!h.app.history.iter().any(|a|a.title=="会议提醒"));
    assert_eq!(h.app.mail.recent.len(),1,"忽略不删除邮件");
    h.app.calendar.events.push(meeting.clone());
    assert_eq!(h.app.calendar_entries(day)[0].sources.len(),1,"飞书来源不受邮件忽略影响");
    h.app.calendar.events.clear();h.app.toggle_mail_event(&meeting);
    assert_eq!(h.app.calendar_entries(day).len(),1);
    h.frame(vec![]);assert!(h.app.history.iter().any(|a|a.title=="会议提醒"));
}

#[test]
fn mail_report_initial_fetch_unicode_message() {
    for space in ['\u{00a0}','\u{2002}','\u{2003}','\u{202f}'] {
        for kind in ["text/plain","text/html"] {
            let raw=format!("From: probe@example.invalid\r\nSubject: verification\r\nMIME-Version: 1.0\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n验证码：{space}834921");
            let parsed=crate::mail::parse_message(raw.as_bytes());
            assert_eq!(crate::mail::code_of(&parsed),Some("834921".into()));
        }
    }
}

#[test]
fn mail_report_save_and_failure_paths() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.open_mail_settings();h.app.mail.form.open=true;h.ctx.set_embed_viewports(false);
    fn frame(h:&mut H,events:Vec<egui::Event>){
        let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();
        egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
            let id=viewport.ids.this;
            let raw=egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(900.0,1800.0))),events:events.clone(),viewports:std::iter::once((id,egui::ViewportInfo::default())).collect(),..Default::default()};
            *capture.lock().unwrap()=Some(ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui)));
        });
        let _=h.ctx.run_ui(Default::default(), |ui| h.app.settings_ui(ui.ctx(),false));
        h.shapes=output.lock().unwrap().take().unwrap().shapes;
    }
    fn click(h:&mut H,label:&str){
        frame(h,vec![]);frame(h,vec![]);
        let point=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()==label=>Some(t.visual_bounding_rect().center()),_=>None}).unwrap();
        frame(h,vec![egui::Event::PointerMoved(point)]);
        for pressed in [true,false]{frame(h,vec![egui::Event::PointerButton{pos:point,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()}]);}
    }
    for button in ["测试连接","保存并开始监控"] {
        h.app.mail.form.email.clear();h.app.mail.form.password.clear();click(&mut h,button);
        assert_eq!(h.app.mail.note,"请先填邮箱地址");
        h.app.mail.form.email="probe@example.invalid".into();click(&mut h,button);
        assert!(h.app.mail.note.contains("请先填授权码"));assert!(h.app.mail.accounts.is_empty());
    }
    let email=format!("daozai-crash-probe-{}@example.invalid",std::process::id());
    struct Cleanup(String);impl Drop for Cleanup{fn drop(&mut self){crate::mail::secrets::delete(&self.0);}}
    let _cleanup=Cleanup(email.clone());
    h.app.mail.form.email=email.clone();h.app.mail.form.password="synthetic-test-secret".into();
    click(&mut h,"保存并开始监控");
    assert_eq!(h.app.mail.accounts.len(),1);assert!(h.app.mail.form.password.is_empty());
    assert_eq!(crate::mail::load_accounts()[0].email,email);
    assert_eq!(crate::mail::secrets::load(&email).unwrap(),"synthetic-test-secret");
    h.app.mail_event(crate::mail::Event::Status{account:email.clone(),status:crate::mail::Status::Failed("模拟认证失败".into())});frame(&mut h,vec![]);
    h.app.mail.form.password="synthetic-test-secret".into();click(&mut h,"测试连接");
    assert_eq!(h.app.mail.testing.as_deref(),Some(email.as_str()));
    h.app.mail_event(crate::mail::Event::Test{account:email,ok:false,note:"模拟网络超时".into()});frame(&mut h,vec![]);
    assert!(h.app.mail.testing.is_none());assert!(h.app.mail.note.contains("模拟网络超时"));
}

#[test]
fn mailbox_wheel_stays_in_list_with_hidden_cards_and_short_lists() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for mode in 0..4 {for count in [0,1,3,8] {
        let mut h=H::new();
        h.app.mail.accounts=vec![crate::mail::Account{custom:None,email:"test@qq.com".into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true}];
        h.app.mail.recent=(1..=count).map(|uid|crate::mail::Item{received_unix:None,account:"test@qq.com".into(),from:format!("来源 {uid}"),subject:format!("邮件 {uid}"),time:"11-04 09:41".into(),code:if mode==0{None}else{Some(format!("{uid:06}"))},html: String::new().into(), summary:String::new().into(),links:vec![],meeting:None,uid}).collect();
        if mode>=2 {for item in h.app.mail.recent.clone(){h.app.mail.privacy.observe(&item,true,h.app.t,chrono::Utc::now().timestamp());}}
        h.app.settings.mail_code=mode!=2;
        let cursor=H::local(if mode==3 && count>0{220.0}else{65.0},90.0);
        h.app.show_page(5);h.hover(cursor,1.0);
        for delta in [300.0,-900.0,-300.0,900.0,300.0] {
            h.wheel(delta);h.hover(cursor,0.3);
            assert_eq!(h.app.page(),5,"模式 {mode}、{count} 封邮件：列表范围内和滚动边界不能触发翻页");
        }
    }}
}

#[test]
fn mailbox_compact_third_row_stays_visible_below_the_toolbar(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.mail.accounts=vec![crate::mail::Account{custom:None,email:"test@qq.com".into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true}];
    h.app.mail.recent=(1..=6).map(|uid|crate::mail::Item {received_unix:None,account:"test@qq.com".into(),from:format!("来源 {uid}"),subject:format!("邮件 {uid}"),time:"09:41".into(),code:None,html: String::new().into(), summary:String::new().into(),links:vec![],meeting:None,uid}).collect();
    h.app.show_page(5);h.hover(H::local(200.0,90.0),1.0);
    let third=h.ctx.read_response(egui::Id::unique(("card",true,("mail-row",3u32,"test@qq.com")))).expect("第三封邮件应完整可见");
    assert!(third.rect.bottom()<=H::local(380.0,122.0).y+0.5);
    h.click(third.rect.center());
    assert_eq!(h.app.mail.open_uid,Some(("test@qq.com".into(),3)));
}

#[test]
fn deepseek_compact_amount_fits_text_and_opens_account(){
    use crate::quota::{Provider,Event};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.quota_accounts(5);h.app.settings.pet=false;h.app.settings.resident_order=[1,9,2,0,5,6,7].map(crate::bar_layout::ResidentItem::Builtin).to_vec();
    let id=h.app.quota.config.connect_deepseek("preview".into(),"DeepSeek".into());let mut width:Option<f32>=None;let mut amount_rect=Rect::NOTHING;
    for (amount,label) in [("4.18","¥4.1"),("12800.00","¥1.28万"),("128000.00","¥12.8万")]{
        let snapshot=crate::quota::parse(Provider::DeepSeek,&serde_json::json!({"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":amount,"topped_up_balance":amount,"granted_balance":"0.00"}]})).unwrap();h.app.quota_event(Event{id:id.clone(),result:Ok(snapshot)});
        for _ in 0..90{h.frame(vec![]);}
        let text_rect=|label:&str|h.shapes.iter().find_map(|shape|match &shape.shape{egui::Shape::Text(text) if text.galley.text()==label=>Some(text.visual_bounding_rect()),_=>None}).expect("常驻金额应可见");
        let fonts:Vec<_>=h.shapes.iter().filter_map(|shape|match &shape.shape{egui::Shape::Text(text) if text.galley.text()==label||text.galley.text()=="09:41"=>Some(text.galley.job.sections[0].format.font_id.clone()),_=>None}).collect();assert_eq!(fonts.len(),2);assert_eq!(fonts[0],fonts[1],"余额与时钟使用相同字体和字号");
        amount_rect=text_rect(label);assert!(amount_rect.right()<h.region.right());
        let gap=text_rect("09:41").left()-amount_rect.right();assert!((10.0..20.0).contains(&gap),"金额与时钟之间不应预留大片空白：{gap}");
        if let Some(short_width)=width{assert!(h.app.current_width()>short_width+10.0,"短金额必须释放多余占位");}else{width=Some(h.app.current_width());}
    }
    h.click(amount_rect.center());assert_eq!(h.app.page(),6);assert_eq!(h.app.quota.config.selected,id);
}

#[test]
fn new_mail_notification_masks_codes_in_sender_and_history(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.mail.accounts=vec![crate::mail::Account{email:"a@example.com".into(),provider:crate::mail::Provider::Qq,custom:None,use_windows_proxy:false,enabled:true}];
    let item=crate::mail::Item{received_unix:None,account:"a@example.com".into(),from:"登录验证码 123456".into(),subject:"验证码 123456".into(),time:"09:41".into(),code:Some("123456".into()),html: String::new().into(), summary:"验证码 123456".into(),links:vec![],meeting:None,uid:42};
    h.app.mail_event(crate::mail::Event::Mail{item,new:true});
    assert!(!h.app.history.is_empty());
    for alert in h.app.alerts.iter().chain(h.app.history.iter()) {
        assert!(!alert.body.contains("123456"),"通知和历史记录不能留下验证码明文");
    }
}

#[test]
fn qq_unknown_reminders_survive_viewing_other_accounts(){
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.settings.read_notifications=true;
    h.app.receive_notification("QQ".into(),"QQ".into(),"未确认账号的消息".into());
    h.app.viewed_client(crate::app::Messenger::Qq,200);
    assert_eq!(h.app.pending_messengers,[crate::app::Unread::of(crate::app::Messenger::Qq)]);
}

#[test]
fn messenger_window_replacement_removes_stale_banner_targets_without_clearing_other_accounts(){
    use crate::app::{Cmd,Messenger,Unread};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for source in Messenger::ALL{
        let mut h=H::new();h.app.settings.read_notifications=true;h.app.settings.wechat_notifications=true;h.app.settings.wecom_notifications=true;h.app.settings.feishu_notifications=true;h.app.settings.dingtalk_notifications=true;
        let old=Unread{source,pid:100,window:11};let other=Unread{source,pid:200,window:22};let current=Unread{window:33,..old};
        let receive=|app:&mut App,unread:Unread|match source{
            Messenger::Wechat|Messenger::WeCom|Messenger::Feishu|Messenger::DingTalk=>app.receive_messenger_reminder(unread),
            Messenger::Qq=>app.receive_notification_from("QQ".into(),"QQ".into(),"有新消息".into(),Some(unread)),
        };
        receive(&mut h.app,old);h.frame(vec![]);receive(&mut h.app,other);receive(&mut h.app,current);
        assert_eq!(h.app.pending_messengers,[current,other]);
        assert!(h.app.alerts.iter().chain(h.app.notice.iter()).all(|alert|alert.unread!=Some(old)),"窗口被新消息替换后，横幅不能继续引用已经失效的目标");
        assert!(h.app.alerts.iter().chain(h.app.notice.iter()).any(|alert|alert.unread==Some(other)),"其他账号的横幅必须保留");
        h.app.discard_unread(other);for _ in 0..45{h.frame(vec![]);}
        h.click_text("查看");assert!(h.cmds.contains(&Cmd::ViewMessenger(current)));
    }
}

#[test]
fn qq_bound_notices_open_their_original_account_and_clear_independently(){
    use crate::app::{Cmd,Messenger,Unread};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.settings.read_notifications=true;
    let a=Unread{source:Messenger::Qq,pid:100,window:11};let b=Unread{source:Messenger::Qq,pid:200,window:22};
    h.app.receive_notification_from("QQ".into(),"QQ".into(),"有新消息".into(),Some(a));h.frame(vec![]);
    h.app.receive_notification_from("QQ".into(),"QQ".into(),"有新消息".into(),Some(b));
    assert_eq!(h.app.pending_messengers,[a,b]);
    for _ in 0..45{h.frame(vec![]);}
    assert!(!h.app.open);
    let hit=h.top_bar_notice.expect("收起态的消息横幅应提供置顶命中区");
    for id in ["messenger-view","messenger-dismiss"] {
        let button=h.ctx.read_response(egui::Id::unique(("card",true,id))).expect("横幅按钮应可点击");
        assert!(hit.contains_rect(button.interact_rect),"{id} 应位于通知命中区内");
    }
    h.click_text("查看");assert!(h.cmds.contains(&Cmd::ViewMessenger(a)),"横幅应打开它自己的账号，不能取最近新增的另一个账号");
    h.app.viewed_client(Messenger::Qq,200);h.frame(vec![]);
    assert_eq!(h.app.pending_messengers,[a]);
    h.cmds.clear();h.click_text("查看");assert!(h.cmds.contains(&Cmd::ViewMessenger(a)));
    h.app.discard_unread(a);h.frame(vec![]);assert!(h.app.pending_messengers.is_empty());assert!(h.app.notice.is_none());
    assert!(h.top_bar_notice.is_none());
}

#[test]
fn qq_unknown_notice_can_close_without_dismissing_a_bound_account(){
    use crate::app::{Messenger,Unread};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.settings.read_notifications=true;
    h.app.receive_notification("QQ".into(),"QQ".into(),"未确认账号".into());h.frame(vec![]);
    let b=Unread{source:Messenger::Qq,pid:200,window:22};
    h.app.receive_notification_from("QQ".into(),"QQ".into(),"另一账号的消息".into(),Some(b));
    for _ in 0..45{h.frame(vec![]);}
    h.click_text("关闭");h.frame(vec![]);
    assert_eq!(h.app.pending_messengers,[b]);
}

#[test]
fn qq_unknown_reminders_are_not_numbered_as_another_known_account(){
    use crate::app::{Messenger,Unread};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.settings.read_notifications=true;
    for (pid,window) in [(100,11),(0,0),(200,22)]{
        h.app.receive_notification_from("QQ".into(),"QQ".into(),"有新消息".into(),(pid!=0).then_some(Unread{source:Messenger::Qq,pid,window}));
    }
    assert_eq!((h.app.unread_tag(0),h.app.unread_tag(1),h.app.unread_tag(2)),(Some(1),None,Some(2)));
    h.app.alerts.clear();h.app.notice=None;h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);
    assert!(h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(text)if text.galley.text()=="?")));
}

#[test]
fn stale_exit_results_preserve_new_windows_and_unidentified_accounts(){
    use crate::app::{Messenger,Unread};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.settings.wechat_notifications=true;
    let old=Unread{source:Messenger::Wechat,pid:100,window:11};
    h.app.receive_wechat_reminder_from(old.pid,old.window);h.app.receive_wechat_reminder_from(100,12);
    h.app.receive_wechat_reminder();h.app.discard_unread(old);
    assert_eq!(h.app.pending_messengers,[Unread{window:12,..old},Unread::of(Messenger::Wechat)]);
    h.app.discard_unread(Unread{window:12,..old});h.frame(vec![]);
    assert_eq!(h.app.pending_messengers,[Unread::of(Messenger::Wechat)]);
    h.app.discard_unread(Unread::of(Messenger::Wechat));h.frame(vec![]);
    assert!(h.app.pending_messengers.is_empty());
}

#[test]
fn messenger_accounts_get_number_tags_and_clear_one_by_one(){
    use crate::app::{Cmd,Messenger,Unread};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.settings.wechat_notifications=true;h.app.settings.read_notifications=true;
    h.app.receive_wechat_reminder_from(100,11);h.app.receive_wechat_reminder_from(200,22);h.app.receive_wechat_reminder_from(100,12);
    h.app.receive_notification("QQ".into(),"QQ".into(),"测试".into());
    assert_eq!(h.app.pending_messengers,[Unread{source:Messenger::Wechat,pid:100,window:12},Unread{source:Messenger::Wechat,pid:200,window:22},Unread::of(Messenger::Qq)]);
    assert_eq!((h.app.unread_tag(0),h.app.unread_tag(1),h.app.unread_tag(2)),(Some(1),Some(2),None),"只有同一来源多个账号才编号");
    h.app.alerts.clear();h.app.notice=None;
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.5);
    let rect=|h:&H,name:&str|h.ctx.read_response(egui::Id::unique(("card",true,name.to_string()))).unwrap_or_else(||panic!("{name}")).rect;
    let panel=h.app.island_rect(Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H)),crate::app::PW,h.app.expanded_height());
    let (a,b,q)=(rect(&h,"微信"),rect(&h,"微信2"),rect(&h,"QQ"));
    assert!(a.bottom()<=b.top()+0.5 && b.bottom()<=q.top()+0.5);
    let inset=h.app.unread_top_inset();assert!(inset>0.0,"顶部停靠时胶囊离开屏幕上沿");
    assert!((a.top()-panel.top()-inset-2.0).abs()<1.0 && (q.bottom()-panel.bottom()+2.0).abs()<1.0,"三个图标时胶囊下沿与面板对齐 {a:?} {q:?} {panel:?}");
    h.cmds.clear();h.click(b.center());
    assert!(h.cmds.contains(&Cmd::ViewMessenger(Unread{source:Messenger::Wechat,pid:200,window:22})));
    h.app.viewed_client(Messenger::Wechat,200);
    assert_eq!(h.app.pending_messengers,[Unread{source:Messenger::Wechat,pid:100,window:12},Unread::of(Messenger::Qq)]);
    assert_eq!(h.app.unread_tag(0),None,"剩一个账号就不再编号");
    h.app.viewed_client(Messenger::Qq,4321);
    assert!(h.app.pending_messengers.contains(&Unread::of(Messenger::Qq)),"查看其他 QQ 不能清除无法归属的提醒");
    h.app.discard_unread(Unread::of(Messenger::Qq));
    assert_eq!(h.app.pending_messengers,[Unread{source:Messenger::Wechat,pid:100,window:12}]);
    // 四个以上：胶囊仍与面板等高，滚轮翻到后面的图标。
    for pid in [300,400,500]{h.app.receive_wechat_reminder_from(pid,0);}
    h.hover(Pos2::new(WIN_W/2.0,12.0),0.2);
    let capsule=rect(&h,"微信");
    let last=|h:&H|rect(h,"微信4");
    let before=last(&h);
    assert!(before.height()<1.0 || before.top()>=panel.bottom()-3.0,"第四个先藏在下面");
    h.hover(Pos2::new(capsule.center().x,panel.top()+30.0),0.1);
    for _ in 0..10{h.wheel(-40.0);}
    h.frame(vec![]);
    assert!(last(&h).height()>20.0 && last(&h).bottom()<=panel.bottom(),"滚动后露出第四个 {:?}",last(&h));
}

#[test]
fn mail_reading_wheel_over_headers_never_turns_pages(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.mail.accounts=vec![crate::mail::Account{custom:None,email:"work@qq.com".into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true}];
    h.app.mail.recent=vec![crate::mail::Item{html:String::new().into(),received_unix:None,account:"work@qq.com".into(),from:"产品团队".into(),subject:"阅读中的邮件".into(),time:"09:41".into(),code:None,summary:"正文内容。".repeat(200).into(),links:vec![],meeting:None,uid:42}];
    h.app.show_page(5);h.app.mail.open_uid=Some(("work@qq.com".into(),42));
    for (x,y) in [(210.0,18.0),(200.0,48.0),(200.0,73.0),(200.0,92.0),(270.0,214.0)]{
        for delta in [-120.0,120.0]{
            h.hover(H::local(x,y),0.5);h.wheel(delta);
            assert_eq!(h.app.page(),5,"阅读邮件时在 ({x},{y}) 滚轮不能翻页");
            assert_eq!(h.app.mail.open_uid,Some(("work@qq.com".into(),42)));
        }
    }
    h.click(H::local(350.0,48.0));assert!(h.app.mail.open_uid.is_none());
    h.hover(H::local(210.0,18.0),0.5);h.wheel(-120.0);
    assert_eq!(h.app.page(),6,"返回列表后顶栏滚轮应恢复翻页");
}

#[test]
fn reader_actions_remain_bound_to_the_opened_mailbox() {
    use crate::mail_manage::{Action,Folder,Request,Completed,Snapshot};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=managed_mail_fixture();
    let old=h.app.mail.recent[0].clone();
    h.app.mail_open_reader(&old);assert!(h.app.mail_reader_ready(&old,Folder::Inbox));
    let mut fresh=old.clone();fresh.subject="重建文件夹后的邮件".into();
    h.app.mail_event(crate::mail::Event::Status{account:old.account.clone(),status:crate::mail::Status::Ready});
    assert!(!h.app.mail_reader_ready(&old,Folder::Inbox));
    h.app.mail_managed(Completed{request:Request{account:h.app.mail.accounts[0].clone(),folder:Folder::Inbox,validity:None,known:vec![],extra:vec![],action:Action::Load},result:Ok(Snapshot{validity:8,entries:vec![(old.uid,false)],items:vec![fresh]})});
    assert!(h.app.mail.reading.is_none());assert!(!h.app.mail_reader_ready(&old,Folder::Inbox));
}

#[test]
fn new_mail_preserves_an_explicit_reveal_in_the_trash(){
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=managed_mail_fixture();
    let mut item=h.app.mail.recent[0].clone();item.uid=77;item.code=Some("123456".into());
    h.app.mail.manage.trash.push(item.clone());h.app.reveal_mail_code(&item);
    let incoming=h.app.mail.recent[1].clone();h.app.mail_event(crate::mail::Event::Mail{item:incoming,new:true});
    assert!(!h.app.mail_code_hidden(&item));
    h.app.t+=16.0;assert!(h.app.mail_code_hidden(&item));
}

#[cfg(feature = "sdk-js")]
#[test]
fn mail_view_groups_accounts_and_scopes_bulk_operations() {
    use crate::mail_manage::{Action,Folder};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=managed_mail_fixture();
    let source=crate::model::config_dir().join("mail-view-test-package");
    std::fs::create_dir_all(&source).unwrap();
    let path=source.join("plugin.json");
    std::fs::write(&path,serde_json::json!({
        "id":"test.mail-view", "name":"邮箱视图测试", "author":"测试", "version":"1.0.0",
        "api":1, "runtime":"assets", "entry":"mail-view.json", "cover":"cover.png",
        "owner":"mail", "capabilities":["mail.view"], "dataVersion":1, "permissions":{}, "settings":[]
    }).to_string()).unwrap();
    std::fs::write(source.join("mail-view.json"),r#"{"version":1,"showUnread":true}"#).unwrap();
    std::fs::write(source.join("cover.png"),include_bytes!("../../../spike/examples/payday/cover.png")).unwrap();
    h.app.plugins.install(&path).unwrap();
    h.app.plugins.enable("test.mail-view",true).unwrap();
    let mut second=h.app.mail.accounts[0].clone();
    second.email="other@example.com".into();
    let mut row=h.app.mail.recent[0].clone();
    row.account=second.email.clone(); row.subject="第二账号同 UID".into();
    h.app.mail.recent.insert(0,row);
    let key=second.email.clone();
    let snapshot=h.app.mail.manage.data[&("manage@example.com".into(),Folder::Inbox)].clone();
    h.app.mail.manage.data.insert((key.clone(),Folder::Inbox),snapshot);
    h.app.mail.manage.identities.insert(key,second.clone());
    h.app.mail.accounts.push(second);
    let text=|h:&H, expected:&str| h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()==expected));
    h.hover(H::local(290.0,80.0),0.3);
    assert!(text(&h,"第二账号同 UID"));
    h.cmds.clear();
    h.click(H::local(348.0,130.0));
    h.hover(H::local(288.0,80.0),0.1);
    assert_eq!(h.app.mail.manage.view_account.as_ref().map(|(_,email)| email.as_str()),Some("manage@example.com"));
    assert!(!text(&h,"第二账号同 UID"));
    assert!(text(&h,"测试邮件 1"));
    h.cmds.clear();
    h.click(H::local(350.0,43.0));
    let batch=h.cmds.iter().filter_map(|cmd|match cmd {
        crate::app::Cmd::MailManage(r) if r.action==Action::ReadAll=>Some(r.account.email.as_str()),
        _=>None
    }).collect::<Vec<_>>();
    assert_eq!(batch,["manage@example.com"]);
    h.app.plugins.enable("test.mail-view",false).unwrap();
    h.hover(H::local(289.0,80.0),0.1);
    assert!(h.app.mail.manage.view_account.is_none());
    assert!(text(&h,"第二账号同 UID"));
}

#[test]
fn managed_mail_unread_filter_open_and_mark_read(){
    use crate::mail_manage::{Action,Folder,Completed};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=managed_mail_fixture();
    h.click(H::local(118.0,42.0));assert!(h.app.mail.manage.unread_only);
    assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()=="测试邮件 2")));
    h.cmds.clear();h.click(H::local(180.0,64.0));h.frame(vec![]);
    assert_eq!(h.app.mail.open_uid,Some(("manage@example.com".into(),1)));
    let request=h.cmds.iter().find_map(|c|match c{crate::app::Cmd::MailManage(r)if r.action==(Action::Read{uid:1,seen:true})=>Some(r.clone()),_=>None}).expect("打开未读邮件应提交服务器已读操作");
    let mut snapshot=h.app.mail.manage.data[&("manage@example.com".into(),Folder::Inbox)].clone();snapshot.entries[0].1=true;
    h.app.mail_managed(Completed{request,result:Ok(snapshot)});h.hover(H::local(270.0,150.0),0.5);
    h.click(H::local(350.0,48.0));assert!(h.app.mail.open_uid.is_none());h.hover(H::local(200.0,80.0),0.4);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()=="没有未读邮件")));
}

#[test]
fn managed_mail_trash_icon_and_restore_keep_inbox_uid_separate(){
    use crate::mail_manage::{Action,Folder,Snapshot,Completed};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=managed_mail_fixture();
    assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text().starts_with("回收站"))),"回收站入口只显示图标");
    let item=h.app.mail.recent[0].clone();h.app.mail.manage.trash=vec![item];
    h.app.mail.manage.data.insert(("manage@example.com".into(),Folder::Trash),Snapshot{validity:9,entries:vec![(1,true)],items:vec![]});
    h.click(H::local(370.0,130.0));assert!(h.app.mail.manage.trash_open);
    h.hover(H::local(350.0,64.0),0.2);h.cmds.clear();h.click(H::local(350.0,64.0));
    let request=h.cmds.iter().find_map(|c|match c{crate::app::Cmd::MailManage(r)if r.action==(Action::Move{uid:1})=>Some(r.clone()),_=>None}).expect("回收站恢复按钮应提交移动操作");
    assert_eq!(request.folder,Folder::Trash);assert_eq!(request.validity,Some(9));
    h.app.mail_managed(Completed{request,result:Ok(Snapshot{validity:9,entries:vec![],items:vec![]})});
    assert!(h.app.mail.manage.trash.is_empty());assert_eq!(h.app.mail.recent.len(),3,"同 UID 的收件箱邮件不能被回收站恢复操作移除");
    assert!(h.app.mail.manage.data.contains_key(&("manage@example.com".into(),Folder::Inbox)),"恢复时应保留收件箱正文缓存的有效性，切回后只补读新增邮件");
    h.frame(vec![]);h.click(H::local(350.0,43.0));assert!(!h.app.mail.manage.trash_open);
}

#[test]
fn managed_mail_actions_wait_for_the_server_and_batch_read_is_explicit(){
    use crate::mail_manage::{Action,Completed};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=managed_mail_fixture();h.cmds.clear();
    h.hover(H::local(354.0,64.0),0.2);h.click(H::local(354.0,64.0));
    let request=h.cmds.iter().find_map(|c|match c{crate::app::Cmd::MailManage(r)if r.action==(Action::Move{uid:1})=>Some(r.clone()),_=>None}).expect("删除应提交移到回收站");
    assert_eq!(h.app.mail.recent.len(),3,"服务器确认前不能丢掉邮件");
    h.app.mail_managed(Completed{request,result:Err("服务器拒绝操作".into())});assert_eq!(h.app.mail.recent.len(),3);
    for snapshot in h.app.mail.manage.data.values_mut(){for (_,seen) in &mut snapshot.entries{*seen=true;}}
    h.frame(vec![]);h.cmds.clear();h.click(H::local(350.0,43.0));
    assert!(h.cmds.iter().any(|c|matches!(c,crate::app::Cmd::MailManage(r)if r.action==Action::ReadAll)),"即使最近邮件已读，也应能处理邮箱中更早的未读邮件");
}

#[test]
fn mail_local_mode_persists_without_writing_to_the_server(){
    use crate::mail_manage::{Action,Folder,Request,Completed};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=managed_mail_fixture();h.app.settings.mail_sync_operations=false;h.cmds.clear();
    let original=h.app.mail.recent.clone();let account=h.app.mail.accounts[0].clone();
    let snapshot=h.app.mail.manage.data[&("manage@example.com".into(),Folder::Inbox)].clone();
    h.app.mail_manage_request(Some("manage@example.com"),Folder::Inbox,Action::Read{uid:2,seen:false});
    assert_eq!(h.app.mail_seen(&original[1],Folder::Inbox),Some(false));
    assert!(h.app.mail.manage.data[&("manage@example.com".into(),Folder::Inbox)].entries[1].1,"服务器状态不能被本机已读操作改动");
    h.app.mail_manage_request(Some("manage@example.com"),Folder::Inbox,Action::Move{uid:1});
    assert_eq!(h.app.mail.recent.len(),2);assert_eq!(h.app.mail.manage.trash.len(),1);
    h.frame(vec![]);assert!(!h.cmds.iter().any(|c|matches!(c,crate::app::Cmd::MailManage(r)if r.action!=Action::Load)));
    let path=crate::model::config_dir().join("mail-local-state.json");let saved=std::fs::read_to_string(&path).unwrap();
    assert!(!saved.contains("manage@example.com")&&!saved.contains("测试邮件"),"本机状态仅保存标识和操作标记");
    h.app.mail.manage=Default::default();h.app.mail.recent=original.clone();h.app.mail_reload_local();
    h.app.mail_managed(Completed{request:Request{account,folder:Folder::Inbox,validity:Some(7),known:vec![],extra:vec![],action:Action::Load},result:Ok(snapshot)});
    assert_eq!(h.app.mail.recent.len(),2,"重新读取服务器后，本机移除的邮件不能重新出现");assert_eq!(h.app.mail.manage.trash.len(),1);
    assert_eq!(h.app.mail_seen(&original[1],Folder::Inbox),Some(false),"本机已读状态必须跨重启保留");
    h.app.mail.manage.trash_open=true;h.app.mail_manage_request(Some("manage@example.com"),Folder::Trash,Action::Move{uid:1});
    assert!(h.app.mail.manage.trash.is_empty());assert_eq!(h.app.mail.recent.len(),3);
    h.cmds.clear();h.app.settings.mail_sync_operations=true;h.app.mail_manage_mode_changed();h.frame(vec![]);
    assert!(!h.cmds.iter().any(|c|matches!(c,crate::app::Cmd::MailManage(r)if r.action!=Action::Load)),"开启同步不能补交本机操作");
    assert_eq!(h.app.mail_seen(&original[1],Folder::Inbox),Some(true),"开启同步后应显示服务器真实状态");
}

#[test]
fn mail_sync_switch_defaults_off_and_persists(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    assert!(!crate::model::Settings::default().mail_sync_operations);
    h.app.settings.mail_sync_operations=true;h.app.settings.save();assert!(crate::model::Settings::load().mail_sync_operations);
    h.app.settings.mail_sync_operations=false;h.app.settings.save();assert!(!crate::model::Settings::load().mail_sync_operations);
}

#[test]
fn quota_acceptance_details_open_the_correct_account() {
    use crate::quota::{Provider,Account,relay};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let s=relay::parse_sub2api(&serde_json::json!({"mode":"unrestricted","isValid":true,"unit":"USD","balance":0})).unwrap();
    let a=Account{id:"selected-relay".into(),provider:Provider::Sub2Api,alias:"原站点".into(),source:"https://relay.example".into(),slot:None,enabled:true,pinned:false};
    h.app.quota.config.accounts=vec![a.clone()];h.app.quota.config.selected=a.id.clone();h.app.quota.rows.insert(a.id.clone(),Ok(s));h.app.show_page(6);h.hover(H::local(230.0,65.0),1.0);
    h.click_text("明细 ›");assert!(h.app.settings_open);assert_eq!(h.app.settings_tab,11);assert_eq!(h.app.quota.config.selected,a.id);
}

/// WinRT 监听器直连 receive_notification_from：短信验证码必须仍能上「验证码卡片」并自动复制。
#[test]
fn winrt_phone_sms_otp_uses_card_and_auto_copy(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.frame(vec![]);
    h.app.settings.read_notifications=true;
    h.app.settings.notifications=true;
    h.app.settings.auto_copy_otp=true;
    h.app.receive_notification_from(
        "手机连接".into(),
        "Microsoft.YourPhone_8wekyb3d8bbwe!App".into(),
        "10691234 · 【测试】您的验证码是 834921，10分钟内有效。".into(),
        None,
    );
    let alert=h.app.alerts.back().expect("手机短信应上岛");
    assert_eq!(alert.title,"验证码");
    assert!(alert.body.contains("834921"),"验证码正文不能被打码，否则卡片取不到明文：{}",alert.body);
    assert_eq!(crate::otp::extract("",&alert.body,&[]).map(|c|c.text),Some("834921".into()));
    h.frame(vec![]);
    assert!(h.cmds.iter().any(|c|matches!(c,crate::app::Cmd::CopyOtp(code) if code=="834921")),
        "开启自动复制后 WinRT 短信验证码必须写剪贴板");
}
