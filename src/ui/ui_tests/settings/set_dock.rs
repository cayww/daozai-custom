//! 设置相关 UI 测试：dock。
use super::super::*;

#[test]
fn oled_shift_waits_for_side_panels_to_finish_closing() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for dock in [crate::model::Dock::Left,crate::model::Dock::Right] {
        let mut h=H::new();h.app.settings.dock=dock;h.app.show_page(0);
        let inside=Some(Pos2::new(if dock==crate::model::Dock::Left {100.0}else{400.0},300.0));
        for _ in 0..300 {side_frame(&mut h,inside);}
        assert!(h.app.open);
        for _ in 0..120 {side_frame(&mut h,None);if !h.app.open {break;}}
        assert!(!h.app.open && h.app.progress()>0.1);
        assert!(!h.app.oled_shift_idle(&h.ctx),"{dock:?} 收起动画期间不能移动");
        for _ in 0..120 {side_frame(&mut h,None);}
        assert!(h.app.oled_shift_idle(&h.ctx),"{dock:?} 动画完成后应恢复位移");
    }
}

#[test]
fn island_position_drag_tracks_screen_coordinates_and_saves_on_release(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let bounds=crate::display_layout::Bounds{left:-2560,top:-400,right:0,bottom:1040};
    // 定制 D3D11 栈的拖动切边仅接了 Top/Left/Right；Bottom 布局能力已融合但未接拖动。
    for dock in [crate::model::Dock::Top,crate::model::Dock::Left,crate::model::Dock::Right] {for ppp in [1.0,1.5] {
        let mut h=H::new();h.app.settings.dock=dock;h.app.settings.island_offset=-40;h.app.settings.save();
        // 起点离居中足够远，90 点位移不会落进居中吸附范围。
        let start=island_drag_header(&mut h,bounds,ppp);
        let before=island_drag_frame(&mut h,bounds,ppp,Some(start),Some(true));
        let delta=if dock.is_side(){Vec2::new(0.0,90.0)}else{Vec2::new(90.0,0.0)};
        let end=start+delta;
        island_drag_frame(&mut h,bounds,ppp,Some(end),None);
        assert!(h.app.settings.island_offset>-40,"{dock:?} / {ppp}：拖动应同步现有位置参数");
        assert_eq!(crate::model::Settings::load().island_offset,-40,"拖动途中不能反复写配置");
        let offset=h.app.settings.island_offset;
        for _ in 0..30{island_drag_frame(&mut h,bounds,ppp,Some(end),None);}
        let after=island_drag_frame(&mut h,bounds,ppp,Some(end),None);
        let movement=before.min-after.min;
        assert!(((if dock.is_side(){movement.y}else{movement.x})-90.0).abs()<6.0,"{dock:?} / {ppp}：窗口应跟随实际鼠标位移，允许整数位置刻度带来的取整误差");
        assert_eq!(if dock.is_side(){movement.x}else{movement.y},0.0,"拖动不能脱离停靠边缘");
        assert_eq!(h.app.settings.island_offset,offset,"窗口跟随鼠标移动后，原地持有不能发生累积漂移");
        island_drag_frame(&mut h,bounds,ppp,Some(end),Some(false));
        assert_eq!(crate::model::Settings::load().island_offset,offset,"松手后应保存位置");
        assert_eq!((h.app.settings.dock,h.app.settings.display_id.as_str()),(dock,""));
    }}
}

#[test]
fn island_position_drag_clamps_to_existing_limits_and_stays_resident(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let bounds=crate::display_layout::Bounds{left:0,top:0,right:1920,bottom:1080};
    for dock in [crate::model::Dock::Top,crate::model::Dock::Left,crate::model::Dock::Right] {for shape in crate::model::IslandShape::ALL {
        let mut h=H::new();h.app.settings.dock=dock;h.app.settings.island_shape=shape;
        let start=island_drag_header(&mut h,bounds,1.0);
        island_drag_frame(&mut h,bounds,1.0,Some(start),Some(true));
        // 1000 已能把偏移夹到上限，又不会越过 Bottom 换边阈值（64）。
        let end=if dock.is_side(){Pos2::new(start.x,1000.0)}else{Pos2::new(1855.0,start.y)};
        for _ in 0..120{island_drag_frame(&mut h,bounds,1.0,Some(end),None);}
        assert!(!h.app.open,"{dock:?} 拖动期间应保持常驻形态");
        assert!(h.app.progress()<0.01,"拖动期间不应保留展开面板");
        assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="10月28日 周三")),"拖动期间不应显示展开顶栏");
        assert_eq!(h.app.settings.island_offset,crate::model::ISLAND_OFFSET_MAX);
        let end=if dock.is_side(){Pos2::new(start.x,80.0)}else{Pos2::new(65.0,start.y)};
        island_drag_frame(&mut h,bounds,1.0,Some(end),None);
        assert_eq!(h.app.settings.island_offset,-crate::model::ISLAND_OFFSET_MAX);
        assert_eq!(h.app.settings.dock,dock);
        island_drag_frame(&mut h,bounds,1.0,Some(end),Some(false));
        let offset=h.app.settings.island_offset;
        for _ in 0..40{island_drag_frame(&mut h,bounds,1.0,Some(start),None);}
        assert_eq!(h.app.settings.island_offset,offset,"松手后不能继续跟着鼠标移动");
    }}
}

#[test]
fn island_position_drag_below_a_top_bar_switches_edges_like_the_bare_screen(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    use crate::model::{Dock,Settings};
    let monitor=crate::display_layout::Bounds{left:0,top:0,right:1920,bottom:1080};
    let display=crate::display_layout::Display{id:"d".into(),label:"d".into(),bounds:monitor,work:crate::display_layout::Bounds{top:28,..monitor},auto_bottom:0,primary:true,dpi:96,refresh_millihertz:60_000};
    let bounds=crate::display_layout::placement_bounds(&display,true);
    for to in [Dock::Left,Dock::Right] {
        let mut h=H::new();h.app.settings.save();
        let start=island_drag_header(&mut h,bounds,1.0);
        island_drag_frame(&mut h,bounds,1.0,Some(start),Some(true));
        let size=Vec2::new(1920.0,1052.0);
        let end=if to==Dock::Left{Pos2::new(0.0,size.y*0.6)}else{Pos2::new(size.x,size.y*0.6)};
        for _ in 0..30{island_drag_frame(&mut h,bounds,1.0,Some(end),None);}
        assert_eq!(h.app.settings.dock,to);
        let back=Pos2::new(size.x*0.5,0.0);
        for _ in 0..30{island_drag_frame(&mut h,bounds,1.0,Some(back),None);}
        assert_eq!(h.app.settings.dock,Dock::Top,"拖回顶栏下沿应能回到顶部");
        island_drag_frame(&mut h,bounds,1.0,Some(back),Some(false));
        assert_eq!(Settings::load().dock,Dock::Top);
        assert!(Settings::load().avoid_top_bar,"拖动不改变避开顶栏设置");
    }
}

#[test]
fn island_position_drag_switches_between_all_three_edges_and_saves_on_release(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    use crate::model::{Dock,IslandShape,Settings};
    let bounds=crate::display_layout::Bounds{left:-2560,top:-400,right:0,bottom:1040};
    // 拖动切边仅本地三边接线；Bottom 只作为静态停靠模式。
    let edges=[Dock::Top,Dock::Left,Dock::Right];
    for from in edges {for to in edges.into_iter().filter(|to|*to!=from) {for ppp in [1.0,1.5] {for shape in IslandShape::ALL {
        let mut h=H::new();h.app.settings.dock=from;h.app.settings.island_shape=shape;h.app.settings.save();
        let start=island_drag_header(&mut h,bounds,ppp);
        island_drag_frame(&mut h,bounds,ppp,Some(start),Some(true));
        let size=Vec2::new(2560.0,1440.0)/ppp;
        let end=match to {Dock::Top=>Pos2::new(size.x*0.6,0.0),Dock::Bottom=>Pos2::new(size.x*0.6,size.y),Dock::Left=>Pos2::new(0.0,size.y*0.6),Dock::Right=>Pos2::new(size.x,size.y*0.6)};
        for _ in 0..30{island_drag_frame(&mut h,bounds,ppp,Some(end),None);}
        assert_eq!(h.app.settings.dock,to,"{from:?} → {to:?} / {ppp} / {shape:?}");
        assert!(!h.app.open && h.app.progress()<0.01,"切换停靠边后仍应显示常驻形态");
        assert_eq!(Settings::load().dock,from,"拖动中不能写入停靠设置");
        let offset=h.app.settings.island_offset;
        for _ in 0..15{island_drag_frame(&mut h,bounds,ppp,Some(end),None);}
        assert_eq!(h.app.settings.island_offset,offset,"换边后持有不能漂移");
        island_drag_frame(&mut h,bounds,ppp,Some(end),Some(false));
        let saved=Settings::load();assert_eq!((saved.dock,saved.island_offset),(to,offset));
        for _ in 0..30{island_drag_frame(&mut h,bounds,ppp,Some(end),None);}
        assert!(!h.app.open,"松手后应留在常驻形态");
        let screen=island_drag_frame(&mut h,bounds,ppp,Some(end),None);
        let resident=h.hit.center()-screen.min.to_vec2();
        for _ in 0..30{island_drag_frame(&mut h,bounds,ppp,Some(resident),None);}
        assert!(!h.app.open,"松手后光标留在岛上不能立即展开");
        for _ in 0..30{island_drag_frame(&mut h,bounds,ppp,None,None);}
        for _ in 0..60{island_drag_frame(&mut h,bounds,ppp,Some(resident),None);}
        assert!(h.app.open,"光标离开再悬停，应能正常展开");
        assert_eq!(h.app.settings.display_id,"");
    }}}}
}

