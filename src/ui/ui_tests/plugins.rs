//! plugins 相关 UI 测试。
use super::*;

#[test]
fn gemini_closed_dialogs_discard_completed_logins_without_saving(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for close_settings in [false,true]{
        let mut h=H::new();let original=h.app.quota.config.clone();h.app.settings_open=true;h.app.quota.connect_open=true;
        let (connect,tx)=crate::quota::gemini::Connect::pending();h.app.quota.gemini_connecting=Some(connect);
        tx.send(Ok(crate::quota::gemini::simulated_connected())).unwrap();
        if close_settings{h.app.settings_open=false;}else{h.app.quota_close_connection();}
        h.app.quota_tick();assert!(h.app.quota.gemini_connecting.is_none());assert_eq!(h.app.quota.config,original);
        assert!(h.app.quota.rows.is_empty());assert!(!crate::model::config_dir().join("credentials").exists(),"关闭后不能保存晚到的会话");
    }
}

#[test]
fn snoozed_notice_returns_when_due() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.snooze_notice(5.0,"短信验证码".into(),"您的验证码：4342".into());
    assert_eq!(h.app.bell.snoozed.len(),1,"点了稍后应该排进队列");
    // 还差 1 秒时不该弹。
    h.app.t += 299.0;
    h.app.tick_snoozed();
    assert!(h.app.notice.is_none(),"没到点不能提前弹");
    h.app.t += 2.0;
    h.app.tick_snoozed();
    assert!(h.app.bell.snoozed.is_empty(),"到点后要从队列里移除");
    // 入队后由 tick_alerts 抬到 notice，这里两处都认。
    assert!(h.app.notice.iter().chain(h.app.alerts.iter()).any(|a|a.title=="短信验证码"),"到点要重新弹出来");
}

#[test]
fn quality_distinct_reminders_are_queued_instead_of_overwritten() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let meeting=crate::mail::Meeting{ all_day:false,title:"会议一".into(),start:chrono::Local::now().timestamp()+600,end:None,at:String::new(),uid:"one".into()};
    h.app.meeting_alert(meeting.clone(),"飞书".into(),7);
    h.app.meeting_alert(crate::mail::Meeting{ all_day:false,title:"会议二".into(),uid:"two".into(),..meeting.clone()},"飞书".into(),7);
    assert_eq!(h.app.alerts.len(),2,"同时到期的两场会议都需要提醒");
    h.app.meeting_alert(meeting,"飞书".into(),7);assert_eq!(h.app.alerts.len(),2,"同一会议重复更新应合并");
    h.app.alert("待办到时间了","任务一",4,true);h.app.alert("待办到时间了","任务二",4,true);
    assert_eq!(h.app.alerts.iter().filter(|a|a.title=="待办到时间了").count(),2);
    h.app.alert("系统音量","10%",0,false);h.app.alert("系统音量","20%",0,false);
    assert_eq!(h.app.alerts.iter().filter(|a|a.title=="系统音量").count(),1);
}

#[test]
fn quota_text_stays_inside_the_inner_ring_at_zero_and_full_usage() {
    use crate::quota::{Event,Snapshot,Window};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for dual in [true,false] {for remaining in [72.0,0.0,100.0] {
        let mut h=H::new();h.quota_accounts(1);
        let reset=Some((chrono::Local::now()+chrono::Duration::days(400)).timestamp());
        let mut windows=vec![Window{label:"本周".into(),seconds:Some(604800),remaining,reset,amount:None}];
        if dual {windows.insert(0,Window{label:"5 小时".into(),seconds:Some(18000),remaining,reset,amount:None});}
        h.app.quota_event(Event{id:"preview-0".into(),result:Ok(Snapshot{windows,..Default::default()})});
        h.app.show_page(6);h.hover(H::local(300.0,60.0),1.0);
        let center=H::local(103.0,105.0);
        let inner=h.shapes.iter().filter_map(|shape|match &shape.shape {
            egui::Shape::Circle(circle) if circle.center.distance(center)<0.5 && circle.radius>15.0 && circle.stroke.width>0.0=>Some(circle.radius-circle.stroke.width/2.0),
            egui::Shape::Path(path) if path.points.len()>2 && path.stroke.width>0.0=>{
                let radius=path.points[0].distance(center);
                ((15.0..35.0).contains(&radius) && path.points.iter().all(|point|(point.distance(center)-radius).abs()<0.5)).then_some(radius-path.stroke.width/2.0)
            },
            _=>None,
        }).reduce(f32::min).unwrap_or(35.0);
        for shape in &h.shapes {if let egui::Shape::Text(text)=&shape.shape {
            let rect=text.visual_bounding_rect();
            if rect.center().distance(center)<35.0 {
                for corner in [rect.left_top(),rect.right_top(),rect.left_bottom(),rect.right_bottom()] {
                    assert!(corner.distance(center)+0.5<inner,"{} 的文字不得碰到额度环，双周期={dual}，剩余={remaining}",text.galley.text());
                }
            }
        }}
        let texts:Vec<_>=h.shapes.iter().filter_map(|shape|match &shape.shape {
            egui::Shape::Text(text) if text.visual_bounding_rect().left()>=H::local(157.0,0.0).x && text.visual_bounding_rect().top()>=68.0 && text.visual_bounding_rect().bottom()<=144.0=>Some((text.galley.text().to_owned(),text.visual_bounding_rect())),_=>None,
        }).collect();
        for (i,(a,rect)) in texts.iter().enumerate(){for (b,other) in &texts[i+1..]{assert!(!rect.intersects(*other),"{a} 与 {b} 不得重叠");}}
        let label=if dual {"5 小时"}else{"本周剩余"};
        assert!(h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(text) if text.galley.text()==label)),"周期说明应完整可见");
    }}
}

#[test]
fn quota_update_status_is_visible_for_every_provider_and_keeps_failed_data(){
    use crate::quota::{Provider,Event,Snapshot,Window};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let at=chrono::Utc::now().timestamp()-60;
    let time=chrono::DateTime::from_timestamp(at,0).unwrap().with_timezone(&chrono::Local).format("%H:%M").to_string();
    for provider in Provider::ALL{
        let mut h=H::new();h.quota_accounts(1);h.app.quota.config.accounts[0].provider=provider;
        let mut snapshot=match provider{
            Provider::Kiro=>kiro_snapshot(720.0,1000.0),
            Provider::DeepSeek=>crate::quota::parse(provider,&serde_json::json!({"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"4.18","granted_balance":"0","topped_up_balance":"4.18"}]})).unwrap(),
            Provider::WorkBuddy=>crate::quota::parse(provider,&serde_json::json!({"code":0,"data":{"Packages":[{"CycleRemainCapacity":"2000"}]}})).unwrap(),
            _=>Snapshot{windows:vec![Window{label:"5 小时".into(),seconds:Some(18000),remaining:72.0,reset:None,amount:None},Window{label:"本周".into(),seconds:Some(604800),remaining:44.0,reset:None,amount:None}],..Default::default()},
        };
        snapshot.at=at;h.app.quota_event(Event{id:"preview-0".into(),result:Ok(snapshot)});
        h.app.show_page(6);
        if let Some(dest)=std::env::var_os("DAOZAI_QUOTA_STATUS_PREVIEW_DIR"){
            let dest=std::path::PathBuf::from(dest);std::fs::create_dir_all(&dest).unwrap();let mut raster=feature_raster();
            shoot_feature(&mut h,&mut raster,&dest,&format!("quota-{}",provider.name()),90,Some(H::local(300.0,60.0)),"2026-11-07");
        }
        h.hover(H::local(300.0,60.0),1.0);
        assert_eq!(h.app.expanded_height(),176.0,"{provider:?} 额度页应采用同宽加高的布局");
        assert!((h.app.current_width()-PW).abs()<0.1,"{provider:?} 额度页应保持原有宽度：{}",h.app.current_width());
        let expected=if provider==Provider::Claude{format!("本地记录 · {time}")}else if provider==Provider::DeepSeek{format!("CNY · {time} 更新")}else{format!("{time} 更新")};
        let status=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()==expected=>Some(t.visual_bounding_rect()),_=>None}).unwrap_or_else(||panic!("{provider:?} 缺少更新时间：{expected}"));
        assert!(status.bottom()+6.0<=H::local(0.0,h.app.expanded_height()-9.2).y,"{provider:?} 更新时间 {status:?} 应与分页圆点留出间距");
        for shape in &h.shapes{if let egui::Shape::Text(text)=&shape.shape{
            if !text.galley.text().is_empty()&&text.galley.text()!=expected&&text.visual_bounding_rect().left()>=H::local(125.0,0.0).x{
                assert!(shape.clip_rect.contains(text.visual_bounding_rect().center()),"{provider:?} 的 {} 应完整显示在面板内",text.galley.text());
                assert!(status.top()-text.visual_bounding_rect().bottom()>=8.0,"{provider:?} 的更新时间 {status:?} 应与 {} {:?} 留出独立行距",text.galley.text(),text.visual_bounding_rect());
            }
        }}
        h.app.quota.busy.insert("preview-0".into());h.frame(vec![]);
        assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text().contains(&time)&&t.galley.text().contains(if provider==Provider::Claude{"读取中"}else{"正在更新"}))),"刷新中仍须保留已有记录时间");
        h.app.quota_event(Event{id:"preview-0".into(),result:Err("连接超时".into())});h.frame(vec![]);
        assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()==format!("上次记录 · {time}"))),"{provider:?} 刷新失败后应明确旧数据时间");
        assert_eq!(h.app.quota.rows["preview-0"].as_ref().unwrap().at,at,"刷新失败不能刷新记录时间");
    }
}

