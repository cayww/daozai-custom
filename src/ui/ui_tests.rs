#![allow(dead_code)]
//! 无窗口交互测试：直接向 egui 注入输入事件，验证悬停展开、切页、按钮。
use crate::app::{App, Env, Options, PH, PW, WIN_H, WIN_W};
mod enterprise_messenger;
mod calendar_compatibility;
mod doubao;
mod weather_source;
mod lyrics_switch;
mod health_reminder;
#[cfg(all(windows, feature="sdk-js"))]
mod quota_plugin_ui_tests;
mod module_mail_tests;
mod module_reminder_tests;
mod calendar;
mod focus;
mod mail;
mod misc;
mod music;
mod plugins;
mod settings;
mod system;
mod weather;
use eframe::egui::{self, Pos2, Rect, Vec2};
use std::sync::{Arc, Mutex};

pub(crate) static ENV_LOCK: Mutex<()> = Mutex::new(());

/// egui 0.37 把 DroppedFile 改成 trait；测试里只需要一个带路径的最小实现。
#[derive(Debug)]
struct TestDroppedFile(std::path::PathBuf);
impl egui::DroppedFile for TestDroppedFile {
    fn path(&self) -> &std::path::Path { &self.0 }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}
fn test_dropped_file(path: std::path::PathBuf) -> egui::DroppedFileHandle {
    Arc::new(TestDroppedFile(path))
}
fn font_textures_delta(ctx: &egui::Context) -> egui::TexturesDelta {
    let mut delta = egui::TexturesDelta::default();
    let image = ctx.fonts(|fonts| fonts.image());
    delta.push(
        egui::TextureId::default(),
        egui::epaint::ImageDelta::full(image, egui::TextureOptions::LINEAR),
    );
    delta
}

/// egui 0.35 会把一段 RichText 拆成多个 Text shape（如 "25 分钟" -> "25" + " 分钟"）。
/// 先精确匹配；否则把同一行（y 相近）的片段按 x 排序拼回整行再匹配，返回组合包围盒。
fn find_text_bounds(shapes: &[egui::epaint::ClippedShape], text: &str) -> Option<Rect> {
    if let Some(r) = shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == text => Some(t.visual_bounding_rect()),
        _ => None,
    }) { return Some(r); }
    let mut y_groups: Vec<(f32, Vec<(f32, Rect, &str)>)> = Vec::new();
    for s in shapes {
        if let egui::Shape::Text(t) = &s.shape {
            let r = t.visual_bounding_rect();
            if let Some(g) = y_groups.iter_mut().find(|(y, _)| (y - r.center().y).abs() < 1.5) {
                g.1.push((r.center().x, r, t.galley.text()));
            } else {
                y_groups.push((r.center().y, vec![(r.center().x, r, t.galley.text())]));
            }
        }
    }
    for (_, mut items) in y_groups {
        items.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let joined: String = items.iter().map(|(_, _, s)| *s).collect();
        if joined.contains(text) {
            return items.iter().map(|(_, r, _)| *r).reduce(|a, b| a.union(b));
        }
    }
    None
}

/// 点击用：返回文字所在行的精确中心（egui 0.35 会把 RichText 拆成多个 Text shape）。
fn find_text_click_point(shapes: &[egui::epaint::ClippedShape], text: &str) -> Option<Pos2> {
    if let Some(p) = shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == text && t.opacity_factor > 0.9 => Some(t.visual_bounding_rect().center()),
        _ => None,
    }) { return Some(p); }
    let items: Vec<(f32, Rect, &str)> = shapes.iter().filter_map(|s| match &s.shape {
        egui::Shape::Text(t) => Some((t.visual_bounding_rect().center().y, t.visual_bounding_rect(), t.galley.text())),
        _ => None,
    }).collect();
    let mut seen_y: Vec<f32> = Vec::new();
    for (y, _, _) in &items {
        if seen_y.iter().any(|v| (v - y).abs() < 1.5) { continue; }
        seen_y.push(*y);
        let mut row: Vec<_> = items.iter().filter(|(y2, _, _)| (y2 - y).abs() < 1.5).cloned().collect();
        row.sort_by(|a, b| a.1.center().x.partial_cmp(&b.1.center().x).unwrap());
        // 滑动窗口：找连续片段拼起来恰好等于 text，返回这几段的 union 中心
        for i in 0..row.len() {
            let mut joined = String::new();
            for j in i..row.len() {
                joined.push_str(row[j].2);
                if joined == text || joined.trim_start() == text {
                    return row[i..=j].iter().map(|(_, r, _)| *r).reduce(|a, b| a.union(b)).map(|r| r.center());
                }
                if joined.len() > text.len() + 2 { break; }
            }
        }
    }
    None
}




