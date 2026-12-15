//! calendar 相关 UI 测试。
use super::*;

#[test]
fn changing_qq_metadata_cannot_spawn_lyrics_workers_while_one_is_running(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let (release,wait)=std::sync::mpsc::channel();
    let worker=std::thread::spawn(move||{let _=wait.recv();});
    let id=worker.thread().id();h.app.ly_worker=Some(worker);
    h.app.opts.fetch_lyrics=true;h.app.settings.island_lyrics=true;
    for step in 0..1440 {
        h.media=crate::smtc::NowPlaying{source:"QQMusic.exe".into(),title:format!("歌曲{}",step%2),artist:"歌手".into(),duration:120.0,playing:true,..Default::default()};
        h.t=step as f64*0.25;h.frame(vec![]);
        assert_eq!(h.app.ly_worker.as_ref().unwrap().thread().id(),id,"旧请求未结束时不得另开取词线程");
        assert!(h.app.ly.rx.is_none(),"不能为抖动的歌曲堆积请求");
    }
    release.send(()).unwrap();h.app.ly_worker.take().unwrap().join().unwrap();
}

#[test]
fn editing_local_calendar_clears_outdated_reminders() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for reschedule in [false,true] {
        let mut h=H::new();
        let mut draft=crate::local_calendar::Draft::new(chrono::Local::now().date_naive()+chrono::Duration::days(1));
        draft.title="原日程".into();
        let entry=draft.entry().unwrap();
        h.app.calendar.local=vec![entry.clone()];
        h.app.alert("专注计时","休息",1,false);
        h.frame(vec![]);
        h.app.meeting_alert(entry.event.clone(),"本机日程".into(),7);
        let mut other=entry.event.clone();other.uid="另一日程".into();
        h.app.meeting_alert(other,"本机日程".into(),7);
        h.app.open_calendar_editor(Some(&entry.event.uid));
        let draft=h.app.calendar.draft.as_mut().unwrap();
        if reschedule {
            let day=(chrono::Local::now().date_naive()+chrono::Duration::days(2)).to_string();
            draft.start_date=day.clone();draft.end_date=day;
        } else {draft.reminder=None;}
        h.app.save_calendar_editor();
        assert!(h.app.calendar.draft.is_none());
        assert!(!h.app.notice.as_ref().is_some_and(|a|a.meeting.as_ref().is_some_and(|(m,_)|m.uid==entry.event.uid)),"修改后不能继续显示旧提醒");
        assert!(!h.app.alerts.iter().any(|a|a.meeting.as_ref().is_some_and(|(m,_)|m.uid==entry.event.uid)),"修改后不能弹出排队中的旧提醒");
        assert!(h.app.alerts.iter().any(|a|a.meeting.as_ref().is_some_and(|(m,_)|m.uid=="另一日程")));
    }
}

#[test]
fn meeting_notice_can_close_without_deleting_event_or_other_reminders(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.frame(vec![]);
    let event=crate::mail::Meeting{all_day:false,title:"当前会议".into(),start:chrono::Local::now().timestamp()+600,end:None,at:String::new(),uid:"dismiss-current".into()};
    h.app.calendar.events.push(event.clone());
    h.app.mail.fired.insert(crate::calendar::dedupe_key(&event));
    h.app.meeting_alert(event,"飞书".into(),7);
    h.app.meeting_alert(crate::mail::Meeting{all_day:false,title:"下一场会议".into(),start:chrono::Local::now().timestamp()+1200,end:None,at:String::new(),uid:"dismiss-next".into()},"钉钉".into(),7);
    for _ in 0..45{h.frame(vec![]);}
    let page=h.app.page;
    let button=h.ctx.read_response(egui::Id::unique(("card",true,"meeting-dismiss"))).expect("会议提醒必须有关闭按钮").rect;
    h.click(button.center());
    assert!(h.app.notice.is_none());assert_eq!(h.app.page,page);
    assert_eq!(h.app.calendar.events.len(),1,"关闭提醒不能删除日程");
    h.frame(vec![]);
    assert_eq!(h.app.notice.as_ref().unwrap().meeting.as_ref().unwrap().0.uid,"dismiss-next");
}

#[test]
fn calendar_hides_ended_events_and_keeps_all_day_out_of_featured_card() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let day=chrono::NaiveDate::from_ymd_opt(2026,10,28).unwrap();
    let at=|hour|day.and_hms_opt(hour,0,0).unwrap().and_local_timezone(chrono::Local).earliest().unwrap().timestamp();
    h.app.calendar.view.day=day;h.app.calendar.view.month=crate::calendar::month_start(day);h.app.calendar.view.loaded=Some(h.app.calendar.view.month);
    h.app.calendar.view.events=vec![
        crate::mail::Meeting{uid:"all-day".into(),title:"全天安排".into(),start:at(0),end:None,all_day:true,at:String::new()},
        crate::mail::Meeting{uid:"past".into(),title:"过去的安排".into(),start:at(7),end:Some(at(8)),all_day:false,at:String::new()},
        crate::mail::Meeting{uid:"future".into(),title:"下一场安排".into(),start:at(11),end:Some(at(12)),all_day:false,at:String::new()},
    ];
    h.app.open_calendar(None);h.hover(H::local(300.0,40.0),1.0);
    let contains=|h:&H,text:&str|h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(t) if t.galley.text()==text));
    assert!(!contains(&h,"过去的安排"));assert!(contains(&h,"全天安排"));
    assert!(h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(t) if t.galley.text()=="11:00" && t.galley.job.sections[0].format.font_id.size>=23.0)));
    h.click(H::local(270.0,43.0));h.frame(vec![]);assert!(contains(&h,"过去的安排"));
    h.click(H::local(270.0,43.0));h.frame(vec![]);assert!(!contains(&h,"过去的安排"));
}

#[test]
fn local_calendar_failed_save_keeps_draft_and_does_not_change_events() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    std::fs::create_dir_all(crate::model::config_dir().join("local-calendar.json")).unwrap();
    h.app.open_calendar_editor(None);h.app.calendar.draft.as_mut().unwrap().title="不能丢失的草稿".into();
    h.app.save_calendar_editor();
    assert!(h.app.calendar.local.is_empty());let draft=h.app.calendar.draft.as_ref().unwrap();
    assert_eq!(draft.title,"不能丢失的草稿");assert!(!draft.error.is_empty());
}

#[test]
#[ignore="按需测量 ICS 导入后日历页的绘制耗时"]
fn imported_ics_calendar_frame_cost() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for (count,same_day) in [(0,false),(100,false),(1000,false),(1000,true),(5000,true)] {
        let mut h=H::new();h.app.settings.pet=false;
        let start=chrono::Local::now().date_naive().and_hms_opt(12,0,0).unwrap().and_local_timezone(chrono::Local).earliest().unwrap().with_timezone(&chrono::Utc);
        let mut ics=String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
        for index in 0..count {
            let at=start+chrono::Duration::days(if same_day {0} else {index%365});
            ics.push_str(&format!("BEGIN:VEVENT\r\nUID:import-{index}\r\nSUMMARY:导入日程 {index}\r\nDTSTART:{}\r\nDTEND:{}\r\nEND:VEVENT\r\n",at.format("%Y%m%dT%H%M%SZ"),(at+chrono::Duration::hours(1)).format("%Y%m%dT%H%M%SZ")));
        }
        ics.push_str("END:VCALENDAR\r\n");
        let at=std::time::Instant::now();h.app.import_ics(&[("sample.ics".into(),ics)]);let import=at.elapsed();
        assert_eq!(h.app.calendar.local.len(),count as usize);
        h.app.open_calendar(None);h.hover(H::local(300.0,40.0),0.2);
        let at=std::time::Instant::now();for _ in 0..3 {h.frame(vec![]);}let frames=at.elapsed()/3;
        h.app.show_page(0);h.hover(H::local(300.0,40.0),0.2);
        let at=std::time::Instant::now();for _ in 0..3 {h.frame(vec![]);}let other=at.elapsed()/3;
        println!("count={count} same_day={same_day} import_ms={:.2} calendar_frame_ms={:.2} other_frame_ms={:.2}",import.as_secs_f64()*1000.0,frames.as_secs_f64()*1000.0,other.as_secs_f64()*1000.0);
    }
}

#[test]
fn ics_import_preserves_recurring_overnight_and_all_day_events_on_reimport() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let day=chrono::Local::now().date_naive();
    let utc=|hour,minute|day.and_hms_opt(hour,minute,0).unwrap().and_local_timezone(chrono::Local).earliest().unwrap().with_timezone(&chrono::Utc);
    let start=utc(12,0);let overnight=utc(23,30);
    let ics=format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:daily\r\nSUMMARY:每日安排\r\nDTSTART:{}\r\nDTEND:{}\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:overnight\r\nSUMMARY:跨夜安排\r\nDTSTART:{}\r\nDTEND:{}\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:all-day\r\nSUMMARY:两天休假\r\nDTSTART;VALUE=DATE:{}\r\nDTEND;VALUE=DATE:{}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",start.format("%Y%m%dT%H%M%SZ"),(start+chrono::Duration::hours(1)).format("%Y%m%dT%H%M%SZ"),overnight.format("%Y%m%dT%H%M%SZ"),(overnight+chrono::Duration::hours(1)).format("%Y%m%dT%H%M%SZ"),day.format("%Y%m%d"),(day+chrono::Duration::days(2)).format("%Y%m%d"));
    let files=vec![("sample.ics".into(),ics)];
    h.app.import_ics(&files);assert_eq!(h.app.calendar.local.len(),5);
    h.app.import_ics(&files);assert_eq!(h.app.calendar.local.len(),5,"重复导入应跳过已有日程");
    h.app.calendar.local=crate::local_calendar::load().unwrap();
    assert_eq!(h.app.calendar_entries(day).len(),3);
    assert_eq!(h.app.calendar_entries(day+chrono::Duration::days(1)).len(),3);
    assert_eq!(h.app.calendar_entries(day+chrono::Duration::days(2)).len(),1);
    assert!(h.app.calendar_entries(day+chrono::Duration::days(3)).is_empty());
}