#[test]
fn quota_page_navigation_tracks_the_taller_panel(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.quota_accounts(1);
    h.app.show_page(6);h.hover(H::local(300.0,60.0),0.8);
    assert!((h.hit.height()-178.0).abs()<0.2,"额度页新增的底部空间应属于命中区域");
    let dot=h.shapes.iter().find_map(|shape|match &shape.shape{
        egui::Shape::Rect(rect) if (rect.rect.width()-4.0).abs()<0.1&&(rect.rect.height()-4.0).abs()<0.1&&(rect.rect.center().y-169.0).abs()<0.8=>Some(rect.rect.center()),_=>None,
    }).expect("分页圆点应随加高的面板下移");
    h.click(dot);assert_ne!(h.app.page,6,"新增底部区域中的分页应可点击");
    h.app.show_page(6);h.hover(H::local(300.0,60.0),0.8);
    h.click(H::local(21.0,88.0));assert_eq!(h.app.page,5);
    h.hover(H::local(300.0,60.0),0.8);assert_eq!(h.app.expanded_height(),PH);
    h.click(H::local(398.0,68.0));assert_eq!(h.app.page,6);
    h.hover(H::local(300.0,60.0),0.8);
    h.click(H::local(398.0,88.0));assert_eq!(h.app.page,crate::app::CALENDAR_PAGE);
}

#[test]
fn quota_update_status_marks_previous_dates_and_never_shows_epoch_time(){
    use crate::quota::{Event,Snapshot,Window};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.quota_accounts(1);
    let at=chrono::Local::now()-chrono::Duration::days(1);
    let snapshot=Snapshot{at:at.timestamp(),windows:vec![Window{label:"本周".into(),seconds:Some(604800),remaining:44.0,reset:None,amount:None}],..Default::default()};
    h.app.quota_event(Event{id:"preview-0".into(),result:Ok(snapshot.clone())});h.app.show_page(6);h.hover(H::local(300.0,60.0),0.6);
    let expected=format!("{} 更新",at.format("%m/%d %H:%M"));
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()==expected)),"跨天记录应包含日期");
    h.app.quota_event(Event{id:"preview-0".into(),result:Ok(Snapshot{at:0,..snapshot})});h.frame(vec![]);
    assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text().contains("1970")||t.galley.text().ends_with(" 更新"))),"缺少时间时不能伪造更新时间");
}

#[test]
fn claude_local_quota_shows_the_record_time_and_does_not_invent_resets(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.quota_accounts(1);h.app.quota.config.accounts[0].provider=crate::quota::Provider::Claude;
    let at=chrono::Utc::now().timestamp()-60;h.app.quota_event(crate::quota::Event{id:"preview-0".into(),result:Ok(crate::quota::Snapshot{at,windows:vec![
        crate::quota::Window{label:"5 小时".into(),seconds:Some(18000),remaining:89.0,reset:None,amount:None},crate::quota::Window{label:"本周".into(),seconds:Some(604800),remaining:24.0,reset:None,amount:None}],..Default::default()})});
    h.app.show_page(6);let mut raster=feature_raster();let mut shapes=Vec::new();
    for _ in 0..90{
        h.t+=1.0/60.0;let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(crate::app::CANVAS_W,WIN_H))),time:Some(h.t),viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
        let env=Env{t:h.t,clock:"20:30:00".into(),date:"11月6日 周五".into(),today:"2026-11-06".into(),cursor:Some(Pos2::new(WIN_W/2.0,12.0)),..Default::default()};
        let output=h.ctx.run_ui(raw, |ui|{h.app.frame(ui,Rect::from_min_size(ui.max_rect().min,Vec2::new(WIN_W,WIN_H)),&env);});raster.update_textures(&output.textures_delta);shapes=output.shapes;raster.free_textures(&output.textures_delta);
    }
    let texts:Vec<_>=shapes.iter().filter_map(|s|match &s.shape{egui::Shape::Text(t)=>Some(t),_=>None}).collect();
    let label=texts.iter().find(|t|t.galley.text()=="Claude · 本地记录").expect("应明确标注本地来源");
    let time=chrono::DateTime::from_timestamp(at,0).unwrap().with_timezone(&chrono::Local).format("%H:%M").to_string();
    let timestamp=texts.iter().find(|t|t.galley.text()==format!("本地记录 · {time}")).expect("应显示官方缓存的实际记录时间");assert!(!label.visual_bounding_rect().intersects(timestamp.visual_bounding_rect()));assert_eq!(texts.iter().filter(|t|t.galley.text()=="重置时间未知").count(),2);
    if let Some(path)=std::env::var_os("DAOZAI_CLAUDE_LOCAL_PREVIEW"){
        raster.buf.fill([0.15,0.15,0.15,1.0]);raster.draw(&h.ctx.tessellate(shapes,2.0),2.0);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);let image=image::RgbaImage::from_raw((crate::app::CANVAS_W*2.0) as u32,(WIN_H*2.0) as u32,rgba).unwrap();image::imageops::crop_imm(&image,200,0,880,350).to_image().save(path).unwrap();
    }
}

#[test]
fn music_mascot_puts_away_the_microphone_during_notices_and_their_fade_out(){
    use crate::extras::PetState;
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.settings.pet=true;h.app.settings.island_lyrics=true;
    h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),playing:true,position:7.0,duration:120.0,..Default::default()};
    h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:05]晚风吹过了山岗\n[00:15]下一句"));
    let microphone=|h:&H|h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Circle(c)if(c.radius-2.6).abs()<0.01));
    for _ in 0..90{h.frame(vec![]);}
    assert_eq!(h.app.pet_state(),PetState::Music);assert!(microphone(&h));
    for (title,body) in [("大写锁定","已开启"),("大写锁定","已关闭"),("键盘输入语言","中文"),("系统音量","音量 60%"),("网络连接","Wi-Fi · 已连接"),("电源已连接","当前电量 80%"),("蓝牙设备","耳机")]{
        h.app.alert(title,body,5,false);
        for _ in 0..60{h.frame(vec![]);assert_eq!(h.app.pet_state(),PetState::Awake,"{title} 出现时应使用普通表情");assert!(!microphone(&h),"{title} 期间不能带着演唱道具");}
        h.t+=2.0;h.frame(vec![]);
        assert!(h.app.notice.is_none());
        assert_eq!(h.app.pet_state(),PetState::Awake,"提示淡出期间也不能提前开始演唱");assert!(!microphone(&h));
        for _ in 0..90{h.frame(vec![]);}
        assert_eq!(h.app.pet_state(),PetState::Music);assert!(microphone(&h),"提示完全结束后应恢复听歌动作");
        assert!(h.media.playing);assert!(h.app.island_lyric().is_some());
    }
    h.app.pet.react(PetState::Satisfied);h.app.alert("大写锁定","已开启",5,false);h.frame(vec![]);
    assert_eq!(h.app.pet_state(),PetState::Satisfied,"已有的喝水反馈应保留优先级");
}