struct H {
    ctx: egui::Context,
    app: App,
    t: f64,
    cursor: Option<Pos2>,
    cmds:Vec<crate::app::Cmd>,
    region:Rect,
    hit:Rect,
    top_bar_notice:Option<Rect>,
    animating:bool,
    shapes:Vec<egui::epaint::ClippedShape>,
    bt: Vec<crate::bt::Device>,
    receivers: Vec<crate::bt::Device>,
    media: crate::smtc::NowPlaying,
    power: (Option<u8>, bool),
    network: Option<bool>,
    system_idle: Option<f64>,
    screen_locked: bool,
    fullscreen: bool,
    browser_at_top: Option<bool>,
    file_drop_zone:Option<Rect>,
    hovered_files:Vec<egui::HoveredFile>,
    dropped_files:Vec<egui::DroppedFileHandle>,
    /// 本帧向宿主预约的下一帧间隔（没有预约就是 `Duration::MAX`）。
    repaint: std::time::Duration,
    /// 岛体 `FrameOut` 自己请求的下一帧间隔，用来验证液态玻璃帧率档位。
    frame_repaint: std::time::Duration,
}

impl H {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("daozai-test-{}-{}", std::process::id(), rand_id()));
        std::env::set_var("DAOZAI_DATA_DIR", &dir);
        let ctx = egui::Context::default();
        let app = App::new(&ctx, Options { fetch_lyrics: false, pet_idle: 1e9, ..Default::default() });
        Self { ctx, app, t: 0.0, cursor: None,cmds:vec![],region:Rect::NOTHING,hit:Rect::NOTHING,top_bar_notice:None,animating:false,shapes:Vec::new(), bt:Vec::new(), receivers:Vec::new(),media:Default::default(),power:(None,false),network:None,system_idle:None,screen_locked:false,fullscreen:false,browser_at_top:None,file_drop_zone:None,hovered_files:vec![],dropped_files:vec![],repaint:std::time::Duration::MAX,frame_repaint:std::time::Duration::MAX }
    }
    fn frame(&mut self, events: Vec<egui::Event>) {
        self.t += 1.0 / 60.0;
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(crate::app::CANVAS_W, WIN_H))),
            time: Some(self.t),
            events,
            hovered_files:self.hovered_files.clone(),
            dropped_files:std::mem::take(&mut self.dropped_files),
            focused: true,
            ..Default::default()
        };
        self.app.filter_todo_input(&mut raw);
        let env = Env {
            t: self.t,
            clock: "09:41:00".into(),
            today: "2026-10-28".into(),
            date: "10月28日 周三".into(),
            cursor: self.cursor,
            bt: self.bt.clone(),
            bt_ready: true,
            receivers: self.receivers.clone(),
            media:self.media.clone(),
            battery:self.power.0,
            charging:self.power.1,
            network:self.network,
            idle_seconds:self.system_idle,
            screen_locked:self.screen_locked,
            fullscreen_hidden:self.fullscreen && self.app.settings.hide_fullscreen,
            browser_at_top:self.browser_at_top,
            ..Default::default()
        };
        let cmds=&mut self.cmds;
        let region=&mut self.region;
        let hit=&mut self.hit;
        let top_bar_notice=&mut self.top_bar_notice;
        let animating=&mut self.animating;
        let app = &mut self.app;
        let file_drop_zone=&mut self.file_drop_zone;
        let frame_repaint=&mut self.frame_repaint;
        let mut output = self.ctx.run_ui(raw, |ui|{
                let win = Rect::from_min_size(ui.max_rect().min,Vec2::new(WIN_W,WIN_H));
                let frame=app.frame(ui, win, &env);*region=frame.region;*hit=frame.hit;*top_bar_notice=frame.top_bar_notice;*animating=frame.animating;*file_drop_zone=frame.file_drop_zone;*frame_repaint=frame.repaint_after;cmds.extend(frame.cmds);
            });
        self.shapes = std::mem::take(&mut output.shapes);
        self.repaint=output.viewport_output.values().map(|v|v.repaint_delay).min().unwrap_or(std::time::Duration::MAX);
        // egui 0.37 debug-asserts that texture deltas are applied before FullOutput is dropped.
        output.textures_delta.clear();
    }
    fn hover(&mut self, p: Pos2, secs: f64) {
        self.cursor = Some(p);
        let n = (secs * 60.0) as usize;
        for _ in 0..n {
            self.frame(vec![egui::Event::PointerMoved(p)]);
        }
    }
    fn click(&mut self, p: Pos2) {
        self.cursor = Some(p);
        self.frame(vec![egui::Event::PointerMoved(p)]);
        self.frame(vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }]);
        self.frame(vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }]);
    }
    fn click_text(&mut self,label:&str){
        if !self.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()==label))&&self.app.notice.is_some(){self.click_notice_badge();}
        let point=find_text_click_point(&self.shapes,label).unwrap_or_else(||panic!("未找到可点击文字：{label}"));
        self.click(point);
    }
    fn click_notice_badge(&mut self){if self.app.compact_notices(){self.click(Pos2::new(WIN_W/2.0+(self.app.current_width()-44.0)/2.0+26.0,15.0));}}
    fn wheel(&mut self,delta:f32) {
        self.frame(vec![egui::Event::MouseWheel{unit:egui::MouseWheelUnit::Point,delta:Vec2::new(0.0,delta),phase:egui::TouchPhase::Move,modifiers:Default::default(),source:egui::MouseWheelSource::Unknown}]);
    }
    fn picker_frame(&mut self,events:Vec<egui::Event>){
        self.frame(events);
    }
    fn picker_click(&mut self,label:&str){
        for _ in 0..60 {self.picker_frame(vec![]);if (self.app.progress()-1.0).abs()<0.01 {break;}}
        self.picker_frame(vec![]);
        let find=|h:&H|h.shapes.iter().find_map(|shape|match &shape.shape{
            egui::Shape::Text(text) if text.galley.text()==label && shape.clip_rect.contains(text.visual_bounding_rect().center())=>Some(text.visual_bounding_rect().center()),_=>None,
        });
        let point=find(self).unwrap_or_else(||panic!("未找到可见选项：{label}"));
        assert!(self.hit.contains(point),"选项 {label} 超出岛体命中区域");
        self.picker_frame(vec![egui::Event::PointerMoved(point)]);
        for pressed in [true,false]{self.picker_frame(vec![egui::Event::PointerButton{pos:point,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()}]);}
    }
    fn local(x: f32, y: f32) -> Pos2 {
        Pos2::new((WIN_W - PW) / 2.0 + x, y)
    }
    fn quota_accounts(&mut self,count:usize) {
        use crate::quota::{Account,Provider,Snapshot,Window};
        for i in 0..count {
            let id=format!("preview-{i}");
            self.app.quota.config.accounts.push(Account{id:id.clone(),provider:Provider::ALL[i%3],alias:format!("账号 {}",i+1),source:format!("preview-{i}.json").into(),slot:None,enabled:true,pinned:true});
            self.app.quota_event(crate::quota::Event{id,result:Ok(Snapshot{windows:vec![Window{label:"本周".into(),seconds:Some(604800),remaining:100.0,reset:None,amount:None}],..Default::default()})});
        }
    }
    fn quota_centers(&self)->Vec<f32> {
        fn collect(shape:&egui::Shape,out:&mut Vec<f32>) {
            match shape {
                egui::Shape::Vec(shapes)=>for shape in shapes {collect(shape,out);},
                egui::Shape::Path(path) if path.points.len()>50=>{
                    let min=path.points.iter().map(|p|p.x).fold(f32::INFINITY,f32::min);
                    let max=path.points.iter().map(|p|p.x).fold(f32::NEG_INFINITY,f32::max);
                    if (20.0..28.0).contains(&(max-min)) {out.push((min+max)/2.0);}
                },
                egui::Shape::Circle(circle) if (10.0..14.0).contains(&circle.radius) && circle.stroke.width>0.0 && (circle.center.y-15.0).abs()<0.5=>out.push(circle.center.x),
                _=>{},
            }
        }
        let mut out=Vec::new();for shape in &self.shapes {collect(&shape.shape,&mut out);}
        out.sort_by(f32::total_cmp);out
    }
}