#[test]
fn island_position_drag_keeps_the_edge_in_the_middle_and_does_not_flap_at_corners(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    use crate::model::Dock;
    let bounds=crate::display_layout::Bounds{left:0,top:0,right:1920,bottom:1080};
    let mut h=H::new();let start=island_drag_header(&mut h,bounds,1.0);
    island_drag_frame(&mut h,bounds,1.0,Some(start),Some(true));
    for (point,dock) in [(Pos2::new(500.0,500.0),Dock::Top),(Pos2::new(0.0,500.0),Dock::Left),
        (Pos2::new(960.0,540.0),Dock::Left),(Pos2::new(1250.0,540.0),Dock::Right),(Pos2::new(1000.0,540.0),Dock::Right),
        (Pos2::new(700.0,540.0),Dock::Left),(Pos2::new(4.0,3.0),Dock::Left),
        (Pos2::new(3.0,4.0),Dock::Left),(Pos2::new(100.0,0.0),Dock::Top),
        (Pos2::new(1920.0,500.0),Dock::Right),(Pos2::new(1918.0,3.0),Dock::Right),
        (Pos2::new(1500.0,0.0),Dock::Top)] {
        for _ in 0..5{island_drag_frame(&mut h,bounds,1.0,Some(point),None);}
        assert_eq!(h.app.settings.dock,dock,"光标={point:?}");
        assert!(!h.app.open);
    }
    island_drag_frame(&mut h,bounds,1.0,None,Some(false));
    island_drag_frame(&mut h,bounds,1.0,Some(start),Some(false));
    let dock=h.app.settings.dock;let offset=h.app.settings.island_offset;
    island_drag_frame(&mut h,bounds,1.0,Some(Pos2::new(0.0,500.0)),None);
    assert_eq!((h.app.settings.dock,h.app.settings.island_offset),(dock,offset),"松手后不能继续拖动");
}

#[test]
fn island_position_drag_lifts_on_hold_glides_smoothly_and_snaps_to_center(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let bounds=crate::display_layout::Bounds{left:0,top:0,right:1920,bottom:1080};
    let mut h=H::new();h.app.settings.island_offset=-30;h.app.settings.save();
    let start=island_drag_header(&mut h,bounds,1.0);
    island_drag_frame(&mut h,bounds,1.0,Some(start),Some(true));
    // 原地按住片刻即拿起：面板开始收起，位置不变。
    for _ in 0..20{island_drag_frame(&mut h,bounds,1.0,Some(start),None);}
    assert!(!h.app.open && h.app.progress()<0.5,"按住不动也应拿起岛体");
    assert_eq!(h.app.settings.island_offset,-30);
    // 窗口平滑跟随：一帧跳过去的光标，窗口要分几帧追上，且不按整数刻度跳。
    let travel=1920.0/2.0-crate::display_layout::ISLAND_HALF_EXTENT;
    let to=|units:f32|Pos2::new(start.x+(units+30.0)/100.0*travel,start.y);
    island_drag_frame(&mut h,bounds,1.0,Some(to(-10.0)),None);
    island_drag_frame(&mut h,bounds,1.0,Some(to(-10.0)),None);
    let mid=h.app.placement_offset();
    assert!(mid> -0.30 && mid< -0.10,"窗口应在途中，而不是瞬间到位：{mid}");
    for _ in 0..40{island_drag_frame(&mut h,bounds,1.0,Some(to(-10.0)),None);}
    assert!((h.app.placement_offset()+0.10).abs()<0.003,"持有后应追上光标");
    // 居中附近吸附，离开吸附范围后恢复跟随。
    assert!(h.app.center_guide>0.2 && h.app.center_guide<0.9 && h.app.center_lock_a<0.05,"接近居中时准线渐显，但还没点亮：{}",h.app.center_guide);
    island_drag_frame(&mut h,bounds,1.0,Some(to(2.0)),None);
    assert_eq!(h.app.settings.island_offset,0,"靠近居中应吸附");
    assert!(h.app.center_locked,"吸附后应标记为已居中");
    for _ in 0..30{island_drag_frame(&mut h,bounds,1.0,Some(to(2.0)),None);}
    assert!(h.app.center_guide>0.9 && h.app.center_lock_a>0.9,"居中时准线应清晰可见并切换为已居中配色");
    // 吸住后有滞回：稍微拖出一点仍停在中间，拖得更远才松开。
    island_drag_frame(&mut h,bounds,1.0,Some(to(7.0)),None);
    assert_eq!(h.app.settings.island_offset,0,"居中后轻微偏移不应松开");
    island_drag_frame(&mut h,bounds,1.0,Some(to(12.0)),None);
    assert_eq!(h.app.settings.island_offset,12);
    assert!(!h.app.center_locked);
    island_drag_frame(&mut h,bounds,1.0,Some(to(-28.5)),None);
    assert_eq!(h.app.settings.island_offset,-30,"靠近原位置应吸附回去");
    island_drag_frame(&mut h,bounds,1.0,Some(to(2.0)),None);
    island_drag_frame(&mut h,bounds,1.0,Some(to(2.0)),Some(false));
    assert_eq!(crate::model::Settings::load().island_offset,0,"松手保存吸附后的位置");
    for _ in 0..90{island_drag_frame(&mut h,bounds,1.0,Some(to(2.0)),None);}
    assert_eq!(h.app.placement_offset(),0.0,"落位后回到保存的位置");
}

#[test]
fn island_position_drag_ignores_jitter_and_preserves_header_buttons(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let bounds=crate::display_layout::Bounds{left:0,top:0,right:1920,bottom:1080};
    let mut h=H::new();let start=island_drag_header(&mut h,bounds,1.0);
    island_drag_frame(&mut h,bounds,1.0,Some(start),Some(true));
    island_drag_frame(&mut h,bounds,1.0,Some(start+Vec2::splat(1.0)),None);
    island_drag_frame(&mut h,bounds,1.0,Some(start+Vec2::splat(1.0)),Some(false));
    assert_eq!(h.app.settings.island_offset,0,"轻微手抖不能改变位置");
    let screen=island_drag_frame(&mut h,bounds,1.0,Some(start),None);
    let gear=H::local(394.0,18.0)-screen.min.to_vec2();
    island_drag_frame(&mut h,bounds,1.0,Some(gear),Some(true));
    island_drag_frame(&mut h,bounds,1.0,Some(gear),Some(false));
    assert!(h.app.settings_open,"时间区域拖动不能拦截设置按钮");
    assert_eq!(h.app.settings.island_offset,0);
    h.app.settings_open=false;
    for (page,x,expected) in [(3,330.0,crate::app::Cmd::AddFiles),(6,319.0,crate::app::Cmd::QuotaRefresh)] {
        h.app.show_page(page);
        for _ in 0..60{island_drag_frame(&mut h,bounds,1.0,Some(start),None);}
        let screen=island_drag_frame(&mut h,bounds,1.0,Some(start),None);
        let point=H::local(x,18.0)-screen.min.to_vec2();
        island_drag_frame(&mut h,bounds,1.0,Some(point),Some(true));
        island_drag_frame(&mut h,bounds,1.0,Some(point),Some(false));
        assert!(h.cmds.contains(&expected),"顶部操作按钮应正常响应");
        assert_eq!(h.app.settings.island_offset,0);
    }
}

#[test]
fn delayed_media_samples_keep_the_live_position_and_follow_pause_and_seek(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),position:9.2,duration:120.0,playing:true,sampled_at:Some(std::time::Instant::now()-std::time::Duration::from_millis(600)),..Default::default()};
    h.frame(vec![]);
    assert!(h.app.player.now.position>=9.79,"媒体位置必须包含送到界面之前经过的时间");
    h.media.playing=false;h.media.position=9.4;h.frame(vec![]);
    assert_eq!(h.app.player.now.position,9.4,"暂停不能继续外推");
    h.media.playing=true;h.media.position=4.0;h.media.sampled_at=Some(std::time::Instant::now());h.frame(vec![]);
    assert!((4.0..4.2).contains(&h.app.player.now.position),"跳转后应使用新的播放位置");
    h.media.position=119.9;h.media.sampled_at=Some(std::time::Instant::now()-std::time::Duration::from_secs(1));h.frame(vec![]);
    assert_eq!(h.app.player.now.position,120.0,"外推不能超过歌曲结尾");
}