#[test]
fn calendar_month_errors_remain_visible_until_retry_or_month_change(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let cfg=crate::calendar::Config{provider:crate::calendar::Provider::WeCom,username:"test".into(),href:None,server:None};
    crate::calendar::save_config(&cfg).unwrap();h.app.calendar=crate::app::CalendarState::load();
    h.app.request_calendar_month(true);h.app.pending.clear();
    let month=h.app.calendar.view.month;
    h.app.calendar_event(crate::calendar::Event::MonthLoaded{config:cfg,month,result:Err("日程时间无法解析".into())});
    h.app.request_calendar_month(false);
    assert!(!h.app.calendar.view.loading,"失败后不能逐帧重试，覆盖错误状态");
    assert!(h.app.pending.is_empty());
    h.app.request_calendar_month(true);
    assert!(h.app.calendar.view.loading,"用户手动重试应立即生效");
}

#[test]
fn switching_music_source_discards_previous_lyrics() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.media=crate::smtc::NowPlaying{source:"cloudmusic.exe".into(),title:"Track".into(),artist:"Artist".into(),duration:120.0,..Default::default()};
    h.frame(vec![]);
    for source in ["QQMusic.exe","cloudmusic.exe","汽水音乐","KuGou.exe","QQMusic.exe"] {
        h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:01]旧来源歌词"));
        h.media.source=source.into();
        h.frame(vec![]);
        assert!(h.app.ly.lyrics.is_none(),"切换到 {source} 后必须重新选择歌词来源");
    }
}

#[test]
fn closing_a_player_then_starting_native_netease_restores_music_and_lyrics(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.app.settings.island_lyrics=true;
    h.media=crate::smtc::NowPlaying{source:"SodaMusic.exe".into(),title:"旧歌曲".into(),artist:"歌手".into(),playing:true,duration:120.0,..Default::default()};h.frame(vec![]);
    h.app.set_lyrics("旧歌曲","歌手",120.0,crate::lyrics::parse_lrc("[00:01]旧歌词"));
    h.media=Default::default();h.frame(vec![]);assert!(h.app.player.now.title.is_empty());assert!(h.app.ly.lyrics.is_none());
    h.media=crate::smtc::NowPlaying{source:"cloudmusic.exe".into(),song_id:Some(123),title:"新歌曲".into(),artist:"歌手".into(),playing:true,position:7.0,duration:120.0,..Default::default()};h.frame(vec![]);
    h.app.set_lyrics("新歌曲","歌手",120.0,crate::lyrics::parse_lrc("[00:05]新歌词\n[00:10]下一句"));h.frame(vec![]);
    assert_eq!(h.app.player.now.title,"新歌曲");assert_eq!(h.app.island_lyric().map(|(_,line)|line),Some("新歌词"));
    h.media.song_id=Some(124);h.frame(vec![]);assert!(h.app.ly.lyrics.is_none(),"歌名相同但歌曲 ID 不同仍需重新取词");
}

#[test]
fn kugou_external_seek_updates_lyrics_in_both_directions(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.settings.island_lyrics=true;
    h.media=crate::smtc::NowPlaying{source:"KuGou.exe".into(),title:"Track".into(),artist:"Artist".into(),duration:120.0,playing:true,..Default::default()};
    h.frame(vec![]);
    h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:00]开头\n[00:30]中段\n[01:00]后段"));
    for (position,line) in [(65.0,"后段"),(10.0,"开头"),(35.0,"中段")] {
        h.media.position=position;h.media.sampled_at=Some(std::time::Instant::now());h.frame(vec![]);
        assert_eq!(h.app.island_lyric().map(|(_,text)|text),Some(line),"酷狗跳转后应立即切换到对应歌词");
    }
}

#[test]
fn music_clients_keep_lyrics_across_two_repeat_cycles(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for source in ["kugou","QQMusic.exe","cloudmusic.exe","汽水音乐","Spotify.exe","kwmusic.exe"] {
        let mut h=H::new();h.app.settings.island_lyrics=true;
        h.media=crate::smtc::NowPlaying{source:source.into(),title:"循环测试".into(),artist:"歌手".into(),duration:120.0,playing:true,..Default::default()};
        h.frame(vec![]);h.app.set_lyrics("循环测试","歌手",120.0,crate::lyrics::parse_lrc("[00:00]开头\n[00:05]第一段\n[01:50]尾声"));
        for (position,line) in [(119.0,"尾声"),(0.0,"开头"),(8.0,"第一段"),(119.0,"尾声"),(0.0,"开头"),(8.0,"第一段")] {
            h.media.position=position;h.media.sampled_at=Some(std::time::Instant::now());h.frame(vec![]);
            assert_eq!(h.app.island_lyric().map(|(_,text)|text),Some(line),"{source} 第二、三遍也必须显示相应歌词");
        }
    }
}

#[test]
fn failed_lyrics_can_be_retried_from_the_music_page(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.island_lyrics=true;
    h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),duration:120.0,..Default::default()};
    h.app.ly.key="Track|Artist|120".into();
    h.app.ly.error=Some(crate::lyrics::FetchError::Unavailable("HTTP 502".into()));
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="暂未获取歌词，请重试")),"展开内应保留歌词错误提示");
    h.click(H::local(310.0,68.0));
    assert!(h.app.ly.key.is_empty(),"点击错误提示后应允许重新请求当前歌曲");
}

#[test]
fn music_lyrics_show_in_a_separate_right_column() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),position:7.0,duration:120.0,..Default::default()};
    h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:01]上一句\n[00:05]当前歌词\n[00:10]下一句"));
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);
    let current=h.shapes.iter().find_map(|shape|match &shape.shape {
        egui::Shape::Text(text) if text.galley.text()=="当前歌词"=>Some(text.pos),_=>None,
    }).expect("展开页应显示同步歌词");
    assert!(current.x>=H::local(243.0,0.0).x,"歌词必须位于播放器右侧");
    let title=h.shapes.iter().find_map(|shape|match &shape.shape {
        egui::Shape::Text(text) if text.galley.text()=="Track"=>Some(text.pos),_=>None,
    }).unwrap();
    assert!(title.x<H::local(233.0,0.0).x);
    h.click(H::local(74.0,118.0));
    assert!(!h.app.show_lyrics);
    h.frame(vec![]);
    assert!(!h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(text) if text.galley.text()=="当前歌词")));
}

#[test]
fn disabling_lyrics_disconnects_pending_workers(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.media=crate::smtc::NowPlaying{source:"KuGou.exe".into(),title:"测试歌曲".into(),artist:"歌手".into(),..Default::default()};
    h.frame(vec![]);h.app.opts.fetch_lyrics=true;
    h.app.show_lyrics=false;h.app.settings.island_lyrics=false;
    h.app.ly.key="测试歌曲|歌手|0".into();h.app.ly.loading=true;
    let (network,rx)=std::sync::mpsc::channel();h.app.ly.rx=Some(rx);
    let (native,rx)=std::sync::mpsc::channel();h.app.ly.native_rx=Some(rx);
    h.frame(vec![]);
    assert!(native.send(None).is_err(),"关闭歌词后应停止本机轮询");
    assert!(network.send(Err(crate::lyrics::FetchError::NotFound)).is_err());
    assert!(h.app.ly.key.is_empty(),"再次开启时应能重新加载歌词");
}

#[test]
fn late_native_lyrics_bypass_pending_network_for_both_clients(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for source in ["KuGou.exe","SodaMusic.exe"] {
        let mut h=H::new();
        h.media=crate::smtc::NowPlaying{source:source.into(),title:"测试歌曲".into(),artist:"歌手".into(),..Default::default()};
        h.frame(vec![]);h.app.opts.fetch_lyrics=true;h.app.show_lyrics=true;
        h.app.ly.key="测试歌曲|歌手|0".into();h.app.ly.loading=true;
        let (network,rx)=std::sync::mpsc::channel();h.app.ly.rx=Some(rx);
        let (native,rx)=std::sync::mpsc::channel();h.app.ly.native_rx=Some(rx);
        native.send(Some(crate::lyrics::parse_lrc("[00:01.00]本机歌词"))).unwrap();h.frame(vec![]);
        assert!(!h.app.ly.loading,"本机歌词不能等待在线请求结束");
        assert_eq!(h.app.ly.lyrics.as_ref().unwrap().lines[0].text,"本机歌词");
        assert!(network.send(Err(crate::lyrics::FetchError::NotFound)).is_err(),"迟到的网络结果必须丢弃");
    }
}

#[test]
fn kugou_fallback_waits_for_late_native_lyrics(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.media=crate::smtc::NowPlaying{source:"kugou".into(),title:"测试歌曲".into(),artist:"歌手".into(),position:22.8,..Default::default()};
    h.frame(vec![]);h.app.opts.fetch_lyrics=true;h.app.show_lyrics=true;h.app.ly.key="测试歌曲|歌手|0".into();
    let (tx,rx)=std::sync::mpsc::channel();h.app.ly.rx=Some(rx);
    tx.send(Ok((crate::lyrics::parse_lrc("[00:23.930]测试歌词"),true))).unwrap();h.frame(vec![]);
    assert!(h.app.ly.retry_at.is_some(),"临时通用歌词必须继续等待迟到的酷狗原生歌词");
    h.t=h.app.ly.retry_at.unwrap()+0.1;h.frame(vec![]);
    assert_eq!(h.app.ly.lyrics.as_ref().unwrap().lines[0].t,23.930,"接回原生歌词期间不能清空现有歌词");assert!(!h.app.ly.loading);
    let (tx,rx)=std::sync::mpsc::channel();h.app.ly.rx=Some(rx);
    tx.send(Ok((crate::lyrics::parse_lrc("[00:22.991]测试歌词"),false))).unwrap();h.frame(vec![]);
    assert!((h.app.ly.lyrics.as_ref().unwrap().lines[0].t-22.991).abs()<0.001);assert!(h.app.ly.retry_at.is_none(),"接回原生歌词后应停止重查");
}