fn rand_id() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64
}

fn island_drag_frame(h:&mut H,bounds:crate::display_layout::Bounds,ppp:f32,pointer:Option<Pos2>,pressed:Option<bool>)->Rect {
    use crate::{display_layout,side_dock};
    let dock=h.app.settings.dock;
    let (width,height)=if dock.is_side(){(side_dock::SIDE_W,side_dock::SIDE_H)}else{(WIN_W,WIN_H)};
    let offset=h.app.placement_offset();
    let (x,y)=if dock.is_side(){display_layout::side_origin(bounds,dock,(width,height),side_dock::SIDE_HALF_EXTENT,ppp,offset)}
        else{display_layout::island_origin_offset(bounds,width,ppp,offset)}.unwrap();
    let screen=Rect::from_min_max(Pos2::new((bounds.left-x) as f32/ppp,(bounds.top-y) as f32/ppp),Pos2::new((bounds.right-x) as f32/ppp,(bounds.bottom-y) as f32/ppp));
    let cursor=pointer.map(|p|p+screen.min.to_vec2());
    let mut events=cursor.map(|p|vec![egui::Event::PointerMoved(p)]).unwrap_or_default();
    if let (Some(pos),Some(pressed))=(cursor,pressed){events.push(egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()});}
    h.t+=1.0/60.0;
    let env=Env{t:h.t,clock:"09:41:00".into(),today:"2026-10-28".into(),date:"10月28日 周三".into(),cursor,screen:Some(screen),bt_ready:true,..Default::default()};
    let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(crate::app::CANVAS_W.max(width),height))),time:Some(h.t),events,focused:true,
        viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(ppp),..Default::default()})).collect(),..Default::default()};
    let output=h.ctx.run_ui(raw, |ui|{
        let out=h.app.frame(ui,Rect::from_min_size(ui.max_rect().min,Vec2::new(width,height)),&env);h.region=out.region;h.hit=out.hit;h.cmds.extend(out.cmds);
    });
    h.shapes=output.shapes;
    screen
}