#[test]
fn kugou_position_advances_without_duration_and_respects_pause_and_seek(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.media=crate::smtc::NowPlaying{source:"kugou".into(),title:"Track".into(),artist:"Artist".into(),position:42.0,duration:0.0,playing:true,sampled_at:Some(std::time::Instant::now()-std::time::Duration::from_millis(600)),..Default::default()};
    h.frame(vec![]);
    assert!(h.app.player.now.position>=42.59,"未知总时长不能阻止真实进度外推");
    h.media.playing=false;h.frame(vec![]);assert_eq!(h.app.player.now.position,42.0);
    h.media.playing=true;h.media.position=12.0;h.media.sampled_at=Some(std::time::Instant::now());h.frame(vec![]);
    assert!((12.0..12.2).contains(&h.app.player.now.position),"拖动后必须跟随新的实际位置");
}

#[test]
fn island_lyrics_pause_returns_to_resident_and_resume_follows_current_position(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|error|error.into_inner());
    let visible=|h:&H,label:&str|h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(text) if text.galley.text()==label));
    for minimal in [false,true] {for synced in [true,false] {
        let mut h=H::new();h.app.settings.minimal=minimal;
        h.power=(Some(75),false);h.app.pomo.running=true;h.app.pomo.remaining=600.0;
        h.app.weather.snapshot=Some(crate::weather::Snapshot{temp:21.0,..Default::default()});
        h.media=crate::smtc::NowPlaying{source:"cloudmusic.exe".into(),title:"Track".into(),artist:"Artist".into(),position:7.0,duration:120.0,..Default::default()};
        for _ in 0..90 {h.frame(vec![]);}
        let resident_width=h.app.current_width();let resident_height=h.hit.height();
        h.app.settings.island_lyrics=true;h.media.playing=true;
        let lyrics=if synced {crate::lyrics::parse_lrc("[00:05]当前歌词\n[00:10]下一句歌词")}else{crate::lyrics::from_plain("没有时间戳的歌词")};
        h.app.set_lyrics("Track","Artist",120.0,lyrics);
        for _ in 0..90 {h.frame(vec![]);}
        assert!(visible(&h,if synced{"当前歌词"}else{"Track"}));
        assert_eq!(h.app.media_poll_interval(),crate::smtc::POLL_LYRICS);
        h.media.playing=false;h.frame(vec![]);
        assert!(h.app.island_lyric().is_none(),"暂停后应退出收起态歌词显示");
        for _ in 0..90 {h.frame(vec![]);}
        assert!(!visible(&h,"当前歌词") && !visible(&h,"Track"));
        assert!((h.app.current_width()-resident_width).abs()<2.0,"暂停后应恢复原常驻宽度");
        assert!((h.hit.height()-resident_height).abs()<0.1);
        assert_eq!(visible(&h,"09:41"),!minimal);
        if !minimal {
            assert!(visible(&h,"21°"),"普通常驻仍应显示天气");
            let secs=h.app.pomo.remaining.ceil() as u32;
            assert!(visible(&h,&format!("{:02}:{:02}",secs/60,secs%60)),"暂停音乐不能隐藏专注倒计时");
        }
        assert!(h.app.settings.island_lyrics && h.app.ly.lyrics.is_some(),"暂停只切换显示形态，应保留开关和歌词缓存");
        assert_eq!(h.app.media_poll_interval(),crate::smtc::POLL_BACKGROUND);
        h.media.position=12.0;for _ in 0..30 {h.frame(vec![]);}
        assert!(!visible(&h,"下一句歌词"));
        h.media.playing=true;for _ in 0..90 {h.frame(vec![]);}
        assert!(visible(&h,if synced{"下一句歌词"}else{"Track"}),"继续播放后应按最新进度恢复歌词或歌名");
        assert!(!visible(&h,"09:41"));
        assert_eq!(h.app.media_poll_interval(),crate::smtc::POLL_LYRICS);
    }}
}

#[test]
fn music_lyric_timing_follows_saved_delay_and_preserves_playback_position(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),position:9.8,duration:120.0,playing:true,..Default::default()};
    h.app.set_lyrics("Track","Artist",120.0,crate::lyrics::parse_lrc("[00:00]第一句\n[00:05]当前歌词\n[00:10]下一句"));
    h.frame(vec![]);
    assert_eq!(h.app.settings.lyric_delay_ms,-350,"未设置时应保留原有提前 0.35 秒的预设");
    assert!((h.app.lyric_position()-10.15).abs()<0.001,"默认应提前 0.35 秒显示，且只应用一次");
    for (delay,position,expected) in [(500,10.2,Some("当前歌词")),(-500,9.8,Some("下一句")),(0,9.8,Some("当前歌词")),(500,0.2,None),(500,0.6,Some("第一句"))]{
        std::fs::write(crate::model::config_dir().join("settings.txt"),format!("lyric_delay_ms={delay}\nisland_lyrics=1\n")).unwrap();
        h.app.settings=crate::model::Settings::load();
        h.media.position=position;h.frame(vec![]);
        assert_eq!(h.app.island_lyric().map(|(_,line)|line),expected,"延时 {delay} ms，播放位置 {position}");
        assert!((h.app.player.now.position-position).abs()<0.001,"调整歌词不应改变播放进度");
        h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);
        for text in ["第一句","当前歌词","下一句"]{
            let active=h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(t) if t.galley.text()==text && t.galley.job.sections[0].format.font_id.size==12.0));
            assert_eq!(active,expected==Some(text),"展开歌词也应使用相同的显示时间");
        }
        h.app.settings.save();
        assert_eq!(crate::model::Settings::load().lyric_delay_ms,delay,"重启后应保留时间调整");
    }
    for (input,expected) in [("invalid",-350),("999999",5000),("-999999",-5000),("",-350)]{
        std::fs::write(crate::model::config_dir().join("settings.txt"),format!("lyric_delay_ms={input}\n")).unwrap();
        assert_eq!(crate::model::Settings::load().lyric_delay_ms,expected);
    }
}

#[test]
fn resident_quota_moves_left_and_releases_battery_space(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.app.settings.pet=false;
    h.power=(Some(80),true);h.quota_accounts(1);
    for _ in 0..90 {h.frame(vec![]);}
    let before=h.quota_centers()[0];let width=h.app.current_width();assert!(before>WIN_W/2.0);
    h.app.settings.show_battery=false;for _ in 0..90 {h.frame(vec![]);}
    let after=h.quota_centers()[0];assert!(after<WIN_W/2.0,"关闭电量后，额度应补到时间左侧");
    assert!(h.app.current_width()<width-20.0,"关闭组件后应释放实际占位");
    h.app.settings.show_battery=true;h.power=(None,false);for _ in 0..90 {h.frame(vec![]);}
    assert!((h.quota_centers()[0]-after).abs()<0.2,"无电池设备应采用相同补位布局");
    h.click(Pos2::new(after,15.0));assert_eq!(h.app.page(),6,"补位后仍可点击额度圆环");
}

#[test]
fn resident_fifth_account_stays_clear_of_clock_and_opens(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.app.settings.pet=false;h.app.settings.show_battery=false;h.quota_accounts(5);
    for _ in 0..90 {h.frame(vec![]);}
    let text_rect=|label:&str|h.shapes.iter().find_map(|shape|match &shape.shape{
        egui::Shape::Text(text) if text.galley.text()==label=>Some(text.visual_bounding_rect()),_=>None,
    }).expect("常驻文字应可见");
    let last=h.app.resident.current().x[crate::bar_layout::quota_slot(4)].unwrap()+WIN_W/2.0;
    assert!(last+13.5+8.0<text_rect("09:41").left());
    h.click(Pos2::new(last,h.region.center().y));assert_eq!(h.app.page(),6);
}