#[test]
fn kugou_missing_lyrics_rechecks_late_cache_without_flashing_loading() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.media=crate::smtc::NowPlaying{source:"kugou".into(),title:"不存在的测试歌曲".into(),artist:"测试歌手".into(),duration:120.0,..Default::default()};
    h.frame(vec![]);h.app.opts.fetch_lyrics=true;h.app.show_lyrics=true;
    h.app.ly.key="不存在的测试歌曲|测试歌手|120".into();
    let (tx,rx)=std::sync::mpsc::channel();h.app.ly.rx=Some(rx);
    tx.send(Err(crate::lyrics::FetchError::NotFound)).unwrap();h.frame(vec![]);
    let retry=h.app.ly.retry_at.expect("酷狗尚未写入缓存时仍需自动检查");
    assert!((retry-h.t-5.0).abs()<0.001);
    // 歌词通道全进程只有 1 个名额，前面测试的歌词线程可能还在查网络；占着时这一帧会直接跳过。
    let until=std::time::Instant::now()+std::time::Duration::from_secs(20);
    while crate::resources::LYRICS.active()>0 && std::time::Instant::now()<until{std::thread::sleep(std::time::Duration::from_millis(10));}
    assert_eq!(crate::resources::LYRICS.active(),0,"歌词名额被其他测试长期占用");
    h.t=retry+0.1;h.frame(vec![]);
    assert!(!h.app.ly.loading,"检查本机缓存不能反复闪出加载提示");
    assert_eq!(h.app.ly.error,Some(crate::lyrics::FetchError::NotFound));
    let (tx,rx)=std::sync::mpsc::channel();h.app.ly.rx=Some(rx);
    tx.send(Ok((crate::lyrics::parse_lrc("[00:01.00]迟到的原生歌词"),false))).unwrap();h.frame(vec![]);
    assert!(h.app.ly.lyrics.is_some());assert!(h.app.ly.error.is_none());assert!(h.app.ly.retry_at.is_none());
}

#[test]
fn music_lyrics_keep_syncing_when_only_the_collapsed_lyrics_are_enabled() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.opts.fetch_lyrics=true;h.app.show_lyrics=false;h.app.settings.island_lyrics=true;
    h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),position:7.0,duration:120.0,playing:true,..Default::default()};
    let (tx,rx)=std::sync::mpsc::channel();
    h.app.ly.key="Track|Artist|120".into();h.app.ly.loading=true;h.app.ly.rx=Some(rx);
    tx.send(Ok((crate::lyrics::parse_lrc("[00:05]当前歌词\n[00:10]下一句"),false))).unwrap();
    h.frame(vec![]);
    assert!(!h.app.ly.loading);
    assert_eq!(h.app.island_lyric().map(|(_,line)|line),Some("当前歌词"));
    h.media.position=12.0;h.frame(vec![]);
    assert_eq!(h.app.island_lyric().map(|(_,line)|line),Some("下一句"));
}

#[test]
fn music_lyrics_respect_the_switch_and_do_not_show_stale_or_unsynced_lines() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.minimal=true;h.app.settings.island_lyrics=true;
    h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),position:7.0,duration:120.0,playing:true,..Default::default()};
    h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:05]当前歌词"));
    for _ in 0..90 {h.frame(vec![]);}
    assert!(h.region.height()>30.0,"主动开启岛上歌词后应可在收起状态阅读");
    h.app.settings.island_lyrics=false;
    for _ in 0..90 {h.frame(vec![]);}
    assert!(h.app.island_lyric().is_none() && h.region.height()<20.0);
    h.app.settings.island_lyrics=true;
    h.media.title="Another track".into();h.frame(vec![]);
    assert!(h.app.island_lyric().is_none(),"换歌后不能显示上一首的歌词");
    h.app.set_lyrics("Another track","Artist",120.0,crate::lyrics::from_plain("没有时间戳的歌词"));h.frame(vec![]);
    assert!(h.app.island_lyric().is_none(),"不能将纯文本歌词伪装成当前句");
}

#[test]
fn wheel_overflowing_todos_stay_at_both_edges(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    for count in [4,8]{
        h.app.todos.items=(0..count).map(|i|crate::model::TodoItem{text:format!("任务 {i}"),..Default::default()}).collect();
        h.app.todo_first=0;h.app.show_page(4);
        let last=count-3;
        for (delta,first) in [(40.0_f32,0),(-40.0,1),(-400.0,last),(-40.0,last),(40.0,last-1),(400.0,0),(40.0,0)]{
            h.hover(H::local(300.0,60.0),0.3);
            for _ in 0..(delta.abs() as usize/40){h.wheel(delta.signum()*40.0);}
            assert_eq!(h.app.page,4,"待办溢出后滚动到首尾都不应翻页，条数 {count}");
            assert_eq!(h.app.todo_first,first);
        }
        for (delta,page) in [(-40.0,5),(40.0,3)]{
            h.app.show_page(4);h.hover(H::local(100.0,60.0),0.3);h.wheel(delta);
            assert_eq!(h.app.page,page,"待办列表外仍应允许滚轮翻页");
        }
    }
}

#[test]
fn empty_todo_draft_can_be_cancelled_by_clicking_elsewhere(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for text in ["","   "]{
        let mut h=H::new();h.app.todos.items=vec![crate::model::TodoItem{text:"保留任务".into(),due:None,done_on:None,reminded:false,..Default::default()}];h.app.todos.save();
        h.app.show_page(4);h.hover(H::local(300.0,60.0),1.0);h.click(H::local(348.0,43.0));
        assert!(h.app.adding,"点击添加后应保留空白输入框");
        if !text.is_empty(){h.frame(vec![egui::Event::Text(text.into())]);}
        h.cmds.clear();h.click(H::local(65.0,60.0));
        assert!(!h.app.is_editing(),"空白草稿点击岛内其他位置应退出");
        assert!(h.app.buf.is_empty());assert_eq!(h.app.todos.items.len(),1);assert_eq!(h.app.todos.items[0].text,"保留任务");
        assert_eq!(crate::model::TodoList::load().items.len(),1,"不能保存空白待办");
        h.hover(H::local(65.0,60.0),0.3);
        assert!(!h.cmds.iter().any(|cmd|matches!(cmd,crate::app::Cmd::Focus)),"取消后不能反复激活窗口");
    }
}

#[test]
fn todo_ime_first_backspace_keeps_committed_text(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.show_page(4);h.hover(H::local(300.0,60.0),1.0);h.click(H::local(348.0,43.0));
    h.frame(vec![egui::Event::Text("保留文字".into())]);
    h.frame(vec![egui::Event::Key{key:egui::Key::Backspace,physical_key:None,pressed:true,repeat:false,modifiers:Default::default()},egui::Event::Ime(egui::ImeEvent::Preedit { text: "x".into(), active_range_chars: None })]);
    // egui 0.37：非空 Preedit 是候选预览，TextEdit 会临时把它插进缓冲；
    // 关键是已提交的「保留文字」不能被同帧的退格删掉。
    assert!(h.app.buf.contains("保留文字") && h.app.buf.contains('x'),"开始组合的同一帧退格只交给输入法，不该删已提交文字：{}",h.app.buf);
    h.frame(vec![egui::Event::Ime(egui::ImeEvent::Commit("".into()))]);
    assert_eq!(h.app.buf,"保留文字","提交空候选后应回到已提交文字");
    h.frame(vec![egui::Event::Key{key:egui::Key::Backspace,physical_key:None,pressed:true,repeat:false,modifiers:Default::default()}]);
    assert_eq!(h.app.buf,"保留文","结束组合输入后普通退格仍应正常删除");
}

#[test]
fn todo_ime_confirmation_does_not_submit_or_cancel_the_draft(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for key in [egui::Key::Enter,egui::Key::Escape]{
        let mut h=H::new();h.app.show_page(4);h.hover(H::local(300.0,60.0),1.0);h.click(H::local(348.0,43.0));
        h.frame(vec![egui::Event::Ime(egui::ImeEvent::Preedit { text: "x".into(), active_range_chars: None })]);
        h.frame(vec![egui::Event::Key{key,physical_key:None,pressed:true,repeat:false,modifiers:Default::default()},egui::Event::Ime(egui::ImeEvent::Commit("中文".into())),egui::Event::Ime(egui::ImeEvent::Commit("".into()))]);
        assert!(h.app.adding,"输入法确认或取消候选不能同时结束待办编辑");
        assert_eq!(h.app.buf,"中文","输入法确认后应保留正文，按键 {key:?}");assert!(h.app.todos.items.is_empty());
        h.frame(vec![egui::Event::Key{key,physical_key:None,pressed:false,repeat:false,modifiers:Default::default()}]);
        h.frame(vec![egui::Event::Key{key:egui::Key::Enter,physical_key:None,pressed:true,repeat:false,modifiers:Default::default()}]);
        assert_eq!(h.app.todos.items.len(),1,"退出组合输入后回车应正常保存");assert_eq!(h.app.todos.items[0].text,"中文");
    }
}

#[test]
fn todo_ime_candidate_closing_does_not_discard_the_empty_draft(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.show_page(4);h.hover(H::local(300.0,60.0),1.0);h.click(H::local(348.0,43.0));
    h.frame(vec![egui::Event::Ime(egui::ImeEvent::Preedit { text: "x".into(), active_range_chars: None })]);
    h.frame(vec![egui::Event::Ime(egui::ImeEvent::Commit("".into())),egui::Event::WindowFocused(false)]);
    assert!(h.app.adding,"关闭输入法候选窗口的同一帧不能取消空白草稿");
    h.frame(vec![egui::Event::WindowFocused(true)]);h.app.foreground_changed();h.frame(vec![]);
    assert!(!h.app.adding,"之后真正切换应用时仍应取消空白草稿");
}