fn island_drag_header(h:&mut H,bounds:crate::display_layout::Bounds,ppp:f32)->Pos2 {
    h.app.show_page(1);
    let mut screen=Rect::NOTHING;
    for _ in 0..90{screen=island_drag_frame(h,bounds,ppp,None,None);}
    h.shapes.iter().find_map(|shape|match &shape.shape{
        egui::Shape::Text(text) if text.galley.text()=="10月28日 周三"=>Some(text.visual_bounding_rect().center()-screen.min.to_vec2()),_=>None,
    }).expect("展开后的日期应可见")
}

fn kiro_snapshot(remaining:f64,limit:f64)->crate::quota::Snapshot{
    crate::quota::parse(crate::quota::Provider::Kiro,&serde_json::json!({"userInfo":{"userId":"ui-kiro-user"},"subscriptionInfo":{"subscriptionTitle":"KIRO PRO"},
        "usageBreakdownList":[{"resourceType":"CREDIT","usageLimitWithPrecision":limit,"currentUsageWithPrecision":limit-remaining,"nextDateReset":4102444800_i64}]})).unwrap()
}

fn mail_code_banner_harness() -> H {
    use crate::mail::{Account, Provider};
    let mut h = H::new();
    h.app.settings.browser_minimal = true;
    h.app.settings.mail_code_popup = true;
    h.browser_at_top = Some(true);
    h.app.mail.accounts = vec![Account {
        email: "test@example.com".into(), provider: Provider::Qq,
        enabled: true, custom: None, use_windows_proxy: false,
    }];
    h
}

fn mail_code_banner_item(uid: u32) -> crate::mail::Item {
    crate::mail::Item {
        account: "test@example.com".into(), uid, time: "09:41".into(),
        received_unix: None, from: "账号中心 482731".into(), subject: "登录验证码 482731".into(),
        code: Some("482731".into()), summary: "登录验证码 482731".into(),
        html: "".into(), links: vec![], meeting: None,
    }
}

fn mail_code_banner_visible(h: &H) -> bool {
    h.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == "482731"))
}

fn frame_control_draw(h:&mut H,cursor:Option<Pos2>,events:Vec<egui::Event>) {
    use crate::side_dock::{SIDE_H,SIDE_W};
    let size=if h.app.settings.dock.is_side(){Vec2::new(SIDE_W,SIDE_H)}else{Vec2::new(WIN_W,WIN_H)};
    let ppp=1.25*h.app.settings.island_scale();
    h.t+=1.0/120.0;
    let env=Env{t:h.t,clock:"09:41:00".into(),today:"2026-10-28".into(),cursor,media:h.media.clone(),
        opaque_surface:true,..Default::default()};
    let win=Rect::from_min_size(Pos2::ZERO,size);
    let raw=egui::RawInput{screen_rect:Some(win),time:Some(h.t),events,focused:true,
        viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{
            native_pixels_per_point:Some(ppp),..Default::default()
        })).collect(),..Default::default()};
    let output=h.ctx.run_ui(raw,|ui|{
        h.app.frame(ui,win,&env);
    });
    h.shapes=output.shapes;
}

#[cfg(feature = "sdk-js")]
const SHORTCUT_FIXTURE_ID: &str = "example.page-shortcuts";

#[cfg(feature = "sdk-js")]
fn install_page_shortcuts_fixture(h: &mut H) {
    let source = crate::model::config_dir().join("shortcut-plugin-source");
    std::fs::create_dir_all(&source).unwrap();
    let manifest = serde_json::json!({
        "id": SHORTCUT_FIXTURE_ID, "name":"快捷切换", "author":"测试", "version":"1.0.0",
        "api":1, "runtime":"assets", "entry":"shortcuts.json", "cover":"cover.png",
        "owner":"pages", "capabilities":["navigation.shortcuts"], "dataVersion":1,
        "permissions":{}, "settings":[]
    });
    let colors = crate::app::PAGE_SHORTCUT_KEYS.iter().enumerate()
        .map(|(index, &key)| (key, format!("#D0{:02X}7D", index*12))).collect::<std::collections::BTreeMap<_,_>>();
    let path = source.join("plugin.json");
    std::fs::write(&path,manifest.to_string()).unwrap();
    std::fs::write(source.join("shortcuts.json"),serde_json::json!({"colors":colors}).to_string()).unwrap();
    std::fs::write(source.join("cover.png"),include_bytes!("../../spike/examples/payday/cover.png")).unwrap();
    h.app.plugins.install(&path).unwrap();
}

fn draw_page_management(h:&mut H,events:Vec<egui::Event>){
    let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();h.t+=0.02;let time=h.t;
    egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
        let id=viewport.ids.this;
        let raw=egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(690.0,1500.0))),time:Some(time),events:events.clone(),viewports:std::iter::once((id,egui::ViewportInfo::default())).collect(),..Default::default()};
        *capture.lock().unwrap()=Some(ctx.run_ui(raw,|ui|(viewport.viewport_ui_cb)(ui)));
    });
    let _=h.ctx.run_ui(Default::default(),|ui|h.app.settings_ui(ui.ctx(),false));
    h.shapes=output.lock().unwrap().take().unwrap().shapes;
}