#[test]
#[ignore = "按需导出常驻组件排布与补位动画"]
fn resident_layout_gallery(){
    fn capture(h:&mut H,raster:&mut crate::preview_raster::Raster,t:f64,draw:bool)->Vec<u8>{
        let env=Env{t,clock:"09:41:00".into(),today:"2026-10-31".into(),date:"10月31日 周六".into(),battery:h.power.0,charging:h.power.1,media:h.media.clone(),bt_ready:true,..Default::default()};
        let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H))),time:Some(t),
            viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
        let output=h.ctx.run_ui(raw, |ui|{let win=ui.max_rect();h.app.frame(ui,win,&env);});
        raster.update_textures(&output.textures_delta);let mut rgba=Vec::new();
        if draw {raster.buf.fill([0.09,0.11,0.18,1.0]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);raster.to_rgba8(&mut rgba);}
        raster.free_textures(&output.textures_delta);rgba
    }
    fn demo(battery:bool,accounts:usize,music:bool,focus:bool,pet:bool)->H{
        let mut h=H::new();h.app.settings.show_battery=battery;h.app.settings.pet=pet;h.power=(Some(80),true);h.quota_accounts(accounts);
        for (i,a) in h.app.quota.config.accounts.iter().enumerate(){
            if let Some(Ok(snapshot))=h.app.quota.rows.get_mut(&a.id){
                snapshot.windows[0].remaining=82.0-i as f32*11.0;
                if i%2==0 {snapshot.windows.push(crate::quota::Window{label:"5 小时".into(),seconds:Some(18000),remaining:58.0,reset:None,amount:None});}
            }
        }
        if music {h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),playing:true,duration:120.0,..Default::default()};}
        if focus {h.app.pomo.running=true;h.app.pomo.remaining=1283.0;}
        if pet {h.app.pet.react(crate::extras::PetState::Happy);}
        h
    }
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_RESIDENT_PREVIEW_DIR").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    let scenes=[(true,1,false,false,false),(false,1,false,false,false),(true,3,false,false,false),(false,3,true,false,false),
        (true,3,true,false,false),(false,3,true,true,false),(false,5,false,false,false),(false,2,false,false,true)];
    for (i,(battery,accounts,music,focus,pet)) in scenes.into_iter().enumerate(){
        let mut h=demo(battery,accounts,music,focus,pet);let mut raster=crate::preview_raster::Raster::new(1280,380);
        for frame in 0..90 {
            let rgba=capture(&mut h,&mut raster,frame as f64/60.0,frame==89);
            if frame==89 {image::save_buffer(dest.join(format!("layout-{i}.png")),&rgba,1280,380,image::ColorType::Rgba8).unwrap();}
        }
    }
    let mut h=demo(true,3,true,false,false);let mut raster=crate::preview_raster::Raster::new(1280,380);
    for frame in 0..240 {
        if frame==60 {h.app.settings.show_battery=false;}if frame==180 {h.app.settings.show_battery=true;}
        let rgba=capture(&mut h,&mut raster,frame as f64/60.0,frame%3==0);
        if frame%3==0 {
            let image=image::RgbaImage::from_raw(1280,380,rgba).unwrap();
            image::imageops::crop_imm(&image,200,0,880,80).to_image().save(dest.join(format!("frame-{frame:03}.png"))).unwrap();
        }
    }
    eprintln!("常驻组件预览：{}",dest.display());
}

#[test]
fn kiro_credits_follow_the_ring_on_the_resident_bar(){
    use crate::quota::{Amount,Event,Provider,Snapshot,Window};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.settings.pet=false;
    h.app.quota.config.accounts.push(crate::quota::Account{id:"kiro".into(),provider:Provider::Kiro,alias:"Kiro".into(),source:"kiro.json".into(),slot:None,enabled:true,pinned:true});
    h.app.quota.config.selected="kiro".into();
    h.app.quota_event(Event{id:"kiro".into(),result:Ok(Snapshot{kiro:kiro_snapshot(904.09,1000.0).kiro,plan:"KIRO PRO".into(),at:chrono::Utc::now().timestamp(),
        windows:vec![Window{label:"月度额度".into(),seconds:None,remaining:90.4,reset:None,amount:Some(Amount::new(904.09,1000.0))}],..Default::default()})});
    for _ in 0..60{h.frame(vec![]);}
    assert_eq!(h.app.quota_bar_indices().len(),1,"点数的 Kiro 账号应常驻");
    let slot=crate::bar_layout::quota_slot(0);
    let layout=h.app.resident.current();
    let extra=layout.widths[slot]-27.0;
    assert!(extra>10.0,"环右侧要为点数让出位置：{:?}",layout.widths[slot]);
    let ring=WIN_W/2.0+layout.x[slot].unwrap()-extra/2.0;
    let text=h.shapes.iter().find_map(|shape|match &shape.shape{egui::Shape::Text(t)if t.galley.text()=="904"=>Some(t.visual_bounding_rect()),_=>None}).expect("常驻栏应在环右侧显示剩余点数");
    assert!(text.center().y<30.0,"点数应与图标同一行");
    assert!((text.left()-ring-15.5).abs()<2.5,"点数紧跟环右侧：ring={ring} text={:?}",text);
    h.click(text.center());
    assert_eq!(h.app.page(),6,"点数字也能打开额度页");
}

#[test]
#[ignore = "按需导出 Kiro 常驻栏预览"]
fn kiro_resident_bar_preview(){
    use crate::quota::{Amount,Event,Provider,Snapshot,Window};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_KIRO_PREVIEW_DIR").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    let mut h=H::new();h.app.settings.pet=false;h.app.settings.show_battery=true;h.quota_accounts(1);
    h.app.quota.config.accounts.push(crate::quota::Account{id:"kiro".into(),provider:Provider::Kiro,alias:"Kiro".into(),source:"kiro.json".into(),slot:None,enabled:true,pinned:true});
    h.app.quota_event(Event{id:"kiro".into(),result:Ok(Snapshot{kiro:kiro_snapshot(904.09,1000.0).kiro,plan:"KIRO PRO".into(),at:chrono::Utc::now().timestamp(),
        windows:vec![Window{label:"月度额度".into(),seconds:None,remaining:90.4,reset:None,amount:Some(Amount::new(904.09,1000.0))}],..Default::default()})});
    let wb=h.app.quota.config.connect_workbuddy("preview".into(),"WorkBuddy".into());
    h.app.quota_event(Event{id:wb,result:crate::quota::parse(Provider::WorkBuddy,&serde_json::json!({"code":0,"data":{"Packages":[{"CycleRemainCapacity":"1970"}],"CreditGroups":[{"Kind":"plan_base","CycleRemainCapacity":"1970"}]}}))});
    let mut raster=crate::preview_raster::Raster::new(1280,380);
    for frame in 0..90{
        let t=frame as f64/60.0;let env=Env{t,clock:"12:17:00".into(),battery:Some(80),charging:true,..Default::default()};
        let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(640.0,190.0))),time:Some(t),viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
        let output=h.ctx.run_ui(raw, |ui|{h.app.frame(ui,ui.max_rect(),&env);});
        raster.update_textures(&output.textures_delta);
        if frame==89{
            raster.buf.fill([0.09,0.11,0.18,1.0]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
            image::save_buffer(dest.join("kiro-bar.png"),&rgba,1280,380,image::ColorType::Rgba8).unwrap();
        }
    }
}

#[test]
#[ignore="按需导出 Kiro 常驻刘海岛和胶囊岛，不读取真实账号"]
fn kiro_resident_states_gallery(){
    use crate::quota::{Account,Event,Provider};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_KIRO_PREVIEW_DIR").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    for(skin,theme)in [(crate::model::Skin::Classic,"dark"),(crate::model::Skin::GlassLight,"light")]{for mixed in [false,true]{
        let mut h=H::new();h.app.settings.skin=skin;h.app.settings.pet=false;h.app.settings.show_battery=true;
        h.app.settings.island_shape=if mixed{crate::model::IslandShape::Pill}else{crate::model::IslandShape::Notch};
        if mixed{h.quota_accounts(1);}
        let id="kiro-resident".to_owned();let snapshot=kiro_snapshot(904.09,1000.0);
        h.app.quota.config.accounts.push(Account{id:id.clone(),provider:Provider::Kiro,alias:"Kiro".into(),source:"simulation-kiro.json".into(),slot:Some(snapshot.kiro.as_ref().unwrap().owner.clone()),enabled:true,pinned:true});
        h.app.quota_event(Event{id:id.clone(),result:Ok(snapshot)});
        if mixed{let wb=h.app.quota.config.connect_workbuddy("preview".into(),"WorkBuddy".into());h.app.quota_event(Event{id:wb,result:crate::quota::parse(Provider::WorkBuddy,&serde_json::json!({"code":0,"data":{"Packages":[{"CycleRemainCapacity":"1970"}],"CreditGroups":[{"Kind":"plan_base","CycleRemainCapacity":"1970"}]}}))});}
        h.app.quota.config.selected=id.clone();let mut raster=crate::preview_raster::Raster::new(1280,380);
        for frame in 0..90{
            let t=frame as f64/60.0;let env=Env{t,clock:"12:17:00".into(),today:"2026-11-11".into(),date:"11月11日 周三".into(),battery:Some(80),charging:true,..Default::default()};
            let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(640.0,190.0))),time:Some(t),viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
            let output=h.ctx.run_ui(raw, |ui|{h.app.frame(ui,ui.max_rect(),&env);});raster.update_textures(&output.textures_delta);
            if frame==89{
                assert_eq!(h.app.quota_bar_indices().len(),if mixed{3}else{1});
                assert!(output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="904")),"常驻栏应显示剩余点数");
                raster.buf.fill([0.20,0.24,0.32,1.0]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                let image=image::RgbaImage::from_raw(1280,380,rgba).unwrap();let width=(h.app.current_width()*2.0+72.0).ceil().clamp(300.0,1280.0) as u32;
                image::imageops::crop_imm(&image,(1280-width)/2,0,width,130).to_image().save(dest.join(format!("{theme}-{}.png",if mixed{"residentmixed"}else{"resident"}))).unwrap();
            }raster.free_textures(&output.textures_delta);
        }
    }}
}