#[test]
fn mascot_feedback_plays_beside_notice_and_respects_switches(){
    use crate::extras::PetState;
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.frame(vec![]);
    h.app.drink_water();h.app.alert("待办到时间了","测试提醒",4,false);
    for _ in 0..60 {h.frame(vec![]);}assert_eq!(h.app.pet_state(),PetState::Satisfied);
    assert!(h.app.notice.is_some());
    let atlas=h.ctx.tex_manager().read().allocated().find_map(|(id,meta)|(meta.name=="daozai-expressions").then_some(*id)).expect("表情图集已加载");
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Mesh(mesh) if mesh.texture_id==atlas)),"通知期间岛仔仍应可见");
    for _ in 0..240 {h.frame(vec![]);}assert_eq!(h.app.pet_state(),PetState::Awake);
    h.app.notice=None;for _ in 0..240 {h.frame(vec![]);}assert_eq!(h.app.pet_state(),PetState::Awake);
    h.app.drink_water();h.app.settings.minimal=true;h.frame(vec![]);assert!(h.app.pet.reaction.is_none());
    h.app.settings.minimal=false;h.app.settings.pet=false;h.app.drink_water();h.frame(vec![]);assert!(h.app.pet.reaction.is_none());
}

#[test]
fn bluetooth_audio_connection_takes_precedence_over_volume_notice(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for volume_already_visible in [false,true] {
        let mut h=H::new();h.frame(vec![]);
        h.app.alert("系统音量","音量 80%",5,false);
        if volume_already_visible {h.frame(vec![]);}
        h.bt=vec![crate::bt::Device{id:"audio".into(),name:"Shokz".into(),battery:Some(80),kind:crate::bt::DeviceKind::Bone,..Default::default()}];
        h.frame(vec![]);
        assert_eq!(h.app.notice.as_ref().map(|a|a.title.as_str()),Some("蓝牙设备"),"耳机连接应优先于音量提示");
        assert!(!h.app.alerts.iter().any(|a|a.title=="系统音量"),"切换耳机产生的音量提示不应延后补弹");
        h.t+=3.0;h.frame(vec![]);
        h.app.alert("系统音量","音量 60%",5,false);h.frame(vec![]);
        assert_eq!(h.app.notice.as_ref().map(|a|a.body.as_str()),Some("音量 60%"),"连接后手动调节音量应正常提示");
    }
}

#[test]
fn bluetooth_keyboard_connection_keeps_unrelated_volume_notice(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.frame(vec![]);
    h.app.alert("系统音量","音量 60%",5,false);h.frame(vec![]);
    h.bt=vec![crate::bt::Device{id:"keyboard".into(),name:"Keyboard".into(),battery:None,kind:crate::bt::DeviceKind::Keyboard,..Default::default()}];h.frame(vec![]);
    assert_eq!(h.app.notice.as_ref().map(|a|a.title.as_str()),Some("系统音量"));
    assert!(h.app.alerts.iter().any(|a|a.title=="蓝牙设备"));
}

#[test]
fn bluetooth_notices_track_multiple_devices_independently(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    let audio=crate::bt::Device{id:"audio".into(),name:"Shokz".into(),battery:None,kind:crate::bt::DeviceKind::Bone,..Default::default()};
    let keyboard=crate::bt::Device{id:"keyboard".into(),name:"QingLong 87".into(),battery:None,kind:crate::bt::DeviceKind::Keyboard,..Default::default()};
    h.bt=vec![audio.clone()];h.frame(vec![]);
    h.bt.push(keyboard.clone());h.t=3.0;h.frame(vec![]);
    let notice=h.app.notice.as_ref().unwrap();
    assert_eq!(notice.body,"QingLong 87");
    assert_eq!(notice.bluetooth,Some((crate::bt::DeviceKind::Keyboard,true)));
    h.t=7.0;h.bt=vec![keyboard];h.frame(vec![]);
    let notice=h.app.notice.as_ref().unwrap();
    assert_eq!(notice.body,"Shokz · 已断开");
    assert_eq!(notice.bluetooth,Some((crate::bt::DeviceKind::Bone,false)));
}

#[test]
fn notification_style_follows_the_current_lyric_mode_without_a_new_notice(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),playing:true,position:7.0,duration:120.0,..Default::default()};
    h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:00]晚风吹过了山岗"));
    h.app.alert("大写锁定","已开启",5,false);
    for (lyrics,playing) in [(false,true),(true,true),(true,false),(true,true),(false,true)]{
        h.app.settings.island_lyrics=lyrics;h.media.playing=playing;for _ in 0..25{h.frame(vec![]);}
        assert_eq!(h.app.compact_notices(),lyrics&&playing);
        let has_title=h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()=="大写锁定"&&t.opacity_factor>0.9));
        assert_eq!(has_title,!(lyrics&&playing),"当前通知应跟随岛上歌词的显示状态切换样式");
    }
}

#[test]
fn lyric_caps_lock_notice_keeps_one_glass_outline(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for skin in [crate::model::Skin::GlassLight,crate::model::Skin::GlassDark]{
    for shape in crate::model::IslandShape::ALL{for ppp in [1.0,1.25,1.5,2.0]{
        let mut h=H::new();h.app.settings.pet=false;h.app.settings.skin=skin;h.app.settings.island_shape=shape;h.app.settings.island_lyrics=true;h.app.settings.glass_blur=true;
        h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),playing:true,position:7.0,duration:120.0,..Default::default()};
        h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:00]晚风吹过了山岗"));
        let mut raster=crate::preview_raster::Raster::new((crate::app::CANVAS_W*ppp) as usize,(WIN_H*ppp) as usize);
        for frame in 0..360{
            h.t=frame as f64/60.0;
            if frame==60{h.app.alert("大写锁定","已开启",5,false);}if frame==105{h.app.alert("大写锁定","已关闭",5,false);}
            let env=Env{t:h.t,clock:"09:41:00".into(),media:h.media.clone(),backdrop:Some([0.94,0.95,0.97]),glass_blur:true,..Default::default()};
            let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(crate::app::CANVAS_W,WIN_H))),time:Some(h.t),viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(ppp),..Default::default()})).collect(),..Default::default()};
            let mut glass=None;
            let output=h.ctx.run_ui(raw, |ui|{glass=h.app.frame(ui,Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H)),&env).glass;});
            let contours=glass.unwrap();
            assert_eq!(contours.len(),1,"{skin:?} {shape:?} 倍率 {ppp} 第 {frame} 帧：提示与原岛应共用外轮廓，避免拼接处出现内圈");
            if shape==crate::model::IslandShape::Pill{
                let rims=output.shapes.iter().filter(|s|matches!(&s.shape,egui::Shape::Rect(r) if r.stroke.width>0.0&&r.rect.width()>50.0&&r.rect.height()>=20.0)).count();
                assert_eq!(rims,1,"胶囊连接处不能重复绘制玻璃描边");
            }
            raster.update_textures(&output.textures_delta);let primitives=h.ctx.tessellate(output.shapes,ppp);
            if ppp==1.5{if let Some(name)=match frame{45=>Some("before"),90=>Some("on"),135=>Some("off"),359=>Some("after"),_=>None}{if let Some(dest)=std::env::var_os("DAOZAI_CAPS_LOCK_PREVIEW_DIR"){
                let dest=std::path::PathBuf::from(dest);std::fs::create_dir_all(&dest).unwrap();raster.buf.fill([0.94,0.95,0.97,1.0]);raster.draw(&primitives,ppp);
                let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);let image=image::RgbaImage::from_raw(raster.w as u32,raster.h as u32,rgba).unwrap();
                image::imageops::crop_imm(&image,(140.0*ppp) as u32,0,(440.0*ppp) as u32,(80.0*ppp) as u32).to_image().save(dest.join(format!("{}-{}-{name}.png",skin.key(),shape.key()))).unwrap();
            }}}
            raster.free_textures(&output.textures_delta);
        }
        assert!(h.app.notice.is_none());assert!((h.app.current_width()-crate::app::LYRIC_BAR_W).abs()<1.0,"提示结束后应恢复原有宽度");
    }}}
}