fn page_management_text_rects<'a>(h:&'a H,label:&'a str)->impl Iterator<Item=Rect>+'a{
    h.shapes.iter().filter_map(move |shape|match &shape.shape{
        egui::Shape::Text(text) if text.galley.text()==label=>{
            let rect=text.visual_bounding_rect();
            shape.clip_rect.contains(rect.center()).then_some(rect)
        }
        _=>None,
    })
}

fn click_page_management(h:&mut H,pos:Pos2){
    for pressed in [true,false] {
        draw_page_management(h,vec![egui::Event::PointerMoved(pos),egui::Event::PointerButton{
            pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default(),
        }]);
    }
}

fn page_management_row_title(h:&H,label:&str,module:bool)->Rect{
    let heading=page_management_text_rects(h,"功能页面").next().unwrap();
    page_management_text_rects(h,label).find(|rect|{
        rect.left()>=heading.left()-2.0 && (rect.center().y>heading.center().y)==module
    }).unwrap_or_else(||panic!("找不到 {label}"))
}

fn page_management_switch(h:&H,label:&str,module:bool)->(Rect,egui::Color32){
    let title=page_management_row_title(h,label,module);
    h.shapes.iter().find_map(|shape|match &shape.shape{
        egui::Shape::Rect(r) if r.rect.size()==egui::vec2(34.0,20.0)
            && r.rect.center().y>title.top() && r.rect.center().y<title.bottom()+24.0
            && shape.clip_rect.contains(r.rect.center())=>Some((r.rect,r.fill)),
        _=>None,
    }).unwrap_or_else(||panic!("找不到 {label} 开关"))
}



/// 新功能画面：按需导出，检查排版。
fn feature_raster()->crate::preview_raster::Raster{crate::preview_raster::Raster::new((crate::app::CANVAS_W*2.0) as usize,(WIN_H*2.0) as usize)}
fn shoot_feature(h:&mut H,raster:&mut crate::preview_raster::Raster,dest:&std::path::Path,name:&str,frames:usize,cursor:Option<Pos2>,today:&str){
    let ppp=2.0;let (w,hgt)=(crate::app::CANVAS_W,WIN_H);
    for f in 0..frames {
        h.t+=1.0/60.0;
        let env=Env{t:h.t,clock:"09:41:00".into(),today:today.into(),date:"11月4日 周三".into(),cursor,bt_ready:true,..Default::default()};
        let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(w,hgt))),time:Some(h.t),focused:true,
            events:cursor.map(|p|vec![egui::Event::PointerMoved(p)]).unwrap_or_default(),
            viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(ppp),..Default::default()})).collect(),..Default::default()};
        let app=&mut h.app;
        let output=h.ctx.run_ui(raw, |ui|{let win=Rect::from_min_size(ui.max_rect().min,Vec2::new(WIN_W,WIN_H));app.frame(ui,win,&env);});
        raster.update_textures(&output.textures_delta);
        let primitives=h.ctx.tessellate(output.shapes,output.pixels_per_point);
        if f+1==frames {
            raster.buf.fill([0.20,0.24,0.32,1.0]);
            raster.draw(&primitives,output.pixels_per_point);
            let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
            let image=image::RgbaImage::from_raw((w*ppp) as u32,(hgt*ppp) as u32,rgba).unwrap();
            let crop_h=(h.app.expanded_height()*ppp+24.0).max(330.0).min(hgt*ppp) as u32;
            image::imageops::crop_imm(&image,200,0,880,crop_h).to_image().save(dest.join(format!("{name}.png"))).unwrap();
        }
        raster.free_textures(&output.textures_delta);
    }
}

static SIDE_MUSIC:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
/// 侧边停靠的画面：画布为 SIDE_W × SIDE_H。
fn shoot_side(h:&mut H,raster:&mut crate::preview_raster::Raster,dest:&std::path::Path,name:&str,frames:usize,cursor:Option<Pos2>){
    let ppp=2.0;let (w,hgt)=(crate::side_dock::SIDE_W,crate::side_dock::SIDE_H);
    for f in 0..frames {
        h.t+=1.0/60.0;
        let mut env=Env{t:h.t,clock:"09:41:00".into(),today:"2026-11-04".into(),date:"11月4日 周三".into(),cursor,bt_ready:true,battery:Some(76),..Default::default()};
        if SIDE_MUSIC.load(std::sync::atomic::Ordering::Relaxed) {env.media.title="晴天".into();env.media.artist="周杰伦".into();env.media.playing=true;env.media.source="cloudmusic.exe".into();env.media.duration=269.0;}
        let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(w,hgt))),time:Some(h.t),focused:true,
            events:cursor.map(|p|vec![egui::Event::PointerMoved(p)]).unwrap_or_default(),
            viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(ppp),..Default::default()})).collect(),..Default::default()};
        let app=&mut h.app;let mut out=None;
        let output=h.ctx.run_ui(raw, |ui|{let win=Rect::from_min_size(ui.max_rect().min,Vec2::new(w,hgt));out=Some(app.frame(ui,win,&env));});
        raster.update_textures(&output.textures_delta);
        if f+1==frames {
            raster.buf.fill([0.20,0.24,0.32,1.0]);
            raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
            let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
            let mut image=image::RgbaImage::from_raw((w*ppp) as u32,(hgt*ppp) as u32,rgba).unwrap();
            // 画出窗口区域（红）与命中区域（绿）的边框，方便检查。
            if let Some(out)=out {
                for (r,color) in [(out.region,image::Rgba([255,80,80,255])),(out.hit,image::Rgba([80,255,120,255]))] {
                    let (x0,y0,x1,y1)=((r.left()*ppp).max(0.0) as u32,(r.top()*ppp).max(0.0) as u32,((r.right()*ppp) as u32).min(image.width()-1),((r.bottom()*ppp) as u32).min(image.height()-1));
                    for x in x0..=x1 {image.put_pixel(x,y0,color);image.put_pixel(x,y1,color);}
                    for y in y0..=y1 {image.put_pixel(x0,y,color);image.put_pixel(x1,y,color);}
                }
            }
            image.save(dest.join(format!("{name}.png"))).unwrap();
        }
        raster.free_textures(&output.textures_delta);
    }
}