#[test]
fn mascot_stays_beside_the_clock_and_all_resident_components(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.settings.pet=false;h.power=(Some(80),true);h.quota_accounts(5);
    h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),playing:true,duration:120.0,..Default::default()};
    h.app.pomo.running=true;h.app.pomo.remaining=1200.0;
    for _ in 0..120 {h.frame(vec![]);}let width=h.app.current_width();
    h.app.settings.pet=true;for _ in 0..120 {h.frame(vec![]);}
    assert!((h.app.current_width()-width-44.0).abs()<0.1,"岛仔应有独立常驻位置");
    assert_eq!(h.quota_centers().len(),5,"五个常驻账号均显示额度环");
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="09:41")),"岛仔与时钟共存");
    assert!(h.shapes.iter().filter(|s|matches!(&s.shape,egui::Shape::Path(p) if p.points.len()==13 && (p.stroke.width-3.6).abs()<0.01)).count()>=2,"没有闲置或悬停也应显示眼睛");
}

/// 上游 v0.6.73：功耗指标是「可选」的——本机采不到显卡功耗时那一格自动隐藏，
/// 顺序按设置里的拖拽顺序，并且勾选与顺序要能持久化。
#[test]
fn resident_power_is_optional_sorted_and_persisted() {
    use crate::performance::{BarStyle, GpuPowerKind, Metric};
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    h.app.settings.visible_pages[crate::app::PERFORMANCE_PAGE] = true;
    h.app.settings.show_performance = true;
    h.app.settings.performance_bar = BarStyle::Custom;
    let mask = Metric::CpuPower.bit() | Metric::GpuPower.bit();
    h.app.settings.performance_metrics = mask;
    h.app.settings.performance_metric_order = vec![Metric::GpuPower, Metric::CpuPower];
    assert!(h.app.performance_on_bar());
    // 还没有显卡功耗读数：只剩 CPU 功耗这一格。
    assert_eq!(h.app.live_performance_metrics(), Metric::CpuPower.bit());
    h.app.performance.latest.cpu_watts = Some(13.2);
    h.app.performance.latest.gpu_watts = Some(54.3);
    h.app.performance.latest.gpu_power_kind = Some(GpuPowerKind::Board);
    assert!(h.app.performance_on_bar());
    let raw = egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(440.,80.))),..Default::default()};
    let out = h.ctx.run_ui(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let origin = egui::pos2(30., 20.);
            let clip = Rect::from_min_size(origin, egui::vec2(380., 30.));
            h.app.paint_performance_bar(&crate::paint::Card::new(ui, origin, clip), 190.);
        });
    });
    let x = |value: &str| out.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(t) if t.galley.text() == value => Some(t.pos.x),
        _ => None,
    }).expect(value);
    // 顺序按设置：显卡功耗在左，CPU 功耗在右。
    assert!(x("54.3 W") < x("13.2 W"));
    h.app.performance.latest.gpu_watts = None;
    h.app.performance.latest.cpu_watts = None;
    assert_eq!(h.app.live_performance_metrics(), Metric::CpuPower.bit());
    assert!(h.app.performance_on_bar());
    h.app.settings.save();
    let loaded = crate::model::Settings::load();
    assert_eq!(loaded.performance_metrics, mask);
    assert_eq!(loaded.performance_metric_order, vec![Metric::GpuPower, Metric::CpuPower]);
}

#[cfg(feature = "sdk-js")]
#[cfg(feature = "__upstream_tests_off__")]
#[test]
fn bottom_page_shortcuts_share_a_row_with_dots_on_every_dock() {
    use crate::app::{FOCUS_PAGE,MUSIC_PAGE,TODO_PAGE};
    use crate::model::Dock;

    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let pages=[TODO_PAGE,MUSIC_PAGE,FOCUS_PAGE];
    let control=|h:&H,kind:&str,page:usize| {
        h.ctx.read_response(egui::Id::unique(("card",true,(kind,page)))).map(|r|r.interact_rect)
    };
    let check_arrows=|h:&H,visible| {
        for id in ["nav-l","nav-r"] {
            assert_eq!(h.ctx.read_response(egui::Id::unique(("card",true,id))).is_some(),visible,
                "{:?} 停靠时 {id} 的翻页热区显示错误",h.app.settings.dock);
        }
    };
    let highlight=|h:&H, area:Rect| h.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Rect(rect) if rect.fill.a()>0 && area.contains_rect(rect.rect)
            && rect.rect.center().distance(area.center())<0.1 => Some(rect.fill),
        _ => None,
    }).expect("当前功能应有选中底色");
    let settle=|h:&mut H| {
        for _ in 0..100 {frame_control_draw(h,None,vec![]);}
    };
    let click=|h:&mut H,pos:Pos2| {
        frame_control_draw(h,Some(pos),vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true,false] {
            frame_control_draw(h,Some(pos),vec![egui::Event::PointerButton {
                pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default(),
            }]);
        }
    };

    for dock in [Dock::Top,Dock::Bottom,Dock::Left,Dock::Right] {
        let mut h=H::new();
        install_page_shortcuts_fixture(&mut h);
        h.app.plugins.enable(SHORTCUT_FIXTURE_ID,true).unwrap();
        h.app.settings.dock=dock;
        assert!(h.app.settings.show_page_shortcuts);
        h.app.settings.visible_pages=std::array::from_fn(|page|pages.contains(&page));
        h.app.settings.page_order.rotate_left(TODO_PAGE);
        h.app.show_page(TODO_PAGE);
        settle(&mut h);
        assert_eq!(h.app.expanded_height(),PH+24.0);
        check_arrows(&h,true);

        let shortcuts=pages.map(|page|control(&h,"page-shortcut",page).expect("应显示已启用页面的快捷图标"));
        let dots=pages.map(|page|control(&h,"dot",page).expect("应显示已启用页面的页码点"));
        assert!(shortcuts.windows(2).all(|pair|pair[0].right()<=pair[1].left()));
        assert!(dots.windows(2).all(|pair|pair[0].center().x<pair[1].center().x));
        assert!(shortcuts[2].right()<=dots[0].left());
        let row_y=shortcuts[0].center().y;
        assert!(shortcuts.iter().chain(&dots).all(|rect|(rect.center().y-row_y).abs()<0.1),"{dock:?} 停靠的快捷图标和页码点应在同一排");
        for page in 0..h.app.settings.visible_pages.len() {
            if !pages.contains(&page) {
                assert!(control(&h,"page-shortcut",page).is_none());
                assert!(control(&h,"dot",page).is_none());
            }
        }

        let todo_color=highlight(&h,shortcuts[0]);
        click(&mut h,shortcuts[1].center());
        assert_eq!(h.app.page(),MUSIC_PAGE);
        settle(&mut h);
        let music=control(&h,"page-shortcut",MUSIC_PAGE).unwrap();
        assert_ne!(highlight(&h,music),todo_color,"音乐和待办的选中底色应不同");
        let dot=control(&h,"dot",FOCUS_PAGE).unwrap();
        click(&mut h,dot.center());
        assert_eq!(h.app.page(),FOCUS_PAGE);

        let settings_path=crate::model::config_dir().join("settings.txt");
        h.app.settings.save();
        let settings=std::fs::read_to_string(&settings_path).unwrap();
        std::fs::write(&settings_path,format!("{settings}\nhide_page_arrows=1\n")).unwrap();
        h.app.settings=crate::model::Settings::load();
        settle(&mut h);
        check_arrows(&h,false);
        // 隐藏箭头后 GPU 透镜也必须消失，否则会留下两颗没有图标的液态玻璃。
        assert!(h.app.ctl_geom(crate::app::Ctl::NavL).is_none(),"隐藏箭头后左侧 GPU 玻璃应消失");
        assert!(h.app.ctl_geom(crate::app::Ctl::NavR).is_none(),"隐藏箭头后右侧 GPU 玻璃应消失");
        assert!(control(&h,"page-shortcut",FOCUS_PAGE).is_some());
        let pos=control(&h,"dot",FOCUS_PAGE).unwrap().center();
        frame_control_draw(&mut h,Some(pos),vec![egui::Event::PointerMoved(pos),egui::Event::MouseWheel {
            unit:egui::MouseWheelUnit::Point,delta:Vec2::new(0.0,-40.0),modifiers:Default::default(),
            phase:egui::TouchPhase::Move,source:egui::MouseWheelSource::Wheel
        }]);
        assert_eq!(h.app.page(),TODO_PAGE,"隐藏箭头后仍应能用滚轮翻页");
        h.app.show_page(FOCUS_PAGE);

        h.app.settings.show_page_shortcuts=false;
        settle(&mut h);
        assert_eq!(h.app.expanded_height(),PH);
        assert!(control(&h,"page-shortcut",FOCUS_PAGE).is_none());
        assert!(control(&h,"dot",FOCUS_PAGE).is_some());
        check_arrows(&h,true);

        h.app.settings.show_page_shortcuts=true;
        h.app.plugins.enable(SHORTCUT_FIXTURE_ID,false).unwrap();
        settle(&mut h);
        check_arrows(&h,true);
        h.app.plugins.enable(SHORTCUT_FIXTURE_ID,true).unwrap();
        h.app.settings.visible_pages=std::array::from_fn(|page|page==FOCUS_PAGE);
        settle(&mut h);
        assert_eq!(h.app.expanded_height(),PH);
        assert!(control(&h,"page-shortcut",FOCUS_PAGE).is_none());
        assert!(control(&h,"dot",FOCUS_PAGE).is_none());
    }
}