#[test]
fn todo_ime_event_variants_preserve_mixed_text_and_resume_plain_input(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let cases=vec![
        ("无显式开始事件",vec![vec![egui::ImeEvent::Preedit { text: "ni".into(), active_range_chars: None }],vec![egui::ImeEvent::Commit("你".into()),egui::ImeEvent::Commit("".into())]],"你"),
        ("一次提交多个字符",vec![vec![egui::ImeEvent::Preedit { text: "x".into(), active_range_chars: None },egui::ImeEvent::Preedit { text: "にほん".into(), active_range_chars: None }],vec![egui::ImeEvent::Commit("日本".into()),egui::ImeEvent::Commit("".into())]],"日本"),
        ("同帧提交后继续组合",vec![vec![egui::ImeEvent::Preedit { text: "x".into(), active_range_chars: None },egui::ImeEvent::Preedit { text: "하".into(), active_range_chars: None }],vec![egui::ImeEvent::Commit("한".into()),egui::ImeEvent::Commit("".into()),egui::ImeEvent::Preedit { text: "x".into(), active_range_chars: None },egui::ImeEvent::Preedit { text: "그".into(), active_range_chars: None }],vec![egui::ImeEvent::Commit("글".into()),egui::ImeEvent::Commit("".into())]],"한글"),
        ("取消候选",vec![vec![egui::ImeEvent::Preedit { text: "x".into(), active_range_chars: None },egui::ImeEvent::Preedit { text: "pin".into(), active_range_chars: None }],vec![egui::ImeEvent::Preedit { text: String::new(), active_range_chars: None },egui::ImeEvent::Commit("".into())]],""),
    ];
    for (name,frames,expected) in cases {
        let mut h=H::new();h.app.show_page(4);h.hover(H::local(300.0,60.0),1.0);h.click(H::local(348.0,43.0));
        h.frame(vec![egui::Event::Text("中文 ABC ".into())]);
        for events in frames {h.frame(events.into_iter().map(egui::Event::Ime).collect());}
        assert_eq!(h.app.buf,format!("中文 ABC {expected}"),"事件模式：{name}");
        assert!(h.app.adding);assert!(h.app.todos.items.is_empty());
        h.frame(vec![egui::Event::Text("x".into())]);
        h.frame(vec![egui::Event::Key{key:egui::Key::Backspace,physical_key:None,pressed:true,repeat:false,modifiers:Default::default()}]);
        assert_eq!(h.app.buf,format!("中文 ABC {expected}"),"组合输入结束后应恢复普通退格：{name}");
        h.frame(vec![egui::Event::Key{key:egui::Key::Enter,physical_key:None,pressed:true,repeat:false,modifiers:Default::default()}]);
        assert_eq!(h.app.todos.items.len(),1,"组合输入结束后应能保存：{name}");
    }
}

#[test]
fn switching_apps_cancels_only_empty_new_todos(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for text in ["","   ","保留未提交的内容"]{
        let mut h=H::new();h.app.show_page(4);h.hover(H::local(300.0,60.0),1.0);h.click(H::local(348.0,43.0));
        if !text.is_empty(){h.frame(vec![egui::Event::Text(text.into())]);}
        h.cmds.clear();h.app.foreground_changed();h.frame(vec![]);
        assert_eq!(h.app.adding,!text.trim().is_empty());
        assert_eq!(h.app.buf,if text.trim().is_empty(){""}else{text});
        assert!(h.app.todos.items.is_empty());
        assert!(!h.cmds.iter().any(|cmd|matches!(cmd,crate::app::Cmd::Focus)));
    }
}

#[test]
fn mascot_keeps_task_celebration_until_panel_closes(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.frame(vec![]);
    h.app.todos.items.push(crate::model::TodoItem{text:"完成测试任务".into(),done_on:None,due:None,reminded:false,..Default::default()});
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);h.app.go(4,1.0);h.hover(H::local(300.0,60.0),1.0);h.click(H::local(136.0,64.5));
    assert!(h.app.todos.items[0].done_on.is_some());
    h.hover(H::local(300.0,60.0),4.0);assert_eq!(format!("{:?}",h.app.pet_state()),"Happy");
    h.cursor=None;for _ in 0..240 {h.frame(vec![]);}
    assert_eq!(format!("{:?}",h.app.pet_state()),"Awake");
}

#[test]
fn todo_due_roundtrip_and_fires_only_once(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.todos.items.push(crate::model::TodoItem{text:"会议 | 准备".into(),done_on:None,due:Some("2026-10-28 09:40".into()),reminded:false,..Default::default()});h.app.todos.save();
    let loaded=crate::model::TodoList::load();assert_eq!(loaded.items[0].text,"会议 | 准备");assert_eq!(loaded.items[0].due.as_deref(),Some("2026-10-28 09:40"));
    h.frame(vec![]);assert!(h.app.todos.items[0].reminded);let n=h.cmds.len();h.frame(vec![]);assert_eq!(n,h.cmds.len());assert!(crate::model::TodoList::load().items[0].reminded);
}

#[test]
fn todo_completed_items_move_down_and_undo_restores_the_original_order(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.todos.items=["已完成甲","待做甲","周一重复","已完成乙","每日待办"].into_iter().map(crate::model::TodoItem::new).collect();
    h.app.todos.items[0].done_on=Some("2026-10-28".into());h.app.todos.items[3].done_on=Some("2026-10-28".into());h.app.todos.items[2].repeat=1;h.app.todos.items[4].repeat=crate::model::REPEAT_ALL;
    let original=h.app.todos.items.iter().map(|t|t.text.clone()).collect::<Vec<_>>();assert_eq!(h.app.todos.display_order("2026-10-28"),vec![1,4,2,0,3],"今天未完成优先，其次其他日期任务，已完成沉底");
    h.app.todos.items[0].toggle("2026-10-28");assert_eq!(h.app.todos.display_order("2026-10-28"),vec![0,1,4,2,3],"取消完成应恢复原有相对顺序");
    h.app.todos.items[4].toggle("2026-10-28");assert_eq!(h.app.todos.display_order("2026-10-28"),vec![0,1,2,3,4]);assert_eq!(h.app.todos.display_order("2026-10-29"),vec![0,1,4,2,3],"重复任务到下一天应回到未完成区");
    assert_eq!(h.app.todos.items.iter().map(|t|t.text.clone()).collect::<Vec<_>>(),original,"只改变显示顺序，不能移动原数据");
}

#[test]
fn todo_edit_choice_can_edit_other_rows_and_completed_items(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.todos.items=["第一项","第二项","已完成任务"].into_iter().map(crate::model::TodoItem::new).collect();h.app.todos.items[2].done_on=Some("2026-10-28".into());
    h.app.show_page(4);h.hover(H::local(300.0,60.0),1.0);
    let row=h.ctx.read_response(egui::Id::unique(("card",true,("todo",1usize,"第二项")))).unwrap().rect;
    h.click_text("第二项");
    assert!(row.contains_rect(h.app.todo_input_rect.unwrap()),"输入框应留在原来的事项行内");
    assert_eq!(h.app.editing,Some(1));h.app.buf="第二项已修改".into();h.frame(vec![egui::Event::Key{key:egui::Key::Enter,physical_key:None,pressed:true,repeat:false,modifiers:Default::default()}]);
    assert_eq!(h.app.todos.items[0].text,"第一项");assert_eq!(h.app.todos.items[1].text,"第二项已修改");assert!(h.app.todos.items[2].done_on.is_some());
    h.frame(vec![]);h.click_text("已完成任务");assert_eq!(h.app.editing,Some(2));
    h.frame(vec![egui::Event::Key{key:egui::Key::Escape,physical_key:None,pressed:true,repeat:false,modifiers:Default::default()}]);assert!(!h.app.is_editing());assert!(h.app.todos.items[2].done_on.is_some());
}

#[test]
fn todo_edit_choice_keeps_a_single_completed_task_editable(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.app.todos.items=vec![crate::model::TodoItem::new("已完成任务")];h.app.todos.items[0].done_on=Some("2026-10-28".into());
    h.app.show_page(4);h.hover(H::local(300.0,60.0),1.0);h.click_text("已完成任务");assert_eq!(h.app.editing,Some(0),"完成状态不能禁用编辑");
    h.app.buf="已完成任务（修改）".into();
    let save=h.ctx.read_response(egui::Id::unique(("card",true,("todo-save",0usize)))).unwrap().rect;
    h.click(save.center());
    assert_eq!(h.app.todos.items[0].text,"已完成任务（修改）");
    assert!(h.app.todos.items[0].done_on.is_some() && h.app.editing.is_none());
}

#[test]
fn todo_edit_choice_reaches_scrolled_items_and_cancels_without_changes(){
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    h.app.todos.items = (0..7).map(|i| crate::model::TodoItem::new(format!("任务 {i}"))).collect();
    h.app.show_page(4);
    h.hover(H::local(300.0, 60.0), 1.0);

    let hint = h.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == "滚轮查看" => Some(text.visual_bounding_rect()),
        _ => None,
    }).expect("溢出时应显示滚轮提示");
    let bounds = Rect::from_min_max(H::local(122.0,31.0),H::local(377.0,124.0));
    let list = Rect::from_min_max(H::local(bounds.min.x, bounds.min.y), H::local(bounds.max.x, bounds.max.y));
    assert!(list.contains_rect(hint), "滚轮提示应在清单卡片内");
    let last_visible = h.ctx.read_response(egui::Id::unique(("card", true, ("todo", 2usize, "任务 2")))).unwrap().rect;
    assert!(last_visible.bottom() <= hint.top(), "滚轮提示不能盖住最后一行");

    h.click_text("任务 0");
    h.app.buf = "任务 0 已修改".into();
    for _ in 0..7 { h.wheel(-24.0); }
    assert_eq!(h.app.page(), 4, "编辑时滚到待办末尾也不能翻页");
    assert!(h.app.todo_input_rect.is_none(), "编辑行可以滚出视野：editing={:?} first={} max={} rect={:?}", h.app.editing, h.app.todo_first, h.app.todo_scroll_max, h.app.todo_input_rect);
    assert_eq!(h.app.buf, "任务 0 已修改");
    assert_eq!(h.app.todos.items[0].text, "任务 0", "浏览清单时不应提交草稿");

    h.click_text("任务 6");
    assert_eq!(h.app.editing, Some(6));
    assert_eq!(h.app.todos.items[0].text, "任务 0 已修改");
    h.frame(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    assert!(!h.app.is_editing());
    assert_eq!(h.app.todos.items[6].text, "任务 6");
    assert!(h.app.todos.items.iter().all(|task| task.done_on.is_none()));
}