#[test]
#[ignore="按需录制右侧通知与原岛内容同时显示的实际画面"]
fn right_notice_preview(){
    use std::io::Write;
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_RIGHT_NOTICE_PREVIEW").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    h.app.settings.pet=true;h.app.settings.island_lyrics=true;h.app.pomo.running=true;
    h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),playing:true,position:7.0,duration:120.0,..Default::default()};
    h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:00]晚风吹过了山岗\n[01:00]下一句"));
    let mut video=std::process::Command::new(std::env::var_os("DAOZAI_FFMPEG").unwrap_or_else(||"ffmpeg".into())).args(["-y","-loglevel","error","-f","rawvideo","-pix_fmt","rgba","-s","1920x405","-r","30","-i","-","-vf","crop=1440:210:105:0","-c:v","libx264","-crf","19","-pix_fmt","yuv420p"]).arg(dest.join("右侧通知演示.mp4")).stdin(std::process::Stdio::piped()).spawn().unwrap();
    let mut pipe=video.stdin.take().unwrap();let mut raster=crate::preview_raster::Raster::new(1920,405);
    for frame in 0..420{
        let t=frame as f64/30.0;
        if frame==90{h.app.alert("大写锁定","已开启",5,false);}
        if frame==240{h.app.alert("蓝牙设备","OpenMove by Shokz · 电量 80%",5,false);}
        let env=Env{t,clock:"09:41:00".into(),today:"2026-11-01".into(),date:"11月1日 周日".into(),media:h.media.clone(),..Default::default()};
        let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(crate::app::CANVAS_W,WIN_H))),time:Some(t),viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(1.5),..Default::default()})).collect(),..Default::default()};
        let output=h.ctx.run_ui(raw, |ui|{h.app.frame(ui,Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H)),&env);});
        raster.update_textures(&output.textures_delta);raster.buf.fill([0.94,0.95,0.97,1.0]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
        let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);pipe.write_all(&rgba).unwrap();
        if let Some(name)=match frame{60=>Some("原岛"),125=>Some("大小写提示"),270=>Some("蓝牙提示"),390=>Some("恢复原岛"),_=>None}{let image=image::RgbaImage::from_raw(1920,405,rgba).unwrap();image::imageops::crop_imm(&image,105,0,1440,210).to_image().save(dest.join(format!("{name}.png"))).unwrap();}
        raster.free_textures(&output.textures_delta);
    }
    drop(pipe);assert!(video.wait().unwrap().success());
}

#[test]
fn language_notice_text_is_vertically_centered() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.frame(vec![]);
    h.app.alert("键盘输入语言","英语",5,false);
    for _ in 0..60 {h.frame(vec![]);}
    h.click_notice_badge();
    fn find(shapes:&[egui::epaint::ClippedShape])->Option<Rect>{
        shapes.iter().find_map(|s|match &s.shape {
            egui::Shape::Text(text) if text.galley.text()=="英语"=>Some(text.visual_bounding_rect()),
            _=>None,
        })
    }
    let text=find(&h.shapes).expect("输入语言状态应可见");
    assert!((text.center().y-19.0).abs()<1.0,"文字应与图标垂直居中：{text:?}");
}

#[cfg(feature = "sdk-js")]
#[test]
fn bottom_page_shortcuts_follow_the_installed_plugin_and_saved_preference() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.show_page(crate::app::MUSIC_PAGE);
    assert_eq!(h.app.expanded_height(),PH);
    install_page_shortcuts_fixture(&mut h);
    assert_eq!(h.app.expanded_height(),PH,"安装后仍应等待用户启用");
    h.app.plugins.enable(SHORTCUT_FIXTURE_ID,true).unwrap();
    assert_eq!(h.app.expanded_height(),PH+24.0);
    h.app.set_page_visible(crate::app::TODO_PAGE,false);
    assert_eq!(h.app.expanded_height(),PH+24.0,"快捷切换应独立于待办模块");
    h.app.settings.show_page_shortcuts=false;
    h.app.settings.save();
    h.app=App::new(&h.ctx,Options { fetch_lyrics:false, pet_idle:1e9, liquid_prefer_dgpu_boot:true });
    assert!(h.app.plugins.active_page_shortcut_colors().is_some());
    assert_eq!(h.app.expanded_height(),PH,"重启应保留隐藏图标偏好");
    h.app.settings.show_page_shortcuts=true;
    h.app.plugins.enable(SHORTCUT_FIXTURE_ID,false).unwrap();
    assert_eq!(h.app.expanded_height(),PH,"停用后应保留原页码点布局");
}

#[cfg(feature = "__upstream_tests_off__")]
#[test]
fn frame_control_cream_startup_notice_keeps_view_action_whole() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.skin=crate::model::Skin::Cream;
    h.app.settings.island_shape=crate::model::IslandShape::Notch;
    h.app.settings.island_size=80;
    h.app.settings.render_compat=true;
    h.app.settings.pet=false;
    h.app.todos.items.push(crate::model::TodoItem{text:"窗口边界逐帧验证".into(),due:Some("2026-10-28 09:40".into()),..Default::default()});
    let action=egui::Id::unique(("card",true,"notice-action"));
    for _ in 0..120 {
        frame_control_draw(&mut h,None,vec![]);
        for part in &h.shapes {
            if let egui::Shape::Text(t)=&part.shape {
                let bounds=t.visual_bounding_rect();
                if t.galley.text()=="查看" && part.clip_rect.intersect(bounds).is_positive() {
                    assert!(part.clip_rect.contains_rect(bounds),"通知动画不能截掉查看文字");
                }
            }
        }
        if let Some(r)=h.ctx.read_response(action).filter(|r|r.interact_rect.is_positive()) {
            assert!((r.interact_rect.size()-Vec2::new(60.0,20.0)).length()<0.01,"查看按钮不能只有一部分可点击");
        }
    }
    assert!(h.app.todos.items[0].reminded,"该用例必须触发启动时已有的待办");
    let button=h.ctx.read_response(action).expect("待办通知展开后应有查看按钮");
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)
        if t.galley.text()=="查看" && s.clip_rect.contains_rect(t.visual_bounding_rect()))));
    let pos=button.interact_rect.center();
    frame_control_draw(&mut h,Some(pos),vec![egui::Event::PointerMoved(pos)]);
    for pressed in [true,false] {
        frame_control_draw(&mut h,Some(pos),vec![egui::Event::PointerButton{
            pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()
        }]);
    }
    assert_eq!(h.app.page,4,"稳定态的查看按钮仍应打开待办页");
}

#[test]
fn compact_canvas_preserves_panel_and_notice_pixels(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    fn draw(width:f32,page:Option<usize>,notice:bool)->Vec<u8>{
        let mut h=H::new();h.app.settings.island_lyrics=true;
        let media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),playing:true,duration:120.0,..Default::default()};
        h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:00]晚风吹过了山岗\n[01:00]下一句"));
        if let Some(page)=page{h.app.show_page(page);}
        let mut raster=crate::preview_raster::Raster::new(1280,270);
        let mut rgba=Vec::new();
        for frame in 0..180 {
            if notice && frame==60{h.app.alert("收到新邮件","会议通知及验证码 834921",5,true);}
            let click=(notice && (frame==90 || frame==91)).then(||Pos2::new(WIN_W/2.0+(h.app.current_width()-44.0)/2.0+26.0,15.0));
            let t=frame as f64/60.0;
            let env=Env{t,clock:"09:41:00".into(),today:"2026-10-28".into(),date:"10月28日 周三".into(),media:media.clone(),cursor:click.or_else(||page.map(|_|H::local(300.0,40.0))),..Default::default()};
            let output=h.ctx.run_ui(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(width,WIN_H))),time:Some(t),events:click.map(|pos|vec![egui::Event::PointerMoved(pos),egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed:frame==90,modifiers:Default::default()}]).unwrap_or_default(),..Default::default()}, |ui|{h.app.frame(ui,Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H)),&env);});
            raster.update_textures(&output.textures_delta);
            if [30,65,95,179].contains(&frame){
                raster.buf.fill([0.0;4]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
                let mut pixels=Vec::new();raster.to_rgba8(&mut pixels);
                if page.is_none() && notice && frame==95 {
                    if let Some(dir)=std::env::var_os("DAOZAI_GRAPHICS_PREVIEW") {let dir=std::path::PathBuf::from(dir);std::fs::create_dir_all(&dir).unwrap();image::save_buffer(dir.join(format!("canvas-{width}.png")),&pixels,1280,270,image::ColorType::Rgba8).unwrap();}
                }
                rgba.extend(pixels);
            }
        }
        rgba
    }
    for page in std::iter::once(None).chain((0..8).map(Some)) {
        for notice in [false,true] {
            assert_eq!(draw(1280.0,page,notice),draw(960.0,page,notice),"缩减透明余量不能改变页面 {page:?} 和通知 {notice} 的像素");
        }
    }
}