#[cfg(feature = "__upstream_tests_off__")]
#[test]
fn hold_open_side_docks_only_expose_complete_hit_targets() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for dock in [crate::model::Dock::Left,crate::model::Dock::Right] {
        let mut h=H::new();
        h.app.settings.dock=dock;
        h.app.settings.island_size=105;
        h.app.show_page(3);
        let id=egui::Id::unique(("card",true,"hold-open"));
        for _ in 0..100 {
            frame_control_draw(&mut h,None,vec![]);
            if let Some(button)=h.ctx.read_response(id) {
                assert!((button.rect.width()-25.0).abs()<0.01 && (button.rect.height()-26.0).abs()<0.01);
            }
        }
        let pin=h.ctx.read_response(id).unwrap().rect.center();
        frame_control_draw(&mut h,Some(pin),vec![egui::Event::PointerMoved(pin)]);
        for pressed in [true,false] {
            let event=egui::Event::PointerButton{pos:pin,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
            frame_control_draw(&mut h,Some(pin),vec![event]);
        }
        h.app.go(4,1.0);
        for _ in 0..100 {frame_control_draw(&mut h,None,vec![]);}
        assert!(h.ctx.read_response(id).is_some());
    }
}

#[test]
fn resident_components_can_be_dragged_saved_and_reset(){
    use crate::bar_layout::{CLOCK,BATTERY,WEATHER};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    fn draw(h:&mut H,events:Vec<egui::Event>,slot:usize)->[Pos2;2]{
        let mut points=[Pos2::ZERO;2];
        h.t+=0.02;
        let out=h.ctx.run_ui(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(600.0,300.0))),time:Some(h.t),events,..Default::default()}, |ui|{egui::CentralPanel::default().show(ui,|ui|{h.app.resident_order_settings(ui);for (index,slot) in [slot,BATTERY].into_iter().enumerate(){points[index]=ui.ctx().read_response(ui.scope_id().with(("resident-icon",slot))).expect("暂未显示的组件也应可以独立拖动").rect.center();}});});
        h.shapes=out.shapes;points
    }
    fn point(h:&H,label:&str)->Pos2{h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text()==label=>Some(t.visual_bounding_rect().center()),_=>None}).unwrap()}
    for slot in [CLOCK,WEATHER] {
    let mut h=H::new();
    draw(&mut h,vec![],slot);let [from,to]=draw(&mut h,vec![],slot);
    let button=|pos,pressed|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
    draw(&mut h,vec![egui::Event::PointerMoved(from),button(from,true)],slot);
    draw(&mut h,vec![egui::Event::PointerMoved(from+egui::vec2(0.0,10.0))],slot);
    draw(&mut h,vec![egui::Event::PointerMoved(to)],slot);
    for _ in 0..3{draw(&mut h,vec![],slot);}
    draw(&mut h,vec![button(to,false)],slot);
    assert_eq!(h.app.settings.resident_order.first(),Some(&slot.into()));
    assert!(h.app.settings.resident_order.contains(&BATTERY.into()));
    h.app.settings.save();assert_eq!(crate::model::Settings::load().resident_order,h.app.settings.resident_order);
    let reset=point(&h,"恢复默认");draw(&mut h,vec![egui::Event::PointerMoved(reset),button(reset,true)],slot);draw(&mut h,vec![button(reset,false)],slot);
    assert!(h.app.settings.resident_order.is_empty());
    }
}

#[test]
fn clock_seconds_keep_resident_spacing_and_digit_width(){
    use crate::bar_layout::{CLOCK,WEATHER};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for period in 0..=2 {for twelve in [false,true] {
        let mut h=H::new();h.app.settings.pet=false;h.app.settings.clock_seconds=true;
        h.app.settings.clock_period=period;h.app.settings.clock_12h=twelve;
        h.quota_accounts(3);h.power=(Some(76),true);
        h.app.weather.snapshot=Some(crate::weather::Snapshot{place:"杭州".into(),temp:19.0,..Default::default()});
        for reversed in [false,true] {
            h.app.settings.resident_order=crate::bar_layout::DEFAULT_ORDER.map(crate::bar_layout::ResidentItem::Builtin).to_vec();
            if reversed {h.app.settings.resident_order.reverse();}
            for _ in 0..90 {h.frame(vec![]);}
            let digits=if twelve {"9:41:00"}else{"09:41:00"};
            let text=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()==digits=>Some(t.visual_bounding_rect()),_=>None}).expect("收起时应显示秒数");
            let temp=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()=="19°"=>Some(t.visual_bounding_rect()),_=>None}).unwrap();
            assert!(!text.expand(4.0).intersects(temp),"时钟和天气应保持间距");
            let layout=h.app.resident.current();
            assert!((layout.x[CLOCK].unwrap()-layout.x[WEATHER].unwrap()).abs()>(layout.widths[CLOCK]+layout.widths[WEATHER])/2.0,"排列反转后仍需预留秒数宽度");
        }
        let _=h.ctx.run_ui(Default::default(), |ui|{egui::CentralPanel::default().show(ui,|ui|{
            let c=crate::paint::Card::new(ui,Pos2::ZERO,ui.max_rect());
            let widths:Vec<_>=(0..60).map(|second|crate::paint::clock_width(&c,&h.app.settings.clock_text(&format!("09:41:{second:02}")),crate::theme::size::PILL_CLOCK)).collect();
            assert!(widths.iter().all(|w|(w-widths[0]).abs()<0.01),"秒数变化不应改变时钟占位");
        });});
        h.app.show_page(0);h.hover(H::local(200.0,40.0),1.0);
        assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()==if twelve{"9:41:00"}else{"09:41:00"})),"展开后顶栏也应显示秒数");
        h.t+=5.0;
        for dock in [crate::model::Dock::Left,crate::model::Dock::Right] {
            h.app.settings.dock=dock;
            for _ in 0..90 {side_frame(&mut h,Some(Pos2::new(250.0,580.0)));}
            assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()=="00")),"侧边收起时应显示秒数");
        }
    }}
}

#[test]
#[ignore="按需导出左右停靠的实际画面"]
fn side_dock_gallery(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_FEATURE_PREVIEW_DIR").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    let (w,hgt)=(crate::side_dock::SIDE_W,crate::side_dock::SIDE_H);
    for (dock,shape,skin) in [(crate::model::Dock::Left,crate::model::IslandShape::Notch,crate::model::Skin::Classic),(crate::model::Dock::Right,crate::model::IslandShape::Pill,crate::model::Skin::Cream)] {
        let tag=format!("{}-{}",dock.key(),shape.key());
        let mut h=H::new();let mut r=feature_raster_sized(w,hgt);
        h.app.settings.dock=dock;h.app.settings.island_shape=shape;h.app.settings.skin=skin;h.app.settings.pet=false;
        h.app.player.now.title="晴天".into();h.app.player.now.artist="周杰伦".into();h.app.player.now.playing=true;h.app.player.now.source="cloudmusic.exe".into();
        let away=Some(Pos2::new(w/2.0,hgt-10.0));
        shoot_side(&mut h,&mut r,&dest,&format!("side-{tag}-collapsed"),60,away);
        let edge_x=if dock==crate::model::Dock::Left{8.0}else{w-8.0};
        shoot_side(&mut h,&mut r,&dest,&format!("side-{tag}-hover"),8,Some(Pos2::new(edge_x,hgt/2.0)));
        shoot_side(&mut h,&mut r,&dest,&format!("side-{tag}-opening"),12,Some(Pos2::new(edge_x,hgt/2.0)));
        shoot_side(&mut h,&mut r,&dest,&format!("side-{tag}-open"),70,Some(Pos2::new(edge_x,hgt/2.0)));
        h.app.show_page(4);
        shoot_side(&mut h,&mut r,&dest,&format!("side-{tag}-todo"),50,Some(Pos2::new(edge_x,hgt/2.0)));
        shoot_side(&mut h,&mut r,&dest,&format!("side-{tag}-closed"),320,away);
        h.app.alert("待办到时间了","回复设计评审意见",4,false);
        shoot_side(&mut h,&mut r,&dest,&format!("side-{tag}-notice"),40,away);
    }
    // 播放音乐 + 专注中 + 毛玻璃；极简模式；侧边提示。
    SIDE_MUSIC.store(true,std::sync::atomic::Ordering::Relaxed);
    let mut h=H::new();let mut r=feature_raster_sized(w,hgt);
    h.app.settings.dock=crate::model::Dock::Left;h.app.settings.skin=crate::model::Skin::GlassDark;
    h.app.pomo.running=true;h.app.pomo.remaining=1430.0;
    side_quota_fixture(&mut h);
    let away=Some(Pos2::new(w/2.0,hgt-10.0));
    shoot_side(&mut h,&mut r,&dest,"side-left-glass-busy",60,away);
    shoot_side(&mut h,&mut r,&dest,"side-left-glass-open",70,Some(Pos2::new(8.0,hgt/2.0)));
    shoot_side(&mut h,&mut r,&dest,"side-left-glass-closed",120,away);
    h.app.code_copied("1");
    shoot_side(&mut h,&mut r,&dest,"side-left-toast",20,away);
    SIDE_MUSIC.store(false,std::sync::atomic::Ordering::Relaxed);
    let mut h=H::new();let mut r=feature_raster_sized(w,hgt);
    h.app.settings.dock=crate::model::Dock::Right;h.app.settings.minimal=true;
    shoot_side(&mut h,&mut r,&dest,"side-right-minimal",60,away);
}