#[test]
fn todo_completed_reordering_does_not_complete_the_next_item_on_a_double_click(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.app.todos.items=["任务甲","任务乙","任务丙"].into_iter().map(crate::model::TodoItem::new).collect();h.app.show_page(4);h.hover(H::local(300.0,60.0),1.0);
    let point=H::local(136.0,64.5);h.click(point);h.frame(vec![]);h.click(point);h.frame(vec![]);
    assert!(h.app.todos.items[0].done_on.is_some());assert!(h.app.todos.items[1].done_on.is_none(),"首项下移后，快速连点不能误完成下一项");
    let check=h.ctx.read_response(egui::Id::unique(("card",true,("todo-check",0usize)))).unwrap().rect;
    h.click(check.center());h.frame(vec![]);assert!(h.app.todos.items.iter().all(|t|t.done_on.is_none()));assert_eq!(h.app.todos.display_order("2026-10-28"),vec![0,1,2]);
}

#[test]
fn todo_edit_choice_can_cancel_without_toggling_or_deleting_items(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.app.todos.items=["任务甲","任务乙"].into_iter().map(crate::model::TodoItem::new).collect();h.app.show_page(4);h.hover(H::local(300.0,60.0),1.0);
    h.click_text("任务甲");h.app.buf="未保存的修改".into();
    h.frame(vec![egui::Event::Key{key:egui::Key::Escape,physical_key:None,pressed:true,repeat:false,modifiers:Default::default()}]);
    assert!(!h.app.is_editing());assert_eq!(h.app.todos.items.len(),2);assert!(h.app.todos.items.iter().all(|t|t.done_on.is_none()));assert_eq!(h.app.todos.items[0].text,"任务甲");
}

#[test]
fn todo_edit_choice_keeps_the_selected_item_when_an_earlier_item_is_deleted(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.app.todos.items=["第一项","第二项","第三项"].into_iter().map(crate::model::TodoItem::new).collect();h.app.show_page(4);h.hover(H::local(300.0,60.0),1.0);
    h.click_text("第二项");h.frame(vec![]);h.click(h.ctx.read_response(egui::Id::unique(("card",true,("todo-delete",0usize)))).unwrap().rect.center());
    assert_eq!(h.app.editing,Some(0),"删除前面的条目后，编辑目标仍须是第二项");h.app.buf="第二项已修改".into();h.frame(vec![egui::Event::Key{key:egui::Key::Enter,physical_key:None,pressed:true,repeat:false,modifiers:Default::default()}]);assert_eq!(h.app.todos.items.iter().map(|t|t.text.as_str()).collect::<Vec<_>>(),["第二项已修改","第三项"]);
}

#[test]
#[ignore="按需导出待办完成排序和点选编辑的实际画面"]
fn todo_edit_choice_gallery(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_TODO_PREVIEW_DIR").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    for skin in [crate::model::Skin::Classic,crate::model::Skin::Cream]{for choosing in [false,true]{
        let mut h=H::new();h.app.settings.skin=skin;h.app.todos.items=["整理会议资料","确认本周安排","已经完成的任务"].into_iter().map(crate::model::TodoItem::new).collect();h.app.todos.items[2].done_on=Some("2026-11-06".into());h.app.show_page(4);h.app.todo_choosing=choosing;
        let mut raster=feature_raster();shoot_feature(&mut h,&mut raster,&dest,&format!("todo-{}-{}",skin.key(),if choosing{"choose"}else{"list"}),90,Some(H::local(175.0,70.0)),"2026-11-06");
    }}
}

#[test]
fn starting_timer_keeps_lyrics_album_and_mascot_with_a_compact_countdown(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.settings.island_lyrics=true;h.app.settings.pet=true;
    h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),playing:true,position:7.0,duration:120.0,
        artwork:Some(std::sync::Arc::new(egui::ColorImage::filled([32,32], egui::Color32::from_rgb(70,120,220)))),..Default::default()};
    h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:05]晚风吹过了山岗\n[00:15]下一句"));
    for _ in 0..120 {h.frame(vec![]);}
    for phase in [crate::app::Phase::Focus,crate::app::Phase::Rest] {
        h.app.pomo.phase=phase;h.app.pomo.remaining=h.app.phase_secs(phase);h.app.pomo.running=true;
        for _ in 0..120 {
            h.frame(vec![]);
            assert_eq!(h.app.island_lyric().map(|(_,line)|line),Some("晚风吹过了山岗"),"计时不能关闭岛上歌词");
            assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="晚风吹过了山岗" && t.galley.rows.len()==1)));
            assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="09:41")));
        }
        let texture=h.app.music_artwork.as_ref().unwrap().0.id();
        assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Rect(r) if r.brush.as_ref().is_some_and(|b|b.fill_texture_id==texture))));
        let secs=h.app.pomo.remaining.ceil() as u32;let countdown=format!("{:02}:{:02}",secs/60,secs%60);
        assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==countdown)),"歌词模式中也应显示计时");
        assert!(h.app.current_width()<=PW+0.1);assert!((h.hit.height()-34.0).abs()<0.1);
    }
    h.app.pomo.running=false;for _ in 0..90 {h.frame(vec![]);}
    assert_eq!(h.app.island_lyric().map(|(_,line)|line),Some("晚风吹过了山岗"));
}

#[test]
fn lyric_app_notification_respects_preview_and_restores_current_lyrics(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for preview in [false,true]{
        let mut h=H::new();h.app.settings.island_lyrics=true;h.app.settings.read_notifications=true;h.app.settings.notification_preview=preview;
        h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),playing:true,position:7.0,duration:120.0,..Default::default()};
        h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:00]首句歌词\n[00:20]后续歌词"));
        for _ in 0..60{h.frame(vec![]);}
        h.app.receive_notification("测试消息".into(),"notice.test".into(),"下午一起开会".into());
        h.frame(vec![]);let at=h.app.notice.as_ref().unwrap().at;
        let mut slopes=Vec::new();
        for elapsed in [0.35,0.60,1.0]{
            h.t=at+elapsed;h.frame(vec![]);
            let slope=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Path(p)if p.points.len()==17=>Some(p.points[13].y-p.points[16].y),_=>None}).expect("应绘制通知铃铛");
            slopes.push(slope);
        }
        assert!(slopes[0]*slopes[1]<0.0,"铃铛应向左右两个方向摆动");assert!(slopes[2].abs()<0.01,"摆动结束后应回正");
        for _ in 0..60{h.frame(vec![]);}
        let visible=|h:&H,label:&str|h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()==label&&t.opacity_factor>0.9&&s.clip_rect.contains_rect(t.visual_bounding_rect())));
        assert_eq!(visible(&h,"下午一起开会"),preview);
        assert_eq!(visible(&h,"首句歌词"),!preview);
        assert_eq!(h.app.compact_notices(),!preview);
        assert!(h.region.height()<70.0,"通知应留在岛内，不能自动弹出下方卡片");
        assert!(!h.app.open);
        if !preview {assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Circle(c)if c.fill==egui::Color32::from_rgb(255,72,72))),"通知铃铛应有红点");}
        let active=h.app.notice.as_ref().unwrap();h.t=active.at+active.duration-0.1;h.media.position=25.0;
        h.frame(vec![]);assert!(h.app.notice.is_some());
        for _ in 0..90{
            h.frame(vec![]);
            if h.app.notice.is_none(){assert!(!visible(&h,"Track")&&!visible(&h,"Artist"),"恢复歌词不能闪出播放器");}
        }
        assert!(h.app.notice.is_none());assert!(!visible(&h,"下午一起开会"));assert!(visible(&h,"后续歌词"));
    }
}

#[test]
fn lyric_notifications_extend_right_and_keep_the_lyrics_visible(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let text=|h:&H,label:&str|h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()==label&&t.opacity_factor>0.9&&s.clip_rect.contains(t.visual_bounding_rect().center())=>Some(t.visual_bounding_rect()),_=>None}).unwrap_or_else(||panic!("应保留可见内容：{label}"));
        let mut h=H::new();h.app.settings.pet=true;h.app.settings.island_lyrics=true;h.power=(Some(75),false);
        h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),playing:true,position:7.0,duration:120.0,..Default::default()};
        h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:00]晚风吹过了山岗\n[01:00]下一句"));
        for _ in 0..90{h.frame(vec![]);}
        let label="晚风吹过了山岗";let original=text(&h,label);let right=WIN_W/2.0+h.app.current_width()/2.0;
        h.app.alert("大写锁定","已开启",5,false);
        // 上游 bar_parts 会把岛体整体向屏幕内侧挪一点给通知让位；歌词不能被替换或挤出，允许小幅平移。
        for _ in 0..60{h.frame(vec![]);let d=text(&h,label).center().distance(original.center());assert!(d<48.0,"提示不能替换或挤掉原歌词，偏移 {d:?}");}
        assert!((h.app.current_width()-(right-WIN_W/2.0)*2.0-44.0).abs()<1.0,"通知图标占用 44 点宽度");
        assert!(h.region.right()<right+64.0);assert!(!h.app.open);
        h.t+=3.0;for _ in 0..100{h.frame(vec![]);}
        assert!(text(&h,label).center().distance(original.center())<48.0);
}

#[test]
fn an_open_page_and_lyrics_can_coexist_with_notifications_and_the_bell(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.app.settings.island_lyrics=true;
    h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),playing:true,position:7.0,duration:120.0,..Default::default()};
    h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:00]晚风吹过了山岗\n[01:00]下一句"));
    for _ in 0..90{h.frame(vec![]);}
    h.app.notification_apps.items.push(("mail.test".into(),"邮件".into(),true));h.app.settings.read_notifications=true;h.app.receive_notification("邮件".into(),"mail.test".into(),"收到新邮件".into());h.frame(vec![]);
    assert!(h.app.island_lyric().is_some(),"通知铃铛不能关闭岛上歌词");
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);h.hover(H::local(300.0,60.0),0.5);assert!(h.app.open);
    h.app.alert("键盘输入语言","中文",5,false);for _ in 0..60{h.frame(vec![]);}
    assert!(h.app.open);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()=="Track")),"展开页面保留歌曲信息");
    assert!(!h.app.compact_notices(),"展开页面时不使用岛上歌词的小图标提示");
}