#[test]
fn external_notice_respects_permissions_masks_preview_and_never_reemits(){
 let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.frame(vec![]);
 h.app.receive_notification("系统音量".into(),"external.test".into(),"验证码 123456".into());assert!(h.app.alerts.is_empty());
 h.app.settings.read_notifications=true;
 h.app.receive_notification("系统音量".into(),"external.test".into(),"验证码 123456".into());
 let a=h.app.alerts.back().unwrap();assert!(!a.is_hud());assert!(!a.body.contains("123456"));assert_eq!(a.page,usize::MAX);
 assert!(h.app.history.is_empty());assert!(!h.app.pending.iter().any(|c|matches!(c,crate::app::Cmd::Notify(..))));
 h.app.tick_alerts();assert!(h.app.notice.is_some());h.app.settings.read_notifications=false;h.app.tick_alerts();assert!(h.app.notice.is_none());
 h.app.settings.read_notifications=true;h.app.settings.notification_preview=true;
 h.app.receive_notification("测试".into(),"external.test".into(),"验证码 123456，请勿泄露".into());assert!(!h.app.alerts.back().unwrap().body.contains("123456"));
 h.app.tick_alerts();h.app.t+=4.6;h.app.tick_alerts();assert!(h.app.notice.is_none());
}

#[test]
fn bluetooth_switch_clears_notices_and_restarts_with_fresh_baseline(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);
    let device=crate::bt::Device{id:"keyboard".into(),name:"Keyboard".into(),battery:None,kind:crate::bt::DeviceKind::Keyboard,..Default::default()};
    h.app.bluetooth_alert(&device,true);h.frame(vec![]);
    h.app.bluetooth_alert(&device,false);
    h.app.settings.bluetooth_notifications=false;h.frame(vec![]);
    assert!(h.app.notice.as_ref().is_none_or(|a|a.title!="蓝牙设备"));
    assert!(!h.app.alerts.iter().any(|a|a.title=="蓝牙设备"));
    h.app.bluetooth_alert(&device,true);
    assert!(!h.app.alerts.iter().any(|a|a.title=="蓝牙设备"));
    h.app.settings.save();assert!(!crate::model::Settings::load().bluetooth_notifications);
    h.bt=vec![device];h.app.settings.bluetooth_notifications=true;h.frame(vec![]);
    assert!(h.app.notice.as_ref().is_none_or(|a|a.title!="蓝牙设备"));
    h.bt.clear();h.frame(vec![]);
    assert!(h.app.notice.as_ref().is_some_and(|a|a.title=="蓝牙设备") || h.app.alerts.iter().any(|a|a.title=="蓝牙设备"));
}

#[test]
#[ignore="按需导出消息提醒与账号状态提示的实际样式"]
fn messenger_notice_status_gallery(){
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_MESSENGER_PREVIEW").expect("需指定预览目录"));
    std::fs::create_dir_all(&dest).unwrap();
    for case in 0..15{
        let mut h=H::new();h.app.settings.pet=true;h.app.settings.wechat_notifications=true;
        h.app.settings.read_notifications=true;h.app.settings.notification_preview=true;
        h.app.settings.bluetooth_notifications=true;
        let ppp=2.0;let (w,height)=(crate::app::CANVAS_W,WIN_H);
        let mut raster=crate::preview_raster::Raster::new((w*ppp) as usize,(height*ppp) as usize);
        for frame in 0..90{
            h.t=frame as f64/60.0;
            if frame==40{match case{
                0=>h.app.receive_wechat_reminder_from(100,0),
                1=>h.app.receive_notification("QQ".into(),"QQ".into(),"有新消息 · 请到 QQ 查看".into()),
                2=>{for pid in [100,200,300]{h.app.receive_wechat_reminder_from(pid,0);}h.app.alerts.clear();h.app.notice=None;h.app.bell.until=0.0;},
                3=>h.app.messenger_unavailable("QQ 账号已退出"),
                4=>h.app.messenger_unavailable("微信 账号已退出"),
                5=>h.app.messenger_unavailable("暂时无法确认此 QQ 消息的账号"),
                6=>h.app.messenger_unavailable("QQ 窗口暂时无法打开"),
                7=>{h.app.show_page(4);h.app.messenger_unavailable("QQ 账号已退出");},
                8=>h.app.alert("大写锁定","已开启",5,false),
                9=>h.app.alert("系统音量","音量 60%",5,false),
                10=>h.app.bluetooth_alert(&crate::bt::Device{id:"preview".into(),name:"耳机".into(),battery:Some(80),kind:crate::bt::DeviceKind::Headphones,..Default::default()},true),
                11=>h.app.alert("电量偏低","剩余 15% · 请连接电源",5,false),
                12=>{
                    let start=chrono::Local::now()+chrono::Duration::minutes(10);
                    h.app.meeting_alert(crate::mail::Meeting{all_day:false,title:"团队会议".into(),start:start.timestamp(),end:None,at:start.format("%m-%d %H:%M").to_string(),uid:"preview".into()},"本机日程".into(),7);
                },
                13=>h.app.alert("喝水时间到了","休息一下，喝 250 ml 水吧",2,false),
                14=>h.app.alert("待办到时间了","整理本周资料",4,false),
                _=>unreachable!(),
            }}
            let cursor=(case==7).then(||H::local(160.0,12.0));
            let env=Env{t:h.t,clock:"09:41:00".into(),today:"2026-11-08".into(),date:"11月8日 周日".into(),cursor,volume:(case==9).then_some((60,false)),media:h.media.clone(),..Default::default()};
            let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(w,height))),time:Some(h.t),focused:true,
                events:cursor.map(|p|vec![egui::Event::PointerMoved(p)]).unwrap_or_default(),
                viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(ppp),..Default::default()})).collect(),..Default::default()};
            let output=h.ctx.run_ui(raw, |ui|{
                h.app.frame(ui,Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H)),&env);
            });
            raster.update_textures(&output.textures_delta);
            if frame==89{
                raster.buf.fill([0.93,0.95,0.97,1.0]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
                let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                let image=image::RgbaImage::from_raw((w*ppp)as u32,(height*ppp)as u32,rgba).unwrap();
                image::imageops::crop_imm(&image,100,0,1560,if case==7||case==12{440}else{260}).to_image().save(dest.join(format!("{case:02}.png"))).unwrap();
            }
            raster.free_textures(&output.textures_delta);
        }
    }
}

#[test]
fn qq_expired_unidentified_notice_can_be_reopened_and_explicitly_cleared(){
    use crate::app::{Messenger,Unread};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.settings.read_notifications=true;
    let unread=Unread::of(Messenger::Qq);
    h.app.receive_notification("QQ".into(),"QQ".into(),"测试消息".into());
    for _ in 0..360{h.frame(vec![]);}assert!(h.app.notice.is_none());
    h.app.reveal_messenger_notice(unread);for _ in 0..45{h.frame(vec![]);}
    h.click_text("关闭");h.frame(vec![]);assert!(h.app.pending_messengers.is_empty());
}