#[test]
fn side_dock_stacks_ai_quota_and_opens_the_account(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let (w,hgt)=(crate::side_dock::SIDE_W,crate::side_dock::SIDE_H);
    let mut h=H::new();h.app.settings.dock=crate::model::Dock::Left;
    let (wb,_)=side_quota_fixture(&mut h);
    let away=Some(Pos2::new(w/2.0,hgt-5.0));
    for _ in 0..60 {side_frame(&mut h,away);}
    let items=h.app.quota_side_items();
    assert_eq!(items.len(),h.app.quota.config.pinned_indices().len());
    let order:Vec<_>=items.iter().map(|(i,_)|h.app.quota.config.accounts[*i].provider).collect();
    assert!(items.iter().any(|(i,_)|h.app.quota.config.accounts[*i].id==wb),"WorkBuddy 应在竖向额度里");
    // 胶囊变长以容纳额度，仍完整留在画布内并竖直居中。
    let out=side_frame(&mut h,away);
    assert!(out.hit.height()>32.0+38.0*2.0,"{:?} {order:?}",out.hit);
    assert!(out.hit.top()>0.0 && out.hit.bottom()<hgt);
    // 点击 WorkBuddy 那一项（按竖排顺序算出它的中心）：选中该账号并打开 AI 额度页。
    let top=h.app.island_rect(Rect::from_min_size(Pos2::ZERO,Vec2::new(w,hgt)),h.app.w.pos,h.app.h.pos).top();
    let total=h.app.side_bar_len()-14.0;
    let mut y=top+(h.app.h.pos-total)/2.0;
    for item in h.app.side_items() {
        let height=match item {
            crate::side_dock::SideItem::Quota(i,hh) if h.app.quota.config.accounts[i].id==wb=>{y+=hh/2.0;break;},
            crate::side_dock::SideItem::Quota(_,hh)|crate::side_dock::SideItem::Date(hh)|crate::side_dock::SideItem::Performance(hh)=>hh,
            crate::side_dock::SideItem::Clock=>32.0,
            crate::side_dock::SideItem::Weather=>40.0,
            crate::side_dock::SideItem::Wireless=>37.0,
            crate::side_dock::SideItem::Battery|crate::side_dock::SideItem::PhoneBattery=>20.0,
            crate::side_dock::SideItem::Music=>18.0,
            crate::side_dock::SideItem::Focus|crate::side_dock::SideItem::Bell=>22.0,
            #[cfg(feature="sdk-js")]
            crate::side_dock::SideItem::Pinned(_)=>42.0,
        };
       y+=height;
    }
    let click=Pos2::new(18.0,y);
    side_frame(&mut h,Some(click));
    {
        let (w,hgt)=(w,hgt);
        h.t+=1.0/60.0;
        let env=Env{t:h.t,clock:"09:41:00".into(),cursor:Some(click),..Default::default()};
        for events in [vec![egui::Event::PointerMoved(click),egui::Event::PointerButton{pos:click,button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}],vec![egui::Event::PointerButton{pos:click,button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}]] {
            h.t+=1.0/60.0;
            let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(w,hgt))),time:Some(h.t),focused:true,events,..Default::default()};
            let app=&mut h.app;let env=Env{t:h.t,..env.clone()};
            let _=h.ctx.run_ui(raw, |ui|{app.frame(ui,Rect::from_min_size(ui.max_rect().min,Vec2::new(w,hgt)),&env);});
        }
    }
    assert_eq!(h.app.quota.config.selected,wb);
    assert_eq!(h.app.page(),6);
}

#[test]
fn minimal_side_pill_returns_to_line_while_wechat_is_unread(){
    use crate::model::{Dock,IslandShape};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for dock in [Dock::Right,Dock::Left] {
        let mut h=H::new();
        h.app.settings.dock=dock;
        h.app.settings.island_shape=IslandShape::Pill;
        h.app.settings.minimal=true;
        h.app.settings.wechat_notifications=true;
        for _ in 0..90 {side_frame_with(&mut h,None);}
        let idle=side_frame_with(&mut h,None);
        h.app.receive_wechat_reminder_from(4242,0x1234);
        for _ in 0..30 {side_frame_with(&mut h,None);}
        assert_eq!(h.app.notice.as_ref().and_then(|a|a.messenger()),Some(crate::app::Messenger::Wechat));
        for _ in 0..480 {side_frame_with(&mut h,None);}
        let collapsed=side_frame_with(&mut h,None);
        assert!(h.app.notice.is_none() && collapsed.notice_hit.is_none());
        assert_eq!(h.app.pending_messengers.len(),1);
        assert_eq!(collapsed.hit,idle.hit,"{dock:?} 有未读时也应收回细线");
        assert_eq!(collapsed.region,idle.region);
        let edge=Some(idle.hit.center());
        for _ in 0..90 {side_frame_with(&mut h,edge);}
        assert!(h.app.open && side_frame_with(&mut h,edge).notice_hit.is_some());
    }
}

#[test]
fn side_dock_auto_minimal_follows_avoidance(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let (w,hgt)=(crate::side_dock::SIDE_W,crate::side_dock::SIDE_H);
    let mut h=H::new();h.app.settings.dock=crate::model::Dock::Right;h.app.settings.browser_minimal=true;
    let away=Some(Pos2::new(w/2.0,hgt-5.0));
    for _ in 0..60 {side_frame(&mut h,away);}
    let normal=side_frame(&mut h,away).hit;
    h.browser_at_top=Some(true);
    let mut out=side_frame_with(&mut h,away);
    for _ in 0..60 {out=side_frame_with(&mut h,away);}
    assert!(out.hit.width()<normal.width() && out.hit.height()<normal.height(),"避让时收成贴边细线：{:?} → {:?}",normal,out.hit);
    h.browser_at_top=Some(false);
    for _ in 0..60 {out=side_frame_with(&mut h,away);}
    assert!((out.hit.height()-normal.height()).abs()<1.0,"离开后恢复：{:?}",out.hit);
}

#[test]
fn bottom_dock_region_flips_to_lower_half_of_canvas(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.settings.dock=crate::model::Dock::Bottom;
    let bounds=crate::display_layout::Bounds{left:0,top:0,right:1920,bottom:1080};
    let ppp=1.0;
    // 光标放在底部岛体应在的位置：画布下半部。
    let pointer=Some(Pos2::new(320.0,WIN_H-24.0));
    for _ in 0..3 {island_drag_frame(&mut h,bounds,ppp,pointer,None);}
    // 底部停靠的命中区与裁剪区必须落在窗口下半部——上游 orient 翻转的效果。
    assert!(h.hit.center().y>WIN_H/2.0,"底部停靠命中区应在下半部：{:?}",h.hit);
    assert!(h.region.center().y>WIN_H/2.0,"底部停靠裁剪区应翻转到下半部（漏 orient 会停在顶部）：{:?}",h.region);
    assert!(h.region.contains_rect(h.hit.shrink(1.0)),"裁剪区应覆盖命中区：region={:?} hit={:?}",h.region,h.hit);
    // 胶囊底部停靠：贴边留白只能向下扩到画布底，不能把整个上半部都纳入窗口区域，
    // 否则岛体上方一大片透明区域会挡住下层窗口的点击。
    h.app.settings.island_shape=crate::model::IslandShape::Pill;
    for _ in 0..3 {island_drag_frame(&mut h,bounds,ppp,pointer,None);}
    assert!(h.region.top()>WIN_H/2.0,"底部胶囊的窗口区域不能延伸到画布上半部：{:?}",h.region);
}