fn feature_raster_sized(w:f32,h:f32)->crate::preview_raster::Raster{crate::preview_raster::Raster::new((w*2.0) as usize,(h*2.0) as usize)}

/// 三个环形额度账号，随后显示 WorkBuddy 与 DeepSeek 余额。
fn side_quota_fixture(h:&mut H)->(String,String){
    use crate::quota::{Provider,Event};
    h.quota_accounts(3);
    let wb=h.app.quota.config.connect_workbuddy("fixture".into(),"WorkBuddy".into());
    let ds=h.app.quota.config.connect_deepseek("fixture".into(),"DeepSeek".into());
    h.app.quota_event(Event{id:wb.clone(),result:crate::quota::parse(Provider::WorkBuddy,&serde_json::json!({"code":0,"data":{"Packages":[{"CycleRemainCapacity":"28560"}]}}))});
    h.app.quota_event(Event{id:ds.clone(),result:crate::quota::parse(Provider::DeepSeek,&serde_json::json!({"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"4.18","granted_balance":"0","topped_up_balance":"4.18"}]}))});
    (wb,ds)
}

fn side_frame_with(h:&mut H,cursor:Option<Pos2>)->crate::app::FrameOut{
    let at_top=h.browser_at_top;
    let (w,hgt)=(crate::side_dock::SIDE_W,crate::side_dock::SIDE_H);
    h.t+=1.0/60.0;
    let env=Env{t:h.t,clock:"09:41:00".into(),cursor,battery:Some(76),browser_at_top:at_top,..Default::default()};
    let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(w,hgt))),time:Some(h.t),focused:true,..Default::default()};
    let app=&mut h.app;let mut out=None;
    let _=h.ctx.run_ui(raw, |ui|{out=Some(app.frame(ui,Rect::from_min_size(ui.max_rect().min,Vec2::new(w,hgt)),&env));});
    out.unwrap()
}

fn side_frame(h:&mut H,cursor:Option<Pos2>)->crate::app::FrameOut{
    let (w,hgt)=(crate::side_dock::SIDE_W,crate::side_dock::SIDE_H);
    h.t+=1.0/60.0;
    let env=Env{t:h.t,clock:"09:41:00".into(),today:"2026-11-04".into(),date:"11月4日 周三".into(),cursor,bt_ready:true,battery:Some(76),..Default::default()};
    let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(w,hgt))),time:Some(h.t),focused:true,
        events:cursor.map(|p|vec![egui::Event::PointerMoved(p)]).unwrap_or_default(),..Default::default()};
    let app=&mut h.app;let mut out=None;
    let output=h.ctx.run_ui(raw, |ui|{out=Some(app.frame(ui,Rect::from_min_size(ui.max_rect().min,Vec2::new(w,hgt)),&env));});
    h.shapes=output.shapes;
    out.unwrap()
}

fn side_dock_opens_from_the_edge_and_collapses_back(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let (w,hgt)=(crate::side_dock::SIDE_W,crate::side_dock::SIDE_H);
    for (dock,shape) in [(crate::model::Dock::Left,crate::model::IslandShape::Notch),(crate::model::Dock::Right,crate::model::IslandShape::Pill)] {
        let mut h=H::new();h.app.settings.dock=dock;h.app.settings.island_shape=shape;
        let away=Some(Pos2::new(w/2.0,hgt-5.0));
        let mut out=side_frame(&mut h,away);
        for _ in 0..60 {out=side_frame(&mut h,away);}
        assert!(!h.app.open);
        // 收起：竖向胶囊贴边、竖直居中。
        assert!(out.hit.height()>out.hit.width(),"{dock:?} 收起时是竖向：{:?}",out.hit);
        assert!((out.hit.center().y-hgt/2.0).abs()<1.0);
        let edge=if dock==crate::model::Dock::Left{0.5}else{w-0.5};
        assert!(out.hit.contains(Pos2::new(edge,hgt/2.0)),"{dock:?} 光标推到屏幕边缘也能命中：{:?}",out.hit);
        assert!(out.region.contains_rect(out.hit.shrink(0.5)));
        // 推到边缘停留 → 展开，面板从边缘滑出且完整留在画布内。
        for _ in 0..60 {out=side_frame(&mut h,Some(Pos2::new(edge,hgt/2.0)));}
        assert!(h.app.open && h.app.progress()>0.95,"{dock:?} 应展开");
        assert!(out.hit.width()>crate::app::PW-1.0 && out.hit.height()<200.0,"{:?}",out.hit);
        assert!(Rect::from_min_size(Pos2::ZERO,Vec2::new(w,hgt)).contains_rect(out.region),"区域不能超出画布：{:?}",out.region);
        if dock==crate::model::Dock::Left {assert!(out.hit.left()<=0.5)} else {assert!(out.hit.right()>=w-0.5)}
        // 离开 → 收起。
        for _ in 0..90 {out=side_frame(&mut h,away);}
        assert!(!h.app.open && h.app.progress()<0.05);
        assert!(out.hit.width()<60.0);
    }
}