#[test]
fn quota_acceptance_monthly_limit_is_visible_on_the_card() {
    use crate::quota::{Provider,Account,plans};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let snapshot=plans::parse(plans::PlanProvider::OpenCodeGo,&serde_json::json!({"usage":{"rolling":{"percent":20},"weekly":{"percent":30},"monthly":{"percent":100}}})).unwrap();
    h.app.quota.config.accounts=vec![Account{id:"preview".into(),provider:Provider::OpenCodeGo,alias:"OpenCode Go".into(),source:Default::default(),slot:None,enabled:true,pinned:false}];
    h.app.quota.config.selected="preview".into();h.app.quota.rows.insert("preview".into(),Ok(snapshot));h.app.show_page(6);h.hover(H::local(230.0,65.0),1.0);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("本月"))),"月额度已经用完，但卡片没有直接显示本月限制");
}

#[test]
fn quota_acceptance_relay_subscription_exhausted_week_is_visible() {
    use crate::quota::{Provider,Account,relay};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let snapshot=relay::parse_sub2api(&serde_json::json!({"mode":"unrestricted","isValid":true,"unit":"USD","remaining":0,"subscription":{"daily_limit_usd":10,"daily_usage_usd":2,"weekly_limit_usd":20,"weekly_usage_usd":20}})).unwrap();
    h.app.quota.config.accounts=vec![Account{id:"relay".into(),provider:Provider::Sub2Api,alias:"工作中转".into(),source:"https://relay.example".into(),slot:None,enabled:true,pinned:false}];h.app.quota.config.selected="relay".into();h.app.quota.rows.insert("relay".into(),Ok(snapshot));h.app.show_page(6);h.hover(H::local(230.0,65.0),1.0);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("每周"))),"卡片必须显示已耗尽的套餐周期");
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="0%")),"套餐剩余额度应显示百分比");
}

#[test]
fn quota_acceptance_relay_key_only_response_shows_balance_unavailable(){
    use crate::quota::{Provider,Account,relay};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let snapshot=relay::parse_new_api(&serde_json::json!({"code":true,"data":{"object":"token_usage","unlimited_quota":true,"total_used":2}})).unwrap();
    h.app.quota.config.accounts=vec![Account{id:"relay".into(),provider:Provider::NewApi,alias:"测试站点".into(),source:"https://relay.example".into(),slot:None,enabled:true,pinned:true}];
    h.app.quota.config.selected="relay".into();h.app.quota.rows.insert("relay".into(),Ok(snapshot));h.app.show_page(6);h.hover(H::local(230.0,65.0),1.0);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="余额暂不可查询")));
    assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains("不限额")||t.galley.text().contains("未设置限额"))));
}

#[test]
fn quota_acceptance_new_api_user_balance_is_visible(){
    use crate::quota::{Provider,Account,relay};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let snapshot=relay::parse_new_api_user(&serde_json::json!({"success":true,"data":{"quota":550000,"used_quota":1000000}}),&serde_json::json!({"success":true,"data":{"quota_per_unit":500000,"quota_display_type":"USD"}})).unwrap();
    h.app.quota.config.accounts=vec![Account{id:"relay-user".into(),provider:Provider::NewApi,alias:"测试站点".into(),source:"https://relay.example".into(),slot:None,enabled:true,pinned:true}];
    h.app.quota.config.selected="relay-user".into();h.app.quota.rows.insert("relay-user".into(),Ok(snapshot));h.app.show_page(6);h.hover(H::local(230.0,65.0),1.0);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()=="1.1 USD")));
    assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()=="余额暂不可查询")));
}

#[test]
fn quota_new_api_user_connection_switches_without_reusing_api_key(){
    fn draw(h:&mut H,raster:&mut crate::preview_raster::Raster,events:Vec<egui::Event>)->egui::FullOutput{
        h.t+=0.2;let output=h.ctx.run_ui(egui::RawInput{time:Some(h.t),screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(780.0,850.0))),events,..Default::default()}, |ui|{egui::CentralPanel::default().show(ui,|ui|h.app.quota_settings(ui));});
        raster.update_textures(&output.textures_delta);output
    }
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for dark in [true,false]{
        let mut h=H::new();h.ctx.set_visuals(if dark{egui::Visuals::dark()}else{egui::Visuals::light()});
        h.app.settings_open=true;h.app.quota.provider=crate::quota::Provider::NewApi;h.app.quota.connect_open=true;h.app.quota.source="https://relay.example/tenant".into();h.app.quota.api_key="synthetic-api-key".into();
        let mut raster=crate::preview_raster::Raster::new(780,850);
        let _=draw(&mut h,&mut raster,vec![]);let _=draw(&mut h,&mut raster,vec![]);let output=draw(&mut h,&mut raster,vec![]);
        let pos=output.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()=="用户 Token（账户余额）"=>Some(t.visual_bounding_rect().center()),_=>None}).expect("应提供用户 Token 连接入口");
        let _=draw(&mut h,&mut raster,vec![egui::Event::PointerMoved(pos),egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}]);
        let _=draw(&mut h,&mut raster,vec![egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}]);
        assert!(h.app.quota.relay_user_token);assert!(h.app.quota.api_key.is_empty());assert_eq!(h.app.quota.source,"https://relay.example/tenant");
        h.app.quota.relay_user_id="42".into();h.app.quota.api_key="synthetic-user-access-token".into();
        let _=draw(&mut h,&mut raster,vec![]);let output=draw(&mut h,&mut raster,vec![]);
        assert!(output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()=="用户 ID")));
        assert!(!output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text().contains("synthetic-user-access-token"))));
        if let Some(dest)=std::env::var_os("DAOZAI_NEW_API_PREVIEW"){
            raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
            let path=std::path::PathBuf::from(dest);std::fs::create_dir_all(&path).unwrap();image::save_buffer(path.join(if dark{"new-api-user-dark.png"}else{"new-api-user-light.png"}),&rgba,780,850,image::ColorType::Rgba8).unwrap();
        }
        h.app.quota_close_connection();assert!(h.app.quota.api_key.is_empty()&&h.app.quota.relay_user_id.is_empty());assert!(!h.app.quota.relay_user_token);
    }
}

#[test]
fn quota_acceptance_grouped_connections_preserve_saved_sources() {
    use crate::quota::{Provider,Account};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for provider in [Provider::ZCode,Provider::Glm,Provider::NewApi,Provider::OneApi,Provider::Sub2Api] {
        // 上游 v0.6.70：ZCode 已无本机凭据路径，重新连接旧账号时用 GLM Key 就地替换。
        let mut h=H::new();h.app.settings_open=true;h.app.quota.provider=if provider==Provider::ZCode{Provider::Glm}else{provider};h.app.quota.connect_open=true;
        let source=if provider.relay(){"https://relay.example/path"}else if provider==Provider::Glm{"global"}else{"fixture/credentials.json"};
        let account=Account{id:"existing".into(),provider,alias:"原账号".into(),source:source.into(),slot:Some("existing-reference".into()),enabled:true,pinned:false};
        h.app.quota.config.accounts=vec![account.clone()];h.app.quota.config.selected=account.id.clone();h.app.quota.connect_target=Some(account.id.clone());if provider!=Provider::ZCode{h.app.quota.source=source.into();}
        for _ in 0..3{
            let output=h.ctx.run_ui(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(780.0,850.0))),..Default::default()}, |ui|{egui::CentralPanel::default().show(ui,|ui|h.app.quota_settings(ui));});h.shapes=output.shapes;
        }
        let expected=if provider.relay(){"中转站"}else{"GLM / ZCode"};
        assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()==expected)),"应显示统一入口：{expected}");
        if provider==Provider::ZCode{
            assert_eq!(h.app.quota.provider,Provider::Glm);assert_eq!(h.app.quota.source,"cn");
            assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text().contains("请填写 Coding Plan 套餐 Key"))));
        }else{
            assert_eq!(h.app.quota.provider,provider);assert_eq!(h.app.quota.source,source);
        }
        assert_eq!(h.app.quota.config.accounts,[account]);
        if provider.relay(){assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()=="高级设置")));}
    }
}