#[test]
fn calendar_merges_matching_invites_and_preserves_each_source() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let start=chrono::Local::now().timestamp()+600;
    let event=crate::mail::Meeting{ all_day:false, end:None,title:"产品评审".into(),start,at:String::new(),uid:"shared-review".into()};
    h.app.calendar.events=vec![event.clone()];h.app.calendar.view.events=vec![event.clone()];
    for account in ["work@example.com","personal@example.com"] {
        h.app.mail.recent.push(crate::mail::Item {received_unix: None, account:account.into(),from:"项目组".into(),subject:"会议邀请".into(),html: String::new().into(), summary:String::new().into(),links:vec![],code:None,time:String::new(),uid:9,meeting:Some(event.clone())});
    }
    let day=chrono::DateTime::from_timestamp(start,0).unwrap().with_timezone(&chrono::Local).date_naive();
    for provider in crate::calendar::Provider::ALL {
        h.app.calendar.config=Some(crate::calendar::Config{provider,username:"demo".into(),href:None,server:None});
        let entries=h.app.calendar_entries(day);
        assert_eq!(entries.len(),1,"同一场会议只占一行");
        assert_eq!(entries[0].sources.len(),3,"工作日历及两个邮箱应保留各自来源");
        assert!(matches!(entries[0].sources[0],crate::calendar_ui::Source::Calendar(Some(p)) if p==provider));
    }
    h.app.calendar.events.clear();h.app.calendar.view.events.clear();
    for (i,item) in h.app.mail.recent.iter_mut().enumerate(){let event=item.meeting.as_mut().unwrap();event.uid.clear();event.title=format!("不同会议 {i}");}
    assert_eq!(h.app.calendar_entries(day).len(),2,"缺少会议编号时不能只按相同时间误合并");
}

#[test]
fn calendar_dates_are_readable_and_source_labels_do_not_take_a_second_line() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let day=chrono::NaiveDate::from_ymd_opt(2026,11,15).unwrap();
    let event=crate::mail::Meeting{ all_day:false, end:None,title:"产品评审".into(),start:day.and_hms_opt(14,0,0).unwrap().and_local_timezone(chrono::Local).earliest().unwrap().timestamp(),at:"11-15 14:00".into(),uid:"readable-calendar".into()};
    h.app.calendar.config=Some(crate::calendar::Config{provider:crate::calendar::Provider::Feishu,username:"demo".into(),href:None,server:None});
    h.app.calendar.view.events=vec![event.clone()];
    h.app.mail.recent.push(crate::mail::Item {received_unix: None, account:"work@example.com".into(),from:"项目组".into(),subject:"会议邀请".into(),html: String::new().into(), summary:String::new().into(),links:vec![],code:None,time:String::new(),uid:1,meeting:Some(event.clone())});
    h.app.open_calendar(Some(event));h.hover(H::local(300.0,40.0),1.0);
    let date=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text()=="15"=>Some(t),_=>None}).expect("月历应显示日期");
    assert!(date.galley.job.sections[0].format.font_id.size>=10.0,"日期数字需要明显放大");
    let date_rect=|label:&str|h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text()==label=>Some(t.visual_bounding_rect()),_=>None}).expect("日期应可见");
    let (ten,eleven,seventeen)=(date_rect("10"),date_rect("11"),date_rect("17"));
    assert!(eleven.left()-ten.right()>=6.0,"相邻日期需要横向留白：{ten:?} {eleven:?}");
    assert!(seventeen.top()-ten.bottom()>=7.0,"相邻周需要纵向留白：{ten:?} {seventeen:?}");
    assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="飞书" || t.galley.text().starts_with("邮件 · "))),"来源应使用标题前的 Logo，详细文字保留在悬停提示中");
}

#[test]
fn calendar_first_schedule_has_a_large_time_and_keeps_the_lower_list_scrollable() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let day=chrono::NaiveDate::from_ymd_opt(2026,10,28).unwrap();
    let start=day.and_hms_opt(10,0,0).unwrap().and_local_timezone(chrono::Local).earliest().unwrap().timestamp();
    h.app.calendar.view.day=day;h.app.calendar.view.month=crate::calendar::month_start(day);h.app.calendar.view.loaded=Some(h.app.calendar.view.month);
    h.app.calendar.view.events=(0..7).map(|i|crate::mail::Meeting{ all_day:false,title:format!("会议 {i}"),start:start+i*3600,end:Some(start+i*3600+2700),at:String::new(),uid:format!("layout-{i}")}).collect();
    h.app.open_calendar(None);h.hover(H::local(300.0,40.0),1.0);
    let text=|label:&str|h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text()==label=>Some(t),_=>None}).unwrap();
    assert!(text("10:00").galley.job.sections[0].format.font_id.size>=23.0);
    assert!(text("会议 0").galley.job.sections[0].format.font_id.size>text("会议 1").galley.job.sections[0].format.font_id.size);
    assert!(text("10:45 结束").visual_bounding_rect().bottom()<text("会议 1").visual_bounding_rect().top());
    assert!(text("会议 4").visual_bounding_rect().bottom()<H::local(0.0,205.0).y);
    h.hover(H::local(300.0,194.0),0.25);h.wheel(-40.0);
    assert_eq!(h.app.calendar.view.first,1,"列表底部也应滚动日程");assert_eq!(h.app.page,7);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="会议 0")),"滚动不能切换大卡片");
    h.click(H::local(260.0,138.0));h.hover(H::local(300.0,194.0),0.2);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="12:00" && t.galley.job.sections[0].format.font_id.size>=23.0)),"点击才切换大卡片");
    h.wheel(-40.0);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="12:00" && t.galley.job.sections[0].format.font_id.size>=23.0)),"选中后滚动仍保持详情");
    h.app.open_calendar(Some(h.app.calendar.view.events[6].clone()));h.hover(H::local(300.0,40.0),0.3);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="会议 6")),"提醒定位的末条日程应完整可见");
}

#[test]
fn calendar_month_navigation_and_today_select_the_right_day() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.open_calendar(None);
    h.app.select_calendar_day(chrono::NaiveDate::from_ymd_opt(2026,12,31).unwrap());
    h.hover(H::local(300.0,60.0),1.0);
    h.click(H::local(129.0,80.0));
    assert_eq!(h.app.calendar.view.month,chrono::NaiveDate::from_ymd_opt(2027,1,1).unwrap());
    let point=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text()=="15"=>Some(t.visual_bounding_rect().center()),_=>None}).expect("日期应显示在岛上");
    h.click(point);
    assert_eq!(h.app.calendar.view.day,chrono::NaiveDate::from_ymd_opt(2027,1,15).unwrap());
    h.click(H::local(67.0,18.0));
    assert_eq!(h.app.calendar.view.day,chrono::NaiveDate::from_ymd_opt(2026,10,28).unwrap());
    assert_eq!(h.app.page,7);assert!(!h.app.settings_open);
}

#[test]
fn calendar_month_results_preserve_reminders_and_ignore_old_requests() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.calendar.config=Some(crate::calendar::Config{provider:crate::calendar::Provider::Feishu,username:"demo".into(),href:None,server:None});
    let upcoming=crate::mail::Meeting{ all_day:false, end:None,title:"明天会议".into(),start:chrono::Local::now().timestamp()+3600,at:String::new(),uid:"upcoming".into()};
    h.app.calendar.events=vec![upcoming.clone()];
    let month=chrono::NaiveDate::from_ymd_opt(2024,2,1).unwrap();
    h.app.select_calendar_day(month);
    let config=h.app.calendar.config.clone().unwrap();
    h.app.calendar_event(crate::calendar::Event::MonthLoaded{config:config.clone(),month,result:Ok(vec![])});
    assert_eq!(h.app.calendar.events,vec![upcoming]);
    assert_eq!(h.app.calendar.view.loaded,Some(month));
    let next=chrono::NaiveDate::from_ymd_opt(2024,3,1).unwrap();h.app.select_calendar_day(next);
    h.app.calendar_event(crate::calendar::Event::MonthLoaded{config:config.clone(),month,result:Ok(vec![])});
    assert!(h.app.calendar.view.loading,"旧请求不能结束新月份的加载");
    let mut other=config.clone();other.username="another-account".into();
    h.app.calendar_event(crate::calendar::Event::MonthLoaded{config:other,month:next,result:Ok(vec![])});
    assert!(h.app.calendar.view.loading,"其他账号的旧结果应被忽略");
    h.app.calendar_event(crate::calendar::Event::MonthLoaded{config,month:next,result:Err("连接暂不可用".into())});
    assert!(!h.app.calendar.view.loading);assert!(!h.app.calendar.view.error.is_empty());
}

#[test]
fn calendar_setup_does_not_overlay_music() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    h.app.settings.calendar_prompt = true;
    h.app.calendar.config = None;
    h.hover(Pos2::new(WIN_W / 2.0, 12.0), 1.0);
    h.hover(H::local(300.0, 60.0), 0.6);
    h.click(H::local(40.0, 16.0));
    assert!(!h.app.settings_open, "音乐页不应出现日历接入悬浮入口");
    h.app.open_settings_category(3);
    assert!(h.app.settings_open, "仍可从设置访问日程");
    assert_eq!(h.app.settings_tab, 6, "日程位于通知、邮件与日程分组");
}

#[test]
fn todo_notice_view_locates_the_reminded_task() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.todos.items=(0..7).map(|i|crate::model::TodoItem{text:format!("任务 {i}"),done_on:None,due:if i==6{Some("2026-10-28 09:40".into())}else{None},reminded:false,..Default::default()}).collect();
    for _ in 0..60 {h.frame(vec![]);}
    h.click_text("查看");
    assert_eq!(h.app.page,4);
    assert!(h.app.todo_first>=4,"打开待办页时应能看到收到提醒的任务");
}

#[cfg(feature = "__upstream_tests_off__")]
#[test]
fn page_resize_clock_and_calendar_controls_move_without_a_first_frame_jump() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.clock_period=2;
    h.app.settings.clock_seconds=true;
    h.power=(Some(95),false);
    h.app.show_page(1);h.hover(H::local(200.0,60.0),1.0);
    let date_x=|h:&H|h.shapes.iter().find_map(|s|match &s.shape {
        egui::Shape::Text(text) if text.galley.text()=="10月28日 周三"=>Some(text.pos.x),
        _=>None,
    }).expect("切页时顶栏日期应持续可见");
    let mut previous=date_x(&h);
    h.app.go(crate::app::CALENDAR_PAGE,1.0);
    for _ in 0..40 {
        h.frame(vec![]);
        let x=date_x(&h);
        assert!((x-previous).abs()<8.0,"日期单帧跳动：{previous} → {x}");
        previous=x;
        if let Some(button)=h.ctx.read_response(egui::Id::unique(("card",true,"calendar-add-local"))) {
            assert!((button.rect.center().x-H::local(124.0,18.0).x).abs()<1.0,"标题栏不能随正文横移");
        }
    }
}