fn shoot_unread(h:&mut H,raster:&mut crate::preview_raster::Raster,dest:&std::path::Path,name:&str,frames:usize,cursor:Option<Pos2>){
    let ppp=2.0;
    let side=h.app.settings.dock.is_side();
    let (w,hgt)=if side {(crate::side_dock::SIDE_W,crate::side_dock::SIDE_H)} else {(crate::app::CANVAS_W,WIN_H)};
    let (ww,wh)=if side {(w,hgt)} else {(WIN_W,WIN_H)};
    for f in 0..frames {
        h.t+=1.0/60.0;
        let env=Env{t:h.t,clock:"09:41:00".into(),today:"2026-11-05".into(),date:"11月5日 周四".into(),cursor,bt_ready:true,battery:Some(76),..Default::default()};
        let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(w,hgt))),time:Some(h.t),focused:true,
            events:cursor.map(|p|vec![egui::Event::PointerMoved(p)]).unwrap_or_default(),
            viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(ppp),..Default::default()})).collect(),..Default::default()};
        let app=&mut h.app;
        let output=h.ctx.run_ui(raw, |ui|{let win=Rect::from_min_size(ui.max_rect().min,Vec2::new(ww,wh));app.frame(ui,win,&env);});
        raster.update_textures(&output.textures_delta);
        if f+1==frames {
            raster.buf.fill([0.20,0.24,0.32,1.0]);
            raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
            let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
            let image=image::RgbaImage::from_raw((w*ppp) as u32,(hgt*ppp) as u32,rgba).unwrap();
            let image=if side {image::imageops::crop_imm(&image,0,240,(w*ppp) as u32,720).to_image()} else {image::imageops::crop_imm(&image,0,0,(WIN_W*ppp) as u32,(WIN_H*ppp) as u32).to_image()};
            image.save(dest.join(format!("{name}.png"))).unwrap();
        }
        raster.free_textures(&output.textures_delta);
    }
}

fn managed_mail_fixture()->H{
    use crate::mail_manage::{Folder,Snapshot};
    let mut h=H::new();h.app.settings.mail_sync_operations=true;let account=crate::mail::Account{custom:None,email:"manage@example.com".into(),provider:crate::mail::Provider::Qq,use_windows_proxy:false,enabled:true};
    h.app.mail.accounts=vec![account.clone()];
    h.app.mail.recent=(1..=3).map(|uid|crate::mail::Item{html:String::new().into(),received_unix:None,account:account.email.clone(),from:format!("发件人 {uid}"),subject:format!("测试邮件 {uid}"),time:format!("09:4{uid}"),code:None,summary:"完整的测试邮件正文。".repeat(10).into(),links:vec![],meeting:None,uid}).collect();
    h.app.mail.manage.identities.insert(account.email.clone(),account.clone());
    h.app.mail.manage.data.insert((account.email,Folder::Inbox),Snapshot{validity:7,entries:vec![(1,false),(2,true),(3,true)],items:vec![]});
    h.app.show_page(5);h.hover(H::local(220.0,80.0),1.0);h
}




/// 手机连接页要能渲染，且测试环境（未装「手机连接」）下短信开关处于锁定态。



fn raised(h:&H,title:&str)->bool{
    h.app.alerts.iter().chain(h.app.notice.as_ref()).any(|alert|alert.title==title)
}

fn rendered_text(h:&H)->Vec<String>{
    h.shapes.iter().filter_map(|s|match &s.shape{
        egui::Shape::Text(t)=>Some(t.galley.text().to_string()),_=>None}).collect()
}