#[test]
fn quota_glm_get_key_link_follows_region_without_submitting_the_key(){
    fn draw(h:&mut H,events:Vec<egui::Event>)->egui::FullOutput{
        h.t+=0.2;
        h.ctx.run_ui(egui::RawInput{time:Some(h.t),screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(780.0,850.0))),events,..Default::default()}, |ui|{egui::CentralPanel::default().show(ui,|ui|h.app.quota_settings(ui));})
    }
    fn click(h:&mut H,output:&egui::FullOutput,label:&str)->egui::FullOutput{
        let pos=output.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()==label=>Some(t.visual_bounding_rect().center()),_=>None}).unwrap_or_else(||panic!("找不到控件：{label}"));
        let _=draw(h,vec![egui::Event::PointerMoved(pos),egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}]);
        let _=draw(h,vec![egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}]);
        let _=draw(h,vec![]);draw(h,vec![])
    }
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for dark in [true,false]{
        let mut h=H::new();h.ctx.set_visuals(if dark{egui::Visuals::dark()}else{egui::Visuals::light()});
        h.app.settings_open=true;h.app.quota.provider=crate::quota::Provider::Glm;h.app.quota.connect_open=true;h.app.quota.source="cn".into();h.app.quota.api_key="synthetic-glm-key".into();
        let _=draw(&mut h,vec![]);let _=draw(&mut h,vec![]);let mut output=draw(&mut h,vec![]);
        for (region,url) in [("中国区","https://bigmodel.cn/coding-plan/personal/overview"),("国际区","https://z.ai/manage-apikey/apikey-list")]{
            output=click(&mut h,&output,region);h.app.pending.clear();output=click(&mut h,&output,"获取密钥");
            assert!(h.app.pending.iter().any(|cmd|matches!(cmd,crate::app::Cmd::OpenUrl(target)if target==url)));
            assert_eq!(h.app.quota.api_key,"synthetic-glm-key");assert!(h.app.quota.api_connecting.is_none());assert!(h.app.quota.config.accounts.is_empty());
        }
    }
}

#[test]
fn quota_relay_automatic_is_the_default_and_manual_types_are_hidden() {
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.settings_open=true;h.app.quota.provider=crate::quota::Provider::NewApi;h.app.quota.connect_open=true;
    for _ in 0..3{
        let output=h.ctx.run_ui(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(780.0,850.0))),..Default::default()}, |ui|{egui::CentralPanel::default().show(ui,|ui|h.app.quota_settings(ui));});h.shapes=output.shapes;
    }
    let texts=h.shapes.iter().filter_map(|s|match &s.shape{egui::Shape::Text(t)=>Some(t.galley.text()),_=>None}).collect::<Vec<_>>();
    assert!(texts.contains(&"自动识别站点类型"));assert!(texts.contains(&"高级设置"));
    assert!(!texts.contains(&"站点类型")&&!texts.contains(&"One API")&&!texts.contains(&"Sub2API"));
}

#[test]
fn quota_acceptance_period_colors_match_the_drawn_rings() {
    use crate::quota::{Accent,Account,Provider,Snapshot,Window};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let id="period-colors";
    h.app.quota.config.accounts=vec![Account{id:id.into(),provider:Provider::MiniMax,alias:"MiniMax".into(),source:Default::default(),slot:None,enabled:true,pinned:false}];
    h.app.quota.config.selected=id.into();h.app.quota.config.colors.insert(id.into(),Accent::Pink);
    let outer=egui::Color32::from_rgb(255,43,132);let inner=crate::paint::mix(outer,egui::Color32::WHITE,0.16);
    for seconds in [[None,None],[Some(18000),Some(604800)]] {
        h.app.quota.rows.insert(id.into(),Ok(Snapshot{windows:vec![
            Window{label:"当前周期".into(),seconds:seconds[0],remaining:62.0,reset:None,amount:None},
            Window{label:"本周".into(),seconds:seconds[1],remaining:35.0,reset:None,amount:None},
        ],extra:vec![Window{label:"工具".into(),seconds:None,remaining:80.0,reset:None,amount:None}],..Default::default()}));
        let output=h.ctx.run_ui(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(400.0,200.0))),..Default::default()}, |ui|{
                let c=crate::paint::Card::new(ui,Pos2::ZERO,ui.max_rect());h.app.page_quota(&c);
            });
        let expected=if seconds[0].is_none(){[inner,outer,crate::theme::GRAY]}else{[outer,inner,crate::theme::GRAY]};
        for (i,color) in expected.into_iter().enumerate(){
            let center=egui::pos2(159.0,79.0+i as f32*23.0);
            let dot=output.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Circle(c)if(c.radius-2.5).abs()<0.01&&c.center.distance(center)<0.01=>Some(c.fill),_=>None}).expect("应显示周期色点");
            assert_eq!(dot,color,"周期色点应对应实际圆环，未画入圆环的工具额度使用灰色");
        }
    }
}