#[test]
fn messenger_notifications_stay_right_and_move_outside_expanded_panel(){
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.settings.wechat_notifications=true;
    h.frame(vec![]);h.app.receive_wechat_reminder();
    for _ in 0..360{h.frame(vec![]);}
    let badge=|h:&H|h.ctx.read_response(egui::Id::unique(("card",true,"微信"))).unwrap().rect;
    assert!(badge(&h).left()>WIN_W/2.0);
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.5);
    assert!(h.app.open && badge(&h).left()>WIN_W/2.0);
    assert!((badge(&h).left()-(WIN_W/2.0+crate::app::PW/2.0+crate::app::UNREAD_GAP)).abs()<1.0,"展开后与面板留一小段间距 {:?}",badge(&h));
    let center=badge(&h).center();
    assert!(h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Rect(r)
        if r.rect.contains(center) && (r.rect.width()-crate::app::UNREAD_W).abs()<0.1 && (r.rect.height()-crate::app::UNREAD_W).abs()<0.1)),"一个图标时是正圆");
    h.click(badge(&h).center());
    assert!(h.cmds.contains(&crate::app::Cmd::ViewMessenger(crate::app::Unread::of(crate::app::Messenger::Wechat))));
}

#[test]
fn messenger_notifications_side_docks_keep_one_column(){
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for dock in [crate::model::Dock::Left,crate::model::Dock::Right]{
        let mut h=H::new();h.app.settings.dock=dock;h.app.settings.wechat_notifications=true;h.app.settings.read_notifications=true;
        h.app.receive_wechat_reminder();h.app.receive_notification("QQ".into(),"QQ".into(),"测试".into());
        for _ in 0..720{h.frame(vec![]);}
        let win=Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H));
        let stack=h.ctx.read_response(egui::Id::unique(("card",true,"messenger-stack"))).unwrap().rect;
        let bar=h.app.island_rect(win,h.app.w.pos,h.app.h.pos);
        assert!((stack.center().x-bar.center().x).abs()<1.0 && (stack.top()-(bar.bottom()-stack.height()/2.0)).abs()<0.5,"收起时竖胶囊和下方未读整体居中：stack={stack:?} bar={bar:?}");
        h.click(stack.center());for _ in 0..90{h.frame(vec![]);}
        let rect=|name|h.ctx.read_response(egui::Id::unique(("card",true,name))).unwrap().rect;
        let a=rect("微信");let b=rect("QQ");
        assert_eq!(a.center().x,b.center().x);assert!(a.bottom()<=b.top()+0.01);
        let panel=h.app.island_rect(win,crate::app::PW,h.app.expanded_height());
        if dock==crate::model::Dock::Left {assert!(a.left()>=panel.right()+crate::app::UNREAD_GAP-0.5,"左停靠：胶囊在面板右侧");}
        else {assert!(a.right()<=panel.left()-crate::app::UNREAD_GAP+0.5,"右停靠：胶囊在面板左侧");}
        assert!((a.top()-panel.top()-2.0).abs()<1.0 && h.app.unread_top_inset()==0.0,"侧边停靠时顶端与面板对齐");
    }
}

#[test]
fn wireless_settings_page_renders_resident_and_battery_options(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings_open=true;
    h.app.settings_tab=crate::extras::SETTINGS_TAB_WIRELESS;
    h.app.set_page_visible(crate::app::BLUETOOTH_PAGE,true);
    h.ctx.set_embed_viewports(false);
    for _ in 0..2 {
        let time=h.t;
        let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();
        egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
            let id=viewport.ids.this;
            *capture.lock().unwrap()=Some(ctx.run_ui(egui::RawInput{time:Some(time),viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(690.0,560.0))),viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(1.0),..Default::default()})).collect(),..Default::default()}, |ui| (viewport.viewport_ui_cb)(ui)));
        });
        let _root=h.ctx.run_ui(egui::RawInput{time:Some(time),..Default::default()}, |ui| h.app.settings_ui(ui.ctx(),false));
        assert!(output.lock().unwrap().is_some(),"无线设备设置页应完成渲染");
        h.t+=1.0/60.0;
    }
}

#[test]
#[cfg(windows)]
fn settings_window_memory_restores_only_the_child_viewport_and_keeps_live_resizing(){
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.ctx.set_embed_viewports(false);h.app.open_settings();
    let original=(h.app.settings.island_size,h.app.settings.dock,h.app.settings.display_id.clone());
    let size=std::sync::Arc::new(std::sync::Mutex::new(egui::vec2(900.0,600.0)));
    let resized=size.clone();
    egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
        let id=viewport.ids.this;let size=*resized.lock().unwrap();
        let raw=egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,size)),
            viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(1.0),
                inner_rect:Some(Rect::from_min_size(egui::pos2(100.0,140.0),size)),
                outer_rect:Some(Rect::from_min_size(egui::pos2(92.0,100.0),size+egui::vec2(16.0,48.0))),..Default::default()})).collect(),..Default::default()};
        let _=ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui));
    });
    let frame=|h:&mut H|h.ctx.run_ui(egui::RawInput{viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(1.75),..Default::default()})).collect(),..Default::default()}, |ui| h.app.settings_ui(ui.ctx(),false));
    let _=frame(&mut h);h.app.settings_open=false;let _=frame(&mut h);
    *size.lock().unwrap()=egui::vec2(690.0,560.0);h.app.open_settings();let root=frame(&mut h);
    assert!(root.viewport_output.iter().filter(|(id,_)|**id!=egui::ViewportId::ROOT).flat_map(|(_,v)|&v.commands).any(|c|matches!(c,egui::ViewportCommand::OuterPosition(_))),"重开时应恢复子窗口");
    assert!(!root.viewport_output.get(&egui::ViewportId::ROOT).unwrap().commands.iter().any(|c|matches!(c,egui::ViewportCommand::OuterPosition(_)|egui::ViewportCommand::InnerSize(_))));
    *size.lock().unwrap()=egui::vec2(1100.0,700.0);let live=frame(&mut h);
    assert!(!live.viewport_output.values().flat_map(|v|&v.commands).any(|c|matches!(c,egui::ViewportCommand::InnerSize(_))),"正常拖动不能每帧强制恢复旧尺寸");
    assert_eq!((h.app.settings.island_size,h.app.settings.dock,h.app.settings.display_id.clone()),original);
}

/// 上游 v0.6.73：内置接收器的原生读数要一路显示到列表、详情和常驻栏，
/// 且不能退化成「2.4G」这种通用名字（共用 ID 的接收器尤其容易）。
#[test]
#[cfg(windows)]
fn wireless_native_receiver_readings_reach_list_detail_and_resident() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for (id, level, icon) in [
        ("VID_258A&PID_01BB", 50, crate::bt::DeviceKind::Keyboard),
        ("VID_373B&PID_11D9", 95, crate::bt::DeviceKind::Mouse),
    ] {
        let mut h=H::new();
        h.app.settings.visible_pages[crate::app::BLUETOOTH_PAGE]=true;
        h.app.settings.bluetooth_battery_notifications=false;
        let receiver=crate::bt::native_receiver_fixture(id,level);
        // 两台设备才走列表；只有一台时直接进详情。
        let other=if id=="VID_258A&PID_01BB" {"VID_373B&PID_11D9"} else {"VID_258A&PID_01BB"};
        h.receivers=vec![receiver.clone(),crate::bt::native_receiver_fixture(other,76)];
        h.app.show_page(crate::app::BLUETOOTH_PAGE);
        h.hover(Pos2::new(200.0,100.0),1.0);
        let texts=|h:&H| -> Vec<String> {
            h.shapes.iter().filter_map(|cl|if let egui::Shape::Text(t)=&cl.shape{Some(t.galley.text().to_string())}else{None}).collect()
        };
        let label=format!("{level}%");
        // 定制版会在名字上方画一个「2.4G」类型徽标，所以这里不断言「没有 2.4G」，
        // 而是断言列表里出现了 receivers 表解析出的具体型号（名字过长会被截断，只比前缀）。
        let head=receiver.name.chars().take(8).collect::<String>();
        assert!(texts(&h).contains(&label),"列表要显示原生读数");
        assert!(texts(&h).iter().any(|s|s.starts_with(&head)),"列表要显示解析出的具体型号：{head}");
        assert_eq!(h.app.wireless_devices[0].name,receiver.name,"设备名应来自 receivers 表");
        assert_eq!(h.app.wireless_devices[0].icon_kind(),icon);
        let tile=h.ctx.read_response(egui::Id::unique(("card",true,("wireless-device",receiver.id.as_str())))).unwrap();
        h.click(tile.rect.center());
        h.frame(vec![]);
        assert_eq!(h.app.wireless_focus.as_deref(),Some(receiver.id.as_str()),"点卡片要进详情");
        assert!(texts(&h).contains(&label),"详情页要显示原生读数");
        assert!(texts(&h).iter().any(|s|s.starts_with(&head)),"详情页要显示具体型号");
        assert_eq!(h.app.wireless_resident().iter().find(|d|d.id==receiver.id).unwrap().icon_kind(),icon,
            "常驻栏图标也要跟随设备类型");
    }
}