/// 渲染设置页并返回 shapes（供上面的断言用；用大视口避免滚动裁切）。
fn render_settings(h:&mut H)->Vec<egui::epaint::ClippedShape>{
    let output=std::sync::Arc::new(std::sync::Mutex::new(None));
    let capture=output.clone();
    egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
        let id=viewport.ids.this;
        let raw=egui::RawInput{viewport_id:id,time:Some(1.0),focused:true,
            screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(690.0,1800.0))),
            viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(1.0),..Default::default()})).collect(),
            ..Default::default()};
        *capture.lock().unwrap()=Some(ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui)));
    });
    h.ctx.set_embed_viewports(false);
    let mut shapes=Vec::new();
    for _ in 0..4 {
        let _=h.ctx.run_ui(Default::default(), |ui| h.app.settings_ui(ui.ctx(),false));
        if let Some(out)=output.lock().unwrap().take(){shapes=out.shapes;}
    }
    shapes
}
fn has_text(shapes:&[egui::epaint::ClippedShape],phrase:&str)->bool{
    shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text().contains(phrase)))
}




/// 外观材质 Frame 的 ctl_rect / ctl_shape.radius 必须是**未缩放的静态几何**：
/// 与宿主实际绘制的按钮逐像素一致，缩放单独放 ctl_spring.z 由着色器乘一次
/// （上游 material/controls.rs 同契约）。若宿主预先把 ctl_scale 乘进 rect/radius，
/// foreground:skin 材质下所有控件底板会缩放两次，与宿主普通皮肤按钮错开一层。
#[test]
fn material_controls_publish_static_geometry_and_spring_scale() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    h.app.page = crate::app::FOCUS_PAGE;
    h.app.open = true;
    h.app.reveal = 1.0;
    let ctl = crate::core::ctl::Ctl::Focus;
    let (rect, radius) = h.app.ctl_geom(ctl).expect("专注按钮几何应存在");
    let ctls = h.app.material_controls(Pos2::ZERO);
    let c = ctls.iter().find(|c| {
        (c.rect.min.x - rect.min.x).abs() < 0.001 && (c.rect.min.y - rect.min.y).abs() < 0.001
    }).expect("材质应发布专注按钮控件");
    assert!((c.radius - radius).abs() < 1e-4, "材质圆角应与宿主按钮一致: {} vs {}", c.radius, radius);
    assert!((c.rect.width() - rect.width()).abs() < 1e-4 && (c.rect.height() - rect.height()).abs() < 1e-4,
        "材质底板尺寸应与宿主按钮一致（不再预乘 ctl_scale）: {:?} vs {:?}", c.rect.size(), rect.size());
    assert!((c.scale - h.app.ctl_scale(ctl)).abs() < 1e-4, "缩放应只放在 ctl_spring.z");
}

/// 时光岛展开页不能空白：回归 backdrop 从未注入导致 page_time_island 提前 return 的 bug。
#[test]
fn time_island_expanded_page_is_not_blank() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    h.app.settings.visible_pages[crate::app::TIME_ISLAND_PAGE] = true;
    h.app.show_page(crate::app::TIME_ISLAND_PAGE);
    h.app.time_island.demo = true;
    for _ in 0..90 { h.frame(vec![]); }
    let has_island = h.shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Text(t) if t.galley.text().contains("天气演示") || t.galley.text().contains("Demo")));
    assert!(has_island, "时光岛展开页应画出自己的内容（天气演示标题），实际为空白");
}

/// 时光岛时间轴：按下后鼠标上下偏出窄轨道仍要继续预览，只按 x 取步数。
#[test]
fn timeline_drag_keeps_preview_when_pointer_leaves_the_narrow_track() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    h.app.settings.visible_pages[crate::app::TIME_ISLAND_PAGE] = true;
    h.app.show_page(crate::app::TIME_ISLAND_PAGE);
    h.hover(H::local(209.5, 182.0), 1.2);
    assert!(h.app.open && h.app.reveal > 0.9, "时光岛应完全展开");
    assert_eq!(h.app.time_island.step(), 0);
    // 在轨道上按下（约 50%），先让预览生效。
    let press = H::local(209.5, 182.0);
    h.cursor = Some(press);
    h.frame(vec![egui::Event::PointerMoved(press)]);
    h.frame(vec![egui::Event::PointerButton {
        pos: press, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default(),
    }]);
    let s1 = h.app.time_island.step();
    assert!(s1 > 0, "按下轨道后应进入预览：{s1}");
    // 沿同一 x 上下拖出轨道（y=110，离轨道 72px），按住不放，预览不应回退。
    let outside = H::local(209.5, 110.0);
    h.cursor = Some(outside);
    for _ in 0..3 { h.frame(vec![egui::Event::PointerMoved(outside)]); }
    assert_eq!(h.app.time_island.step(), s1, "指针偏出轨道后预览不应停止/回退");
    // 在轨道外继续横向拖动，预览应跟随 x 更新。
    let far = H::local(42.0 + 335.0 * 0.75, 90.0);
    h.cursor = Some(far);
    h.frame(vec![egui::Event::PointerMoved(far)]);
    let s2 = h.app.time_island.step();
    assert!(s2 > s1, "轨道外横向拖动仍应更新预览：{s1} -> {s2}");
    // 松开后停在轨道外，预览保持当前步数，不再跟随离开的指针。
    h.frame(vec![egui::Event::PointerButton {
        pos: far, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default(),
    }]);
    h.frame(vec![]);
    assert_eq!(h.app.time_island.step(), s2);
}