#[test]
#[ignore="按需导出套餐、中转、深浅主题和连接窗口的实际界面"]
fn quota_acceptance_gallery() {
    use crate::quota::{Provider,Snapshot,Account,plans,relay};
    use serde_json::json;
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_QUOTA_PREVIEW").unwrap());std::fs::create_dir_all(&dest).unwrap();
    let providers=[Provider::OpenCodeGo,Provider::MiniMax,Provider::Glm,Provider::NewApi,Provider::OneApi,Provider::Sub2Api];
    let snapshots:Vec<Snapshot>=vec![
        plans::parse(plans::PlanProvider::OpenCodeGo,&json!({"usage":{"rolling":{"percent":25,"resetsAt":"2030-01-01T00:00:00Z"},"weekly":{"percent":50,"resetsAt":"2030-01-03T00:00:00Z"},"monthly":{"percent":100,"resetsAt":"2030-02-01T00:00:00Z"}}})).unwrap(),
        plans::parse(plans::PlanProvider::MiniMaxChina,&json!({"model_remains":[{"model_name":"general","current_interval_remaining_percent":62,"current_weekly_remaining_percent":35}]})).unwrap(),
        plans::parse(plans::PlanProvider::GlmChina,&json!({"data":{"limits":[{"type":"TOKENS_LIMIT","percentage":30,"unit":3,"number":5,"nextResetTime":1900000000000i64},{"type":"CREDIT_LIMIT","percentage":52,"unit":6,"number":1,"nextResetTime":1900604800000i64},{"type":"TIME_LIMIT","percentage":10}]}})).unwrap(),
        relay::parse_new_api(&json!({"code":true,"data":{"object":"token_usage","total_granted":500000,"total_available":250000,"total_used":250000,"unlimited_quota":false,"user_quota":{"total_available":100000,"total_used":400000}}})).unwrap(),
        relay::parse_one_api(&json!({"object":"billing_subscription","hard_limit_usd":100}),&json!({"object":"list","total_usage":2500})).unwrap(),
        relay::parse_sub2api(&json!({"mode":"unrestricted","isValid":true,"unit":"USD","remaining":0,"subscription":{"daily_limit_usd":10,"daily_usage_usd":5,"weekly_limit_usd":20,"weekly_usage_usd":20}})).unwrap(),
    ];
    for (index,provider) in providers.into_iter().enumerate() {
        let mut h=H::new();h.app.settings.pet=false;
        let a=Account{id:"preview".into(),provider,alias:provider.name().into(),source:if provider.relay(){"https://relay.example".into()}else{"cn".into()},slot:Some("synthetic-reference".into()),enabled:true,pinned:true};
        h.app.quota.config.accounts=vec![a.clone()];h.app.quota.config.selected=a.id.clone();h.app.quota.rows.insert(a.id,Ok(snapshots[index].clone()));
        h.app.show_page(6);let mut raster=feature_raster();
        shoot_feature(&mut h,&mut raster,&dest,&format!("island-{index}"),60,Some(H::local(240.0,65.0)),"2026-11-10");
    }
    for (group,indices) in [("plans",vec![0usize,1,2]),("relay",vec![3usize,4,5])] {
        for light in [false,true] {
            let mut h=H::new();h.app.settings.settings_theme=if light{crate::settings_theme::SettingsTheme::Light}else{crate::settings_theme::SettingsTheme::Dark};
            for &i in &indices {
                let id=format!("preview-{i}");h.app.quota.config.accounts.push(Account{id:id.clone(),provider:providers[i],alias:providers[i].name().into(),source:if providers[i].relay(){"https://relay.example".into()}else{"cn".into()},slot:Some("synthetic-reference".into()),enabled:true,pinned:true});
                h.app.quota.rows.insert(id.clone(),Ok(snapshots[i].clone()));if h.app.quota.config.selected.is_empty(){h.app.quota.config.selected=id;}
            }
            h.app.settings_tab=11;h.app.open_settings();h.ctx.set_embed_viewports(false);
            let size=egui::vec2(780.0,1080.0);let ppp=1.25;let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();
            egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{let id=viewport.ids.this;let raw=egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,size)),viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(ppp),focused:Some(true),..Default::default()})).collect(),focused:true,..Default::default()};*capture.lock().unwrap()=Some(ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui)));});
            let mut raster=crate::preview_raster::Raster::new((size.x*ppp)as usize,(size.y*ppp)as usize);
            for f in 0..5{
                let root=h.ctx.run_ui(egui::RawInput{viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(ppp),..Default::default()})).collect(),..Default::default()}, |ui| h.app.settings_ui(ui.ctx(),false));
                raster.update_textures(&root.textures_delta);let child=output.lock().unwrap().take().unwrap();raster.update_textures(&child.textures_delta);
                if f==4{raster.buf.fill([0.1,0.1,0.11,1.0]);raster.draw(&h.ctx.tessellate(child.shapes,child.pixels_per_point),child.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);image::save_buffer(dest.join(format!("settings-{group}-{}.png",if light{"light"}else{"dark"})),&rgba,(size.x*ppp)as u32,(size.y*ppp)as u32,image::ColorType::Rgba8).unwrap();}
                raster.free_textures(&root.textures_delta);raster.free_textures(&child.textures_delta);
            }
        }
    }
    for (i,provider) in providers.into_iter().enumerate() {
        let mut h=H::new();h.app.quota.provider=provider;h.app.quota.connect_open=true;
        h.app.settings.settings_theme=crate::settings_theme::SettingsTheme::Dark;h.app.settings_tab=11;h.app.open_settings();h.ctx.set_embed_viewports(false);
        let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();
        egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{let id=viewport.ids.this;*capture.lock().unwrap()=Some(ctx.run_ui(egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(690.0,600.0))),viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(1.5),focused:Some(true),..Default::default()})).collect(),..Default::default()}, |ui| (viewport.viewport_ui_cb)(ui)));});
        let mut raster=crate::preview_raster::Raster::new(1035,900);
        for f in 0..5{
            let root=h.ctx.run_ui(Default::default(), |ui| h.app.settings_ui(ui.ctx(),false));raster.update_textures(&root.textures_delta);let child=output.lock().unwrap().take().unwrap();raster.update_textures(&child.textures_delta);
            if f==4{raster.buf.fill([0.1,0.1,0.11,1.0]);raster.draw(&h.ctx.tessellate(child.shapes,child.pixels_per_point),child.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);image::save_buffer(dest.join(format!("connect-{i}.png")),&rgba,1035,900,image::ColorType::Rgba8).unwrap();}
            raster.free_textures(&root.textures_delta);raster.free_textures(&child.textures_delta);
        }
    }
    let images:Vec<_>=(0..6).map(|i|image::open(dest.join(format!("island-{i}.png"))).unwrap().to_rgba8()).collect();
    let width=images.iter().map(|i|i.width()).max().unwrap();let height=images.iter().map(|i|i.height()).max().unwrap();
    let mut sheet=image::RgbaImage::from_pixel(width*2,height*3,image::Rgba([18,20,26,255]));
    for (i,img) in images.iter().enumerate(){image::imageops::replace(&mut sheet,img,((i%2)as u32*width)as i64,((i/2)as u32*height)as i64);}sheet.save(dest.join("island-overview.png")).unwrap();
}

/// 上游 v0.6.70 回归：2.4G 接收器由 Env.receivers 提供，必须并入无线设备页列表。
/// 即使关掉了"蓝牙连接提示"，设备列表也要同步——之前本地在提前返回前漏掉这段，
/// 表现为接收器实际连着，岛上却显示未连接。
#[test]
fn wireless_devices_include_plugin_receivers_regardless_of_connection_alerts() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.visible_pages[crate::app::BLUETOOTH_PAGE]=true;
    h.app.settings.bluetooth_notifications=false;
    h.receivers.push(crate::bt::Device {
        id:"usb:test".into(), name:"罗技 Bolt 接收器".into(),
        kind:crate::bt::DeviceKind::Receiver24G, connected:true, ..Default::default()
    });
    h.frame(vec![]);
    assert!(h.app.wireless_devices.iter().any(|d|d.id=="usb:test"),
        "插件提供的 2.4G 接收器必须出现在 wireless_devices 中");
}

#[test]
fn banner_only_download_notice_does_not_count_as_active_download() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    let mut notice = crate::island_status::Status {
        id: "dl-done-1".into(), text: "下载完成 · a.zip".into(), detail: String::new(),
        seconds: 5.0, progress: None, color: "green".into(), click: String::new(),
        priority: 0, ttl: 0.0, icon: String::new(), badge: None, banner_only: true, paused: false,
    };
    h.app.status_live = vec![notice.clone()];
    assert!(!h.app.download_active(), "终态横幅不应让浏览器常驻下载模式一直开着");
    notice.banner_only = false;
    h.app.status_live = vec![notice];
    assert!(h.app.download_active());
}

#[test]
fn maa_status_uses_capsule_without_id_special_case(){
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    h.app.settings.show_performance=true;
    h.app.settings.performance_bar=crate::performance::BarStyle::Custom;
    h.app.settings.performance_metrics=511;
    let maa=crate::island_status::Status {
        id:"maa".into(),text:"MAA · 信用收支 · 很长很长的任务名称".into(),
        detail:"1/2 个任务".into(),seconds:15.0,progress:None,color:"blue".into(),
        click:String::new(),priority:5,ttl:f64::MAX,icon:String::new(),badge:None,
        banner_only:false,paused:false,
    };
    h.app.maa.status=Some(maa.clone());
    assert!(!App::status_ring_mode(&maa),"MAA 不应再有 id 特例");
    assert!(h.app.status_total_width()>App::STATUS_RING_W,"预算够时 MAA 也应显示胶囊，不再恒为圆环");
}

#[test]
fn status_capsules_use_indexed_red_green_blue_tints(){
    let _g = ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h = H::new();
    let make=|id:&str,text:&str| crate::island_status::Status {
        id:id.into(), text:text.into(), detail:String::new(), seconds:0.0, progress:None,
        color:"blue".into(), click:String::new(), priority:1, ttl:0.0, icon:String::new(),
        badge:None, banner_only:false, paused:false,
    };
    h.app.status_live=vec![make("ext-1","状态一"),make("ext-2","状态二"),make("ext-3","状态三")];
    h.frame(vec![]);
    for tint in [
        egui::Color32::from_rgba_unmultiplied(242,96,96,56),
        egui::Color32::from_rgba_unmultiplied(96,224,136,56),
        egui::Color32::from_rgba_unmultiplied(96,178,250,56),
    ] {
        assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Rect(r)
            if r.fill==tint && r.rect.width()>18.0 && r.rect.height()>6.0)),
            "三条状态胶囊应依次使用淡红/淡绿/淡蓝底色");
    }
    for text in ["状态一","状态二","状态三"] {
        assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==text)),
            "胶囊图标后仍应显示具体内容：{text}");
    }
    let first_chip=h.shapes.iter().find_map(|s|match &s.shape {
        egui::Shape::Rect(r) if r.fill==egui::Color32::from_rgba_unmultiplied(242,96,96,56) => Some(r.rect),
        _=>None,
    }).unwrap();
    let first_text=h.shapes.iter().find_map(|s|match &s.shape {
        egui::Shape::Text(t) if t.galley.text()=="状态一" => Some(t.visual_bounding_rect()),
        _=>None,
    }).unwrap();
    assert!(first_text.left()-first_chip.left()>5.0,"图标应占据胶囊内部最前面，文字排在它后面");
}