#[test]
fn adding_a_todo_saves_content_then_offers_an_optional_reminder() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.show_page(4);h.hover(H::local(300.0,60.0),1.0);
    h.click_text("记一条待办…");
    h.frame(vec![egui::Event::Text("提交产品方案".into())]);
    h.frame(vec![egui::Event::Key{key:egui::Key::Enter,physical_key:None,pressed:true,repeat:false,modifiers:Default::default()}]);
    assert!(h.app.task_dialog.is_none(),"回车保存不应弹出提醒");
    h.frame(vec![egui::Event::Text("确认评审时间".into())]);
    h.click_text("添加");
    assert_eq!(h.app.todos.items.iter().map(|item| item.text.as_str()).collect::<Vec<_>>(), ["确认评审时间","提交产品方案"]);
    assert!(h.app.todos.items.iter().all(|item| item.due.is_none()));
    assert!(h.app.task_dialog.is_none(),"点击添加也不应弹出提醒");
    assert_eq!(crate::model::TodoList::load().items.len(),2);

    let reminder=h.ctx.read_response(egui::Id::unique(("card",true,("todo-reminder",0usize)))).unwrap().rect;
    h.click(reminder.center());
    let initial=chrono::NaiveDateTime::parse_from_str(&h.app.task_dialog.as_ref().unwrap().picker.due(),"%Y-%m-%d %H:%M").unwrap();
    h.hover(H::local(235.0,77.0),0.4);h.wheel(-40.0);h.picker_click("完成");
    let expected=(initial+chrono::Duration::days(1)).format("%Y-%m-%d %H:%M").to_string();
    assert_eq!(h.app.todos.items[0].due.as_deref(),Some(expected.as_str()));
    assert_eq!(crate::model::TodoList::load().items[0].due,h.app.todos.items[0].due);
    assert!(h.app.todos.items[0].done_on.is_none() && h.app.todos.items[1].due.is_none());
}

#[test]
fn todo_clock_button_sets_a_reminder_without_completing_the_task() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.todos.items=vec![crate::model::TodoItem{text:"已有任务".into(),done_on:None,due:None,reminded:false,..Default::default()}];
    h.app.show_page(4);h.hover(H::local(300.0,60.0),1.0);h.click(H::local(343.0,64.5));
    assert!(h.app.task_dialog.is_some(),"每项待办应有可见的提醒入口");
    assert!(h.app.todos.items[0].done_on.is_none(),"时钟入口不能同时勾选任务");
    h.frame(vec![egui::Event::Key{key:egui::Key::Escape,physical_key:None,pressed:true,repeat:false,modifiers:Default::default()}]);
    assert!(h.app.task_dialog.is_none());assert_eq!(h.app.todos.items[0].text,"已有任务");
}

#[test]
fn reminder_picker_rejects_past_time_and_cancel_preserves_the_task(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let old=format!("{} 09:00",chrono::Local::now().date_naive()-chrono::Duration::days(1));
    h.app.todos.items=vec![crate::model::TodoItem{text:"保留任务".into(),due:Some(old.clone()),done_on:None,reminded:true,..Default::default()}];
    h.app.open_task_reminder(0);h.picker_click("完成");h.picker_frame(vec![]);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()=="请选择晚于当前的时间")));
    assert_eq!(h.app.todos.items[0].due,Some(old.clone()));
    h.picker_click("取消");assert!(h.app.task_dialog.is_none());assert_eq!(h.app.todos.items[0].due,Some(old));
}

#[test]
fn meeting_notice_prioritizes_the_start_time_and_keeps_actions_aligned(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for ppp in [1.0,1.25,1.5,2.0]{
        let mut h=H::new();h.ctx.set_pixels_per_point(ppp);h.app.settings.pet=false;
        let start=chrono::Local::now()+chrono::Duration::minutes(10);
        h.app.meeting_alert(crate::mail::Meeting{ all_day:false,title:"产品评审".into(),start:start.timestamp(),end:None,at:start.format("%m-%d %H:%M").to_string(),uid:"meeting-layout".into()},"邮件 · product-and-design-team@company-example.com".into(),7);
        for _ in 0..90{h.frame(vec![]);}
        h.click_notice_badge();
        assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().starts_with("邮件 · "))),"软件名称仅用于识别图标，不占用提醒正文");
        let clock=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text()==start.format("%H:%M").to_string()=>Some((t.visual_bounding_rect(),s.clip_rect,t.pos.x,t.galley.job.sections[0].format.font_id.size)),_=>None}).unwrap();
        let countdown=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text().ends_with("分钟后")=>Some((t.visual_bounding_rect(),t.galley.job.sections[0].format.color)),_=>None}).unwrap();
        assert!(clock.0.right()+12.0<=countdown.0.left(),"缩放 {ppp}：开始时刻与倒计时应保持间距");
        assert!(clock.1.contains_rect(clock.0),"大号时刻不能被提醒条裁切");
        assert_eq!(countdown.1,egui::Color32::WHITE,"倒计时使用白色，强调色保留给来源 Logo");
        let title=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text()=="产品评审"=>Some((t.pos.x,t.galley.job.sections[0].format.font_id.size)),_=>None}).unwrap();
        assert!(clock.3>=28.0 && clock.3>title.1,"开始时刻应比事项名称更醒目");
        assert!((title.0-clock.2).abs()<0.5,"开始时刻与标题应沿同一列对齐");
        let date=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text().contains('月') && t.galley.text().contains('日')=>Some((t.visual_bounding_rect(),t.pos.x)),_=>None}).unwrap();
        let button=h.ctx.read_response(egui::Id::unique(("card",true,"meeting-action"))).unwrap().rect;
        assert!((date.0.center().y-button.center().y).abs()<0.5,"日期与查看按钮应垂直居中对齐");
        assert!(((date.1-clock.1.left())-(clock.1.right()-button.right())).abs()<0.5,"卡片左右应保留相同边距");
    }
}

#[test]
fn meeting_long_titles_scroll_to_the_end_while_short_titles_stay_still(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for title in ["简短评审","产品设计方案评审及下一阶段开发排期与交付验收安排确认"]{
        let mut h=H::new();h.app.settings.pet=false;
        h.app.meeting_alert(crate::mail::Meeting{ all_day:false,title:title.into(),start:chrono::Local::now().timestamp()+600,end:None,at:String::new(),uid:title.into()},"飞书".into(),7);
        for _ in 0..45{h.frame(vec![]);}
        let title_shape=|h:&H|h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text()==title=>Some((t.pos.x,t.visual_bounding_rect(),s.clip_rect)),_=>None}).expect("标题应保留完整内容，不应提前省略");
        let initial=title_shape(&h);let height=h.hit.height();
        h.t+=0.2;h.frame(vec![]);assert!((title_shape(&h).0-initial.0).abs()<0.5,"开始滚动前应停留片刻");
        h.t+=5.0;h.frame(vec![]);let middle=title_shape(&h);
        h.t+=4.0;h.frame(vec![]);let end=title_shape(&h);
        if title=="简短评审" {assert!((end.0-initial.0).abs()<0.5,"短标题保持静止");}
        else {
            assert!(middle.0<initial.0-20.0,"长标题应向左滚动显示后半段");
            assert_eq!(initial.2,end.2,"滚动不应改变标题的显示范围");
            // egui 0.35 的 mesh_bounds 比 advance 宽约 1px，裁剪框又整像素吸附，留 1px 余量
            assert!(end.1.right()<=end.2.right()+2.0 && end.1.right()>=end.2.right()-5.0,"应能看到标题末尾");
            h.t+=0.6;h.frame(vec![]);assert!((title_shape(&h).0-end.0).abs()<0.5,"滚到末尾后应停留，不能继续滑出");
        }
        assert!((h.hit.height()-height).abs()<0.5,"滚动不应改变提醒高度");
    }
}

#[test]
fn calendar_overnight_appears_on_both_days_but_not_after_end() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let first=chrono::NaiveDate::from_ymd_opt(2026,11,3).unwrap();
    h.app.calendar.view.loaded=Some(crate::calendar::month_start(first));
    let start=first.and_hms_opt(23,30,0).unwrap().and_local_timezone(chrono::Local).earliest().unwrap().timestamp();
    h.app.calendar.view.events.push(crate::mail::Meeting{ all_day:false,title:"跨夜".into(),start,end:Some(start+3600),at:String::new(),uid:"overnight".into()});
    assert_eq!(h.app.calendar_entries(first).len(),1);
    assert_eq!(h.app.calendar_entries(first.succ_opt().unwrap()).len(),1);
    assert_eq!(h.app.calendar_entries(first+chrono::Duration::days(2)).len(),0);
}

#[test]
fn calendar_month_refresh_removes_cancelled_cached_event() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let day=chrono::NaiveDate::from_ymd_opt(2026,11,3).unwrap();
    let start=day.and_hms_opt(16,0,0).unwrap().and_local_timezone(chrono::Local).earliest().unwrap().timestamp();
    h.app.calendar.events.push(crate::mail::Meeting{all_day:false,title:"已取消".into(),start,end:None,at:String::new(),uid:"removed".into()});
    h.app.calendar.view.loaded=Some(crate::calendar::month_start(day));
    h.app.calendar.view.events.clear();
    assert!(h.app.calendar_entries(day).is_empty(),"月份同步后不能让提醒缓存恢复已取消日程");
}

#[test]
fn calendar_sync_result_does_not_enqueue_another_sync() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let config=crate::calendar::Config{provider:crate::calendar::Provider::Feishu,username:"test".into(),href:None,server:None};
    h.app.calendar.config=Some(config.clone());h.app.open_calendar(None);h.app.pending.clear();
    h.app.calendar.view.loading=false;
    h.app.calendar_event(crate::calendar::Event::Synced{config,events:vec![],at:"12:00".into()});
    assert!(!h.app.pending.iter().any(|cmd|matches!(cmd,crate::app::Cmd::CalendarMonth(_))),"同步结果不能触发下一轮同步，否则后台会持续请求");
}

#[test]
fn calendar_add_button_does_not_overlap_the_battery_ring(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for seconds in [false,true] {
    for (index,(day_number,date,period,twelve,battery,scale)) in [
        (6,"11月6日 周五",1,false,Some(76),2.0),
        (28,"11月28日 周六",1,true,Some(76),1.25),
        (28,"11月28日 周六",2,false,Some(76),1.5),
        (6,"11月6日 周五",0,false,Some(76),1.0),
        (28,"11月28日 周六",0,true,Some(76),2.0),
        (6,"11月6日 周五",1,true,None,1.25),
        (28,"11月28日 周六",2,true,None,1.5),
        (28,"11月28日 周六",0,false,None,1.0),
    ].into_iter().enumerate(){
    let mut h=H::new();
    h.app.settings.skin=crate::model::Skin::Cream;h.app.settings.island_shape=crate::model::IslandShape::Pill;
    h.app.settings.clock_period=period;h.app.settings.clock_12h=twelve;h.app.settings.pet=false;
    h.app.settings.clock_seconds=seconds;
    let day=chrono::NaiveDate::from_ymd_opt(2026,11,day_number).unwrap();
    h.app.calendar.view.day=day;h.app.calendar.view.month=crate::calendar::month_start(day);h.app.calendar.view.loaded=Some(h.app.calendar.view.month);
    h.app.show_page(7);
    let mut raster=feature_raster();let mut shapes=Vec::new();
    for _ in 0..90 {
        h.t+=1.0/60.0;
        let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(crate::app::CANVAS_W,WIN_H))),time:Some(h.t),focused:true,
            viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(scale),..Default::default()})).collect(),..Default::default()};
        let env=Env{t:h.t,clock:"17:43:00".into(),date:date.into(),today:day.to_string(),cursor:Some(Pos2::new(WIN_W/2.0,12.0)),battery,charging:true,..Default::default()};
        let output=h.ctx.run_ui(raw, |ui|{h.app.frame(ui,Rect::from_min_size(ui.max_rect().min,Vec2::new(WIN_W,WIN_H)),&env);});
        raster.update_textures(&output.textures_delta);shapes=output.shapes;
        raster.free_textures(&output.textures_delta);
    }
    if let Some(path)=std::env::var_os("DAOZAI_CALENDAR_HEADER_PREVIEW").filter(|_|index==0&&!seconds) {
        raster.buf.fill([0.15,0.15,0.15,1.0]);raster.draw(&h.ctx.tessellate(shapes.clone(),2.0),2.0);
        let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
        let image=image::RgbaImage::from_raw((crate::app::CANVAS_W*2.0) as u32,(WIN_H*2.0) as u32,rgba).unwrap();
        image::imageops::crop_imm(&image,200,0,880,470).to_image().save(path).unwrap();
    }
    let text=shapes.iter().find_map(|shape|match &shape.shape{egui::Shape::Text(text) if text.galley.text()=="＋ 新增"=>Some(text.visual_bounding_rect()),_=>None}).unwrap();
    let button=shapes.iter().find_map(|shape|match &shape.shape{egui::Shape::Rect(rect) if rect.rect.contains(text.center()) && (rect.rect.width()-46.0).abs()<0.85 && (rect.rect.height()-18.0).abs()<0.85=>Some(rect.rect),_=>None}).unwrap();
    if battery.is_some(){
        // 圆心会按物理像素对齐（`Card::circle`），1px 以内都算同一行。
        let ring=shapes.iter().find_map(|shape|match &shape.shape{egui::Shape::Circle(circle) if (circle.radius-6.56).abs()<0.1 && (circle.center.y-button.center().y-0.6).abs()<0.85=>Some(Rect::from_center_size(circle.center,Vec2::splat(circle.radius*2.0+circle.stroke.width))),_=>None}).unwrap();
        assert!(!button.expand(3.0).intersects(ring),"日程新增按钮与电量圆环应留有间距：按钮 {button:?}，圆环 {ring:?}");
    }
    let clock=h.app.settings.clock_text("17:43:00");
    for text in shapes.iter().filter_map(|shape|match &shape.shape{egui::Shape::Text(text) if text.galley.text()==date || clock.split_whitespace().any(|part|part==text.galley.text())=>Some(text),_=>None}){
        let bounds=text.visual_bounding_rect();
        assert!(!button.expand(3.0).intersects(bounds),"新增按钮不能覆盖日期或时间：{}",text.galley.text());
        assert!(bounds.right()<h.app.content_origin(Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H))).x+355.0,"日期与时间应留出右侧播放和设置按钮的位置");
    }
    }
    }
}

#[test]
fn calendar_signature_matches_without_copying(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let h=H::new();
    let known=h.app.calendar_configs();
    assert!(h.app.calendar_configs_match(&known));
    assert_eq!(h.app.calendar_configs_match(&[]),known.is_empty());
}

#[test]
fn calendar_picker_drops_editor_glass_geometry(){
    // 日期/时间选择器整页替换日程表单；若仍发布 Cal* 透镜几何，shader 只剩白边，
    // 在日历网格/时间滚轮上留下新建日程页按钮的空心胶囊轮廓（用户实测）。
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.skin=crate::model::Skin::Liquid;
    h.app.open_calendar_editor(None);
    let editor_ctls=[crate::app::Ctl::CalAllDay,crate::app::Ctl::CalRem0,crate::app::Ctl::CalRem1,
        crate::app::Ctl::CalRem2,crate::app::Ctl::CalRem3,crate::app::Ctl::CalRem4,
        crate::app::Ctl::CalCancel,crate::app::Ctl::CalSave];
    assert!(editor_ctls.iter().all(|&c|h.app.ctl_geom(c).is_some()),"编辑器页按钮该有透镜几何");
    let date=chrono::NaiveDate::from_ymd_opt(2026,11,27).unwrap();
    h.app.calendar.draft.as_mut().unwrap().picker=Some(crate::calendar_editor::Picker::Date {
        end:false,month:crate::calendar::month_start(date) });
    assert!(editor_ctls.iter().all(|&c|h.app.ctl_geom(c).is_none()),"选择器页不该再发布编辑器透镜几何");
    h.app.calendar.draft.as_mut().unwrap().picker=None;
    assert!(editor_ctls.iter().all(|&c|h.app.ctl_geom(c).is_some()),"关掉选择器后透镜几何要恢复");
}

#[test]
fn todo_glass_controls_align_with_inline_ui(){
    // 待办页改成整卡内联新建后，旧「加一个/改一下」两个按钮已不存在；
    // GPU 控件若仍按旧坐标发布，会在「已完成」统计文字下方多出空玻璃。
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.skin=crate::model::Skin::Liquid;
    h.app.show_page(4);
    h.app.todos.items.push(crate::model::TodoItem::new("任务"));
    let (rect,radius)=h.app.ctl_geom(crate::app::Ctl::TodoAdd).expect("待办添加按钮应有透镜几何");
    assert_eq!(rect,egui::Rect::from_min_size(egui::Pos2::new(326.0,34.0),egui::vec2(45.0,18.0)));
    assert_eq!(radius,9.0);
    let old_area=egui::Rect::from_min_max(egui::Pos2::new(36.0,90.0),egui::Pos2::new(200.0,124.0));
    for ctl in crate::app::Ctl::ALL {
        if let Some((r,_))=h.app.ctl_geom(ctl) {
            assert!(!r.intersects(old_area),"待办页旧按钮位置仍有透镜：{ctl:?} {r:?}");
        }
    }
}

#[test]
fn todo_wrap_shows_two_lines_without_shifting_actions_to_another_item() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    let titles = ["周五下班前把新版报价单发给王老师，附上交付时间表，并确认第二批样品的到货日期。", "今晚值班", "测试一下字符串长度，换行"];
    h.app.todos.items = titles.into_iter().map(crate::model::TodoItem::new).collect();
    h.app.show_page(4);
    h.hover(H::local(170.0, 65.0), 1.0);
    let mut rows = Vec::new();
    for (i, title) in titles.iter().enumerate() {
        let id = egui::Id::unique(("card", true, ("todo", i, *title)));
        let row = h.ctx.read_response(id).expect("三条待办应能同屏").rect;
        let lines: Vec<String> = h.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if row.contains(t.visual_bounding_rect().center()) => Some(t),
            _ => None,
        }).flat_map(|t| t.galley.rows.iter().map(|line| line.glyphs.iter().map(|g| g.chr).collect())).collect();
        assert_eq!(lines.len(), [2, 1, 1][i], "条目 {i} 的行数");
        if i > 0 {
            assert_eq!(lines.concat(), *title);
        } else {
            assert!(!lines[0].contains('…') && lines[1].ends_with('…'));
            assert!(title.starts_with(lines.concat().trim_end_matches('…')));
        }
        for action in ["todo-reminder", "todo-delete"] {
            let button = h.ctx.read_response(egui::Id::unique(("card", true, (action, i)))).unwrap().rect;
            assert!((button.center().y - (row.top() + 9.5)).abs() < 1.0, "操作应与本条待办的首行对齐：{:?} vs {}", button.center(), row.top() + 9.5);
        }
        rows.push(row);
    }
    assert!(rows.windows(2).all(|pair| pair[0].bottom() <= pair[1].top()));
    h.click(H::local(136.0, 79.0));
    assert!(h.app.todos.items[0].done_on.is_some() && h.app.todos.items[1].done_on.is_none());
}

#[test]
fn todo_wrap_can_scroll_to_the_last_double_line_item(){
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.todos.items=(0..5).map(|i|crate::model::TodoItem::new(format!("待办{i}：出门前记得核对设备清单和每件设备的数量"))).collect();
    h.app.show_page(4);
    h.hover(H::local(300.0,60.0),1.0);
    for _ in 0..8 {h.wheel(-40.0);}
    h.frame(vec![]);
    assert_eq!(h.app.page,4);
    let text=h.app.todos.items[4].text.as_str();
    let id=egui::Id::unique(("card",true,("todo",4usize,text)));
    let last=h.ctx.read_response(id).expect("滚到列表末尾须显示最后一条长待办").rect;
    assert!(last.bottom()<=H::local(0.0,124.0).y);
}
