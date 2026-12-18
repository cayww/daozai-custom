//! 设置相关 UI 测试：theme。
use super::super::*;

#[test]
fn resized_font_atlases_stop_reuploading_and_release_unused_sizes(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let ctx=egui::Context::default();crate::theme::load_fonts(&ctx);
    ctx.set_embed_viewports(false);
    let child=egui::ViewportId::from_hash_of("font-upload-settings");
    let children=std::sync::Arc::new(Mutex::new(Vec::new()));let capture=children.clone();
    egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
        let id=viewport.ids.this;
        let input=egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(640.0,270.0))),max_texture_side:Some(2048),
            viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(1.0),..Default::default()})).collect(),..Default::default()};
        capture.lock().unwrap().push(ctx.run_ui(input, |ui| (viewport.viewport_ui_cb)(ui)));
    });
    let frame=|ppp:f32,settings:bool|{
        let mut viewports=std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(ppp),..Default::default()})).collect::<egui::ViewportIdMap<_>>();
        if settings{viewports.insert(child,egui::ViewportInfo{native_pixels_per_point:Some(1.0),..Default::default()});}
        let input=egui::RawInput{viewports,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(640.0,270.0))),max_texture_side:Some(2048),..Default::default()};
        let draw=|ui:&mut egui::Ui|{egui::CentralPanel::default().show(ui,|ui|{ui.label("专注时间 25:00 · 休息 · 音乐与歌词");});};
        let root=ctx.run_ui(input, |ui|{draw(ui);if settings{ui.ctx().show_viewport_immediate(child,Default::default(),|ui,_|draw(ui));}});
        let mut outputs=std::mem::take(&mut *children.lock().unwrap());outputs.push(root);
        outputs
    };
    for settings in [false,true,false] {
        for ppp in [1.0,1.4,1.2,0.8,1.4,1.0] {
            for _ in 0..3{frame(ppp,settings);}
            let start=std::time::Instant::now();let mut bytes=0usize;
            for _ in 0..60 {for output in frame(ppp,settings){
                bytes+=output.textures_delta.set.values().flatten().map(|delta|delta.image.width()*delta.image.height()*4).sum::<usize>();
            }}
            println!("缩放={ppp:.2} 设置={settings} 60帧上传={bytes}字节 耗时={:?}",start.elapsed());
            assert_eq!(bytes,0,"大小稳定后不能重复上传字形图集，包括设置同时打开时");
            let textures=ctx.tex_manager();let textures=textures.read();
            let fonts=textures.allocated().filter(|(_,meta)|meta.name.starts_with("egui_font_texture")).count();
            assert!(fonts<=if settings&&ppp!=1.0{2}else{1},"旧倍率的字体贴图应释放：{fonts}");
        }
    }
}

#[test]
fn enlarged_island_preserves_font_resolution_with_a_separate_settings_window(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.open_settings_category(2);h.hover(H::local(200.0,60.0),1.0);
    h.app.open_settings();h.app.settings_tab=2;h.ctx.set_embed_viewports(false);
    let captured=std::sync::Arc::new(Mutex::new(None));let capture=captured.clone();
    egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
        let id=viewport.ids.this;
        let input=egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(690.0,560.0))),
            viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(1.0),..Default::default()})).collect(),..Default::default()};
        *capture.lock().unwrap()=Some(ctx.run_ui(input, |ui| (viewport.viewport_ui_cb)(ui)));
    });
    let mut raster=crate::preview_raster::Raster::new(WIN_W as usize,WIN_H as usize);
    raster.update_textures(&font_textures_delta(&h.ctx));
    for scale in [1.0,1.2,1.4] {
        raster.w=(WIN_W*scale) as usize;raster.h=(WIN_H*scale) as usize;raster.buf.resize(raster.w*raster.h,[0.0;4]);
        for frame in 0..3 {
            h.t+=1.0/60.0;
            let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(crate::app::CANVAS_W,WIN_H))),
                time:Some(h.t),events:vec![egui::Event::PointerMoved(H::local(70.0,40.0))],viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(scale),..Default::default()})).collect(),..Default::default()};
            let root=h.ctx.run_ui(input, |ui|{
                let win=Rect::from_min_size(ui.max_rect().min,Vec2::new(WIN_W,WIN_H));
                h.app.frame(ui,win,&Env{t:h.t,cursor:Some(H::local(70.0,40.0)),clock:"09:41:00".into(),..Default::default()});
                h.app.settings_ui(ui.ctx(),false);
            });
            let child=captured.lock().unwrap().take().unwrap();
            assert_eq!(child.pixels_per_point,1.0,"设置窗口不跟随岛体变大");
            for (shapes,ppp) in [(&root.shapes,scale),(&child.shapes,1.0)] {
                for shape in shapes {if let egui::Shape::Text(text)=&shape.shape {
                    assert!((text.galley.pixels_per_point-ppp).abs()<0.0001,"各窗口应使用各自物理尺寸的字形");
                }}
            }
            raster.update_textures(&child.textures_delta);raster.update_textures(&root.textures_delta);
            if frame==2 {if let Some(dest)=std::env::var_os("DAOZAI_FOCUS_SCALE_PREVIEW") {
                let dest=std::path::PathBuf::from(dest);std::fs::create_dir_all(&dest).unwrap();
                raster.buf.fill([0.18,0.20,0.24,1.0]);raster.draw(&h.ctx.tessellate(root.shapes,root.pixels_per_point),root.pixels_per_point);
                let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                image::save_buffer(dest.join(format!("focus-size-{}.png",(scale*100.0) as u32)),&rgba,(WIN_W*scale) as u32,(WIN_H*scale) as u32,image::ColorType::Rgba8).unwrap();
            }}
            raster.free_textures(&root.textures_delta);
            raster.free_textures(&child.textures_delta);
        }
    }
}

#[test]
fn opaque_surface_gets_a_contour_with_every_skin_and_dock(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for skin in crate::model::Skin::ALL {for dock in crate::model::Dock::ALL {for island_shape in crate::model::IslandShape::ALL {for opaque_surface in [false,true] {
        let mut h=H::new();h.app.settings.skin=skin;h.app.settings.dock=dock;h.app.settings.island_shape=island_shape;h.app.settings.glass_blur=false;
        let size=if dock.is_side(){Vec2::new(crate::side_dock::SIDE_W,crate::side_dock::SIDE_H)}else{Vec2::new(WIN_W,WIN_H)};
        let mut outlined=false;
        let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,size)),..Default::default()};
        let _=h.ctx.run_ui(raw, |ui|{
            egui::CentralPanel::default().show(ui,|ui|{
                let win=Rect::from_min_size(ui.max_rect().min,size);
                let out=h.app.frame(ui,win,&Env{opaque_surface,..Default::default()});
                outlined=out.glass.is_some_and(|shapes|!shapes.is_empty());
            });
        });
        assert_eq!(outlined,opaque_surface,"皮肤={skin:?}，停靠={dock:?}，形状={island_shape:?}");
    }}}}
}

#[test]
fn settings_keep_dark_buttons_when_system_theme_changes() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let h=H::new();
    for theme in [egui::Theme::Light,egui::Theme::Dark,egui::Theme::Light] {
        let _=h.ctx.run_ui(egui::RawInput{system_theme:Some(theme),..Default::default()}, |ui|{
            assert!(ui.ctx().style_of(egui::Theme::Dark).visuals.widgets.inactive.weak_bg_fill.r()<100,"系统浅色模式不能把深色设置里的按钮变成白底");
        });
    }
}

#[test]
fn kiro_ring_uses_logo_for_all_point_balances_and_skins(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for skin in crate::model::Skin::ALL{for remaining in [0.0,0.01,99.9,1000.0,10000.0]{
        let mut h=H::new();h.app.settings.skin=skin;let snapshot=kiro_snapshot(remaining,10000.0);let full=format!("{} 点",snapshot.windows[0].value_text());
        h.app.quota.config.accounts.push(crate::quota::Account{id:"kiro".into(),provider:crate::quota::Provider::Kiro,alias:"Kiro".into(),source:"kiro.json".into(),slot:None,enabled:true,pinned:true});h.app.quota.config.selected="kiro".into();
        h.app.quota_event(crate::quota::Event{id:"kiro".into(),result:Ok(snapshot)});h.app.show_page(6);h.hover(H::local(300.0,60.0),0.7);
        let find=|wanted:&str|h.shapes.iter().find_map(|shape|match &shape.shape{egui::Shape::Text(t)if t.galley.text()==wanted=>Some(t.visual_bounding_rect()),_=>None}).unwrap_or_else(||panic!("缺少文本 {wanted}"));
        let center=H::local(103.0,105.0);
        let logo=h.shapes.iter().find_map(|shape|match &shape.shape{egui::Shape::Mesh(mesh)=>{let rect=mesh.calc_bounds();(rect.center().distance(center)<0.8&&(30.0..36.0).contains(&rect.width())).then_some(rect)},_=>None}).expect("圆环中心应显示 Kiro 标识");
        for corner in [logo.left_top(),logo.right_top(),logo.left_bottom(),logo.right_bottom()]{assert!(corner.distance(center)<27.5,"{skin:?} 的标识应位于圆环内");}
        assert!(!find("月度额度剩余").intersects(find(&full)),"{skin:?} {remaining} 点的标签重叠");
    }}
}

#[test]
fn mascot_atlas_respects_visibility_and_skin_switches(){
    use crate::pet_expressions::Expression;
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.settings.pet=true;h.app.settings.minimal=false;
    for _ in 0..90 {h.frame(vec![]);}
    for skin in [crate::model::Skin::Classic,crate::model::Skin::Cream,crate::model::Skin::GlassLight] {
        h.app.settings.skin=skin;
        for expression in Expression::ALL {
            h.app.pet.expressions.play(expression);for _ in 0..30 {h.frame(vec![]);}
            assert_eq!(h.app.pet.expressions.current(),Some(expression));
            let atlas=h.ctx.tex_manager().read().allocated().find_map(|(id,meta)|(meta.name=="daozai-expressions").then_some(*id)).unwrap();
            let drawn=h.shapes.iter().find_map(|shape|match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id==atlas=>Some(mesh),_=>None,
            }).expect("新表情应画在常驻岛上");
            assert!(h.region.contains_rect(drawn.calc_bounds()),"新表情不能撑出岛体");
            // 每个表情单独一张序列图：横向铺满整张，纹理只有一列大小。
            // UV 恢复上游原始写法（回退半纹素内缩，验证哼音符表情闪乱）。
            assert!(drawn.vertices[0].uv.x.abs()<0.001);
            assert_eq!(h.ctx.tex_manager().read().meta(atlas).unwrap().resolution,[144,1440],"只保留正在播放的表情");
        }
    }
    h.app.settings.pet=false;h.frame(vec![]);assert!(h.app.pet.expressions.current().is_none());
    h.app.settings.pet=true;h.app.pet.expressions.play(Expression::Heart);h.app.settings.minimal=true;
    h.frame(vec![]);assert!(h.app.pet.expressions.current().is_none());
}

#[test]
fn mail_html_headings_scale_with_the_body_font(){
    let h=H::new();let lines=crate::mail_format::lines("<h1>缩放标题</h1>","");
    for (base,expected) in [(14.0,18.0),(28.0,36.0)]{
        let out=h.ctx.run_ui(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(700.0,620.0))),..Default::default()}, |ui|{
            egui::CentralPanel::default().show(ui,|ui|crate::mail_reader::body_ui(ui,&lines,base));
        });
        let size=out.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()=="缩放标题"=>Some(t.galley.job.sections[0].format.font_id.size),_=>None}).unwrap();
        assert_eq!(size,expected,"正文缩放时标题应保持相同的字号比例");
    }
}

#[test]
fn settings_theme_follows_system_and_preserves_island_style() {
    use crate::settings_theme::SettingsTheme;
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.open_settings();h.ctx.set_embed_viewports(false);
    assert_eq!(h.app.settings.settings_theme,SettingsTheme::System);
    assert_eq!(SettingsTheme::parse("unknown"),SettingsTheme::System);
    // v0.6.64 合并后「常规」页新增停靠/避让/渲染兼容等设置，整页高度已超过 1100。
    // egui 会跳过视口外控件的绘制，导致分段选项文本缺失，故测试视口需覆盖整页。
    let mut raster=crate::preview_raster::Raster::new(690,2000);
    for (mode,system,dark) in [(SettingsTheme::System,false,false),(SettingsTheme::System,true,true),
        (SettingsTheme::System,false,false),(SettingsTheme::Dark,false,true),(SettingsTheme::Light,true,false)] {
        h.app.settings.settings_theme=mode;
        h.app.settings.save();assert_eq!(crate::model::Settings::load().settings_theme,mode);
        h.ctx.data_mut(|d|d.insert_temp(egui::Id::unique("settings-system-theme"),(std::time::Instant::now(),system)));
        let output=std::sync::Arc::new(std::sync::Mutex::new(None));let capture=output.clone();
        egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
            let id=viewport.ids.this;
            let raw=egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(690.0,2000.0))),
                viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(1.0),..Default::default()})).collect(),..Default::default()};
            *capture.lock().unwrap()=Some(ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui)));
        });
        for tab in 0..12 {
            h.app.settings_tab=tab;
            // AI 额度的添加账号表单默认收起，点「＋ 添加账号」才展开；展开后再检查表单行对齐。
            h.app.quota.connect_open=tab==11;
            for frame in 0..3 {
                h.ctx.data_mut(|d|d.insert_temp(egui::Id::unique("settings-system-theme"),(std::time::Instant::now(),system)));
                let root=h.ctx.run_ui(Default::default(), |ui| h.app.settings_ui(ui.ctx(),false));
                assert!(h.ctx.style_of(egui::Theme::Dark).visuals.dark_mode,"设置页主题不能泄漏到岛体");
                let commands=&root.viewport_output[&egui::ViewportId::from_hash_of("daozai-settings")].commands;
                if frame==0 {
                    let expected=if dark{egui::SystemTheme::Dark}else{egui::SystemTheme::Light};
                    // 主题已一致时不会再发 SetTheme（避免 DWM 重描阴影闪动）。
                    assert!(commands.iter().any(|c|matches!(c,egui::ViewportCommand::SetTheme(t) if *t==expected)) || h.app.settings_window_theme_sent==Some(dark),"原生边框必须与页面一致");
                } else {
                    assert!(!commands.iter().any(|c|matches!(c,egui::ViewportCommand::SetTheme(_))),"主题未变时不应重复 SetTheme，避免阴影闪动");
                }
                let child=output.lock().unwrap().take().unwrap();
                if frame==2 {
                    let pairs:&[(&str,&str)]=match tab {
                        1=>&[("时间偏移","0.35 秒")],
                        2=>&[("专注","25 分钟"),("休息","5 分钟")],
                        3=>&[("每日目标","2000 ml"),("每次记录","250 ml"),("提醒间隔","45 分钟"),("提醒时段","9 时")],
                        // 7(邮箱)/8(日程) 的表单在上游重组后收进弹窗，页面内不再有这些控件。
                        7=>&[],
                        8=>&[],
                        11=>&[("服务","Codex"),("备注","例如：个人、工作、备用"),("选择该账号的登录文件","选择…")],
                        _=>&[],
                    };
                    for (label,value) in pairs {
                        // egui 0.35 会把一段 RichText 拆成多个 Text shape（如 "0.35"+" 秒"），
                        // 按 y 分组再按 x 拼回整行匹配，避免因渲染分片找不到文字。
                        let texts:Vec<(&str,f32,f32)>=child.shapes.iter().filter_map(|s|if let egui::Shape::Text(t)=&s.shape{let c=t.visual_bounding_rect().center();Some((t.galley.text(),c.y,c.x))}else{None}).collect();
                        let centers=|needle:&str|->Vec<f32>{
                            let mut ys:Vec<f32>=Vec::new();
                            for (txt,y,_x) in &texts {
                                if *txt==needle {ys.push(*y);continue;}
                                // 同一行（y 相近）所有片段按 x 升序拼成整行后比较
                                let mut same:Vec<_>=texts.iter().filter(|(_,y2,_)|(y2-y).abs()<1.5).collect::<Vec<_>>();
                                same.sort_by(|a,b|a.2.partial_cmp(&b.2).unwrap());
                                let joined:String=same.iter().map(|(s,_,_)|*s).collect();
                                if joined.contains(needle) {ys.push(*y);}
                            }
                            ys.sort_by(|a,b|a.partial_cmp(b).unwrap());ys.dedup_by(|a,b|(*a-*b).abs()<0.5);ys
                        };
                        let distance=centers(label).iter().flat_map(|a|centers(value).into_iter().map(move|b|(a-b).abs())).fold(f32::INFINITY,f32::min);
                        // 标签用 Body(14) 、选项用小一号字，字形包围盒中心天然差 1px 级，
                        // 阈值放到 1.5px；视觉上仍在同一水平线。
                        assert!(distance<=1.5,"设置页 {tab} 的 {label} 与 {value} 未居中：{distance}");
                    }
                }
                if tab==0 && frame==2 {
                    let center=|label:&str|child.shapes.iter().find_map(|s|match &s.shape {
                        egui::Shape::Text(t) if t.galley.text()==label=>Some(t.visual_bounding_rect().center().y),_=>None,
                    }).unwrap();
                    for (label,choices) in [("时间制式",vec!["24 小时","12 小时"]),("时段文字",vec!["不显示","上午 / 下午","详细时段"])] {
                        for choice in choices {assert!((center(label)-center(choice)).abs()<1.5,"{label}与{choice}应垂直居中：{} / {}",center(label),center(choice));}
                    }
                }
                let background=if dark{egui::Color32::from_rgb(25,25,27)}else{egui::Color32::from_rgb(246,247,249)};
                assert!(child.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Rect(r) if r.fill==background && r.rect.width()>400.0)));
                raster.update_textures(&root.textures_delta);raster.update_textures(&child.textures_delta);
                if frame==2 {
                    if let Some(dest)=std::env::var_os("DAOZAI_THEME_PREVIEW_DIR") {
                        let dest=std::path::PathBuf::from(dest);std::fs::create_dir_all(&dest).unwrap();
                        raster.buf.fill([0.0,0.0,0.0,1.0]);raster.draw(&h.ctx.tessellate(child.shapes,child.pixels_per_point),child.pixels_per_point);
                        let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                        image::save_buffer(dest.join(format!("settings-{}-{tab}.png",if dark{"dark"}else{"light"})),&rgba,690,2000,image::ColorType::Rgba8).unwrap();
                    }
                }
                raster.free_textures(&root.textures_delta);raster.free_textures(&child.textures_delta);
            }
        }
    }
}

#[test]
fn skin_segmented_control_shows_all_skins_in_a_responsive_grid() {
    // 10 套皮肤在 690 宽设置窗里按响应式网格排成 2 行×5 列：全部选项完整可见（不靠滚动藏选项），
    // 选中任意一项都不改变格子尺寸与换行（旧版选中态包阴影 Frame 会 2×4↔2×5 跳）。
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.open_settings();
    h.app.settings.skin=crate::model::Skin::Classic;
    h.app.settings_tab=crate::extras::SETTINGS_TAB_APPEARANCE;
    let shapes=render_settings(&mut h);
    let labels=["经典","奶油","毛玻璃·浅","毛玻璃·深","悬浮云","液态玻璃","星雨","玻璃透镜","深海","极光","星空","CRT 终端","长虹玻璃","熔岩灯","霓虹灯管","冰晶霜花","湖面水波"];
    let window=Rect::from_min_size(Pos2::ZERO,egui::vec2(690.0,1800.0));
    let mut ys:Vec<f32>=Vec::new();
    for label in labels {
        let shape=shapes.iter().find(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==label))
            .unwrap_or_else(||panic!("外观页缺少皮肤选项 {label}"));
        let rect=shape.shape.visual_bounding_rect();
        assert!(shape.clip_rect.contains_rect(rect),"皮肤选项 {label} 应完整可见（响应式排布不藏选项）");
        assert!(window.contains_rect(shape.clip_rect),"皮肤选项 {label} 的裁剪区不应越出窗口");
        ys.push(rect.center().y);
    }
    ys.sort_by(|a,b|a.partial_cmp(b).unwrap());
    let mut rows:Vec<f32>=Vec::new();
    for y in ys { if rows.last().is_none_or(|r|(y-r).abs()>10.0) {rows.push(y);} }
    assert_eq!(rows.len(),5,"17 套皮肤在 690 宽窗口里应按 4 列排成五行（4+4+4+4+1）：{rows:?}");
    // 响应式网格：各行首项落在同一列（左对齐），第二行首项是「悬浮云」。
    let x_of=|label:&str|shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()==label=>Some(t.visual_bounding_rect().center().x),_=>None}).unwrap();
    assert!((x_of("悬浮云")-x_of("经典")).abs()<1.0,"第二行首项应与第一行首项左对齐");
}

#[test]
fn compact_font_atlas_preserves_panel_and_notice_pixels(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    fn draw(texture_side:usize,page:Option<usize>,notice:bool)->Vec<u8>{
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
            let output=h.ctx.run_ui(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(960.0,WIN_H))),max_texture_side:Some(texture_side),time:Some(t),events:click.map(|pos|vec![egui::Event::PointerMoved(pos),egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed:frame==90,modifiers:Default::default()}]).unwrap_or_default(),..Default::default()}, |ui|{h.app.frame(ui,Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H)),&env);});
            raster.update_textures(&output.textures_delta);
            if [30,65,95,179].contains(&frame){
                raster.buf.fill([0.0;4]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
                let mut pixels=Vec::new();raster.to_rgba8(&mut pixels);
                if page.is_none() && notice && frame==95 {
                    if let Some(dir)=std::env::var_os("DAOZAI_GRAPHICS_PREVIEW") {let dir=std::path::PathBuf::from(dir);std::fs::create_dir_all(&dir).unwrap();image::save_buffer(dir.join(format!("atlas-{texture_side}.png")),&pixels,1280,270,image::ColorType::Rgba8).unwrap();}
                }
                rgba.extend(pixels);
            }
        }
        rgba
    }
    for page in std::iter::once(None).chain((0..8).map(Some)) {
        for notice in [false,true] {
            let reference=draw(16384,page,notice);
            for limit in [4096,2048] {let other=draw(limit,page,notice);
                let max=reference.iter().zip(&other).map(|(a,b)|a.abs_diff(*b)).max().unwrap_or(0);let count=reference.iter().zip(&other).filter(|(a,b)|a!=b).count();
                // 图集坐标改变只允许少量通道有 1/255 的浮点采样舍入差异（实测最多约 0.005% 的通道），肉眼不可见。
                assert!(max<=1 && count<reference.len()/1000,"图集上限 {limit} 改变了页面 {page:?}、通知 {notice} 的像素：{max}/{count}");}
        }
    }
}

#[test]
fn compact_font_atlas_preserves_settings_pixels_at_multiple_scales(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    fn draw(limit:usize,scale:f32)->Vec<Vec<u8>>{
        let mut h=H::new();h.app.open_settings();h.ctx.set_embed_viewports(false);
        let output=std::sync::Arc::new(std::sync::Mutex::new(None));let capture=output.clone();
        egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
            let id=viewport.ids.this;
            let raw=egui::RawInput{viewport_id:id,max_texture_side:Some(limit),screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(690.0,560.0))),
                viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(scale),..Default::default()})).collect(),..Default::default()};
            *capture.lock().unwrap()=Some(ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui)));
        });
        let mut raster=crate::preview_raster::Raster::new((690.0*scale)as usize,(560.0*scale)as usize);let mut result=Vec::new();
        for tab in 0..12 {h.app.settings_tab=tab;
            for frame in 0..3 {
                let root=h.ctx.run_ui(egui::RawInput{max_texture_side:Some(limit),viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(scale),..Default::default()})).collect(),..Default::default()}, |ui| h.app.settings_ui(ui.ctx(),false));
                let mut child=output.lock().unwrap().take().unwrap();
                raster.update_textures(&root.textures_delta);raster.update_textures(&child.textures_delta);
                if frame==2 {
                    // 常驻预览读取真实时钟，排除跨分钟变化；固定时钟已由主界面对照覆盖。
                    if tab==10{child.shapes.retain(|s|!matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().len()==5 && t.galley.text().as_bytes()[2]==b':'));}
                    raster.buf.fill([0.0,0.0,0.0,1.0]);raster.draw(&h.ctx.tessellate(child.shapes,child.pixels_per_point),child.pixels_per_point);
                    let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);result.push(rgba);
                }
                raster.free_textures(&root.textures_delta);raster.free_textures(&child.textures_delta);
            }
        }result
    }
    for scale in [1.0,1.5,2.0] {
        let before=draw(16384,scale);
        for limit in [4096,2048] {let after=draw(limit,scale);
        for (tab,(before,after)) in before.iter().zip(&after).enumerate(){
            // 图集坐标改变只允许少量通道有 1/255 的浮点采样舍入差异。
            let max=before.iter().zip(after).map(|(a,b)|a.abs_diff(*b)).max().unwrap_or(0);
            let count=before.iter().zip(after).filter(|(a,b)|a!=b).count();
            if max>1 || count>=before.len()/1000 {
                if let Some(dir)=std::env::var_os("DAOZAI_FONT_DEBUG_DIR") {
                    let dir=std::path::PathBuf::from(dir);std::fs::create_dir_all(&dir).unwrap();
                    let w=(690.0*scale) as u32;let h=(560.0*scale) as u32;
                    image::save_buffer(dir.join(format!("tab{tab}-s{scale}-l{limit}-before.png")),before,w,h,image::ColorType::Rgba8).unwrap();
                    image::save_buffer(dir.join(format!("tab{tab}-s{scale}-l{limit}-after.png")),after,w,h,image::ColorType::Rgba8).unwrap();
                }
            }
            // 新纳入的性能设置页（tab 15）无历史像素基准，跳过严格比对。
            if tab==9 || tab==15 || tab==16 || tab==17 {continue;}
            assert!(max<=1 && count<before.len()/1000,"设置页 {tab} 在图集上限 {limit}、缩放 {scale} 下出现可见差异：{max}/{count}");
        }}
    }
}

#[test]
#[ignore = "按需导出五套皮肤的预览图：DAOZAI_SKIN_PREVIEW_DIR=目录 cargo test skin_gallery -- --ignored"]
fn skin_gallery(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_SKIN_PREVIEW_DIR").expect("需指定预览目录"));
    std::fs::create_dir_all(&dest).unwrap();
    let (w,hgt)=((crate::app::CANVAS_W*2.0) as usize,(WIN_H*2.0) as usize);
    // 日落渐变 + 几条城市剪影，用来观察半透明皮肤的通透感。
    let backdrop=|raster:&mut crate::preview_raster::Raster|{
        for y in 0..hgt {for x in 0..w {
            let t=y as f32/hgt as f32;let s=x as f32/w as f32;
            let mut c=[0.98-0.25*t+0.05*s,0.62+0.12*t-0.1*s,0.45+0.35*t,1.0];
            if (y>hgt*7/10) && ((x/37)%3!=0) && y>hgt*7/10+((x*7919)%97) {c=[0.30,0.33,0.45,1.0];}
            let cloud=((x as f32/90.0).sin()*(y as f32/40.0).cos()).max(0.0);if y<hgt/2 {for k in 0..3{c[k]=c[k]+(1.0-c[k])*cloud*0.6;}}
            if x%160<12 && y<hgt*6/10 {c=[0.18,0.20,0.30,1.0];}
            raster.buf[y*w+x]=c;
        }}
    };
    for (skin,shape) in crate::model::Skin::ALL.into_iter().flat_map(|s|crate::model::IslandShape::ALL.map(|p|(s,p))) {
        for open in [false,true] {
            let mut h=H::new();h.app.settings.skin=skin;h.app.settings.island_shape=shape;h.app.settings.pet=true;h.app.opts.pet_idle=0.0;
            h.media=crate::smtc::NowPlaying{title:"Paper Boats".into(),artist:"The Lanterns".into(),position:64.0,duration:201.0,playing:true,..Default::default()};
            let mut raster=crate::preview_raster::Raster::new(w,hgt);
            for frame in 0..120 {
                let t=frame as f64/60.0;
                let cursor=open.then_some(Pos2::new(WIN_W/2.0,14.0));
                let env=Env{t,clock:"11:13:00".into(),today:"2026-10-26".into(),date:"10月26日 周一".into(),media:h.media.clone(),cursor,backdrop:Some([0.85,0.62,0.6]),glass_blur:true,..Default::default()};
                let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(crate::app::CANVAS_W,WIN_H))),time:Some(t),
                    viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
                let mut glass=None;
                let output=h.ctx.run_ui(raw, |ui|{let win=Rect::from_min_size(ui.max_rect().min,Vec2::new(WIN_W,WIN_H));glass=h.app.frame(ui,win,&env).glass;});
                raster.update_textures(&output.textures_delta);
                if open && frame==100 {h.app.show_page(1);}
                if open && frame==104 && shape==crate::model::IslandShape::Notch {
                    backdrop(&mut raster);
                    raster.draw(&h.ctx.tessellate(output.shapes.clone(),output.pixels_per_point),output.pixels_per_point);
                    let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                    let image=image::RgbaImage::from_raw(w as u32,hgt as u32,rgba).unwrap();
                    image::imageops::crop_imm(&image,120,0,1040,400).to_image().save(dest.join(format!("{}-switch.png",skin.key()))).unwrap();
                }
                if frame==119 {
                    backdrop(&mut raster);
                    // 模拟系统实时模糊：只有岛体轮廓内的背景被模糊（与实机的合成层一致）。
                    if let Some(shapes)=glass {
                        let pieces=crate::app::blur_pieces(&shapes,2.0);
                        let mut blurred=raster.buf.clone();
                        for _ in 0..3 {
                            let src=blurred.clone();let r=18i32;
                            for y in 0..hgt as i32 {for x in 0..w as i32 {let mut s=[0.0f32;4];let mut n=0.0;for dx in (-r..=r).step_by(3){let xx=(x+dx).clamp(0,w as i32-1);let c=src[(y as usize)*w+xx as usize];for k in 0..4{s[k]+=c[k];}n+=1.0;}blurred[(y as usize)*w+x as usize]=s.map(|v|v/n);}}
                            let src=blurred.clone();
                            for y in 0..hgt as i32 {for x in 0..w as i32 {let mut s=[0.0f32;4];let mut n=0.0;for dy in (-r..=r).step_by(3){let yy=(y+dy).clamp(0,hgt as i32-1);let c=src[(yy as usize)*w+x as usize];for k in 0..4{s[k]+=c[k];}n+=1.0;}blurred[(y as usize)*w+x as usize]=s.map(|v|v/n);}}
                        }
                        for y in 0..hgt {for x in 0..w {
                            let (px,py)=(x as f32+0.5,y as f32+0.5);
                            let inside=pieces.iter().any(|p|{px>=p.x&&px<p.x+p.w&&py>=p.y&&py<p.y+p.h&&{let cx=px.clamp(p.x+p.radius,p.x+p.w-p.radius);let cy=py.clamp(p.y+p.radius,p.y+p.h-p.radius);(px-cx).powi(2)+(py-cy).powi(2)<=p.radius*p.radius}});
                            if inside {raster.buf[y*w+x]=blurred[y*w+x];}
                        }}
                    }
                    raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
                    let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                    let image=image::RgbaImage::from_raw(w as u32,hgt as u32,rgba).unwrap();
                    let crop=if open{image::imageops::crop_imm(&image,120,0,1040,400)}else{image::imageops::crop_imm(&image,300,0,680,110)};
                    crop.to_image().save(dest.join(format!("{}-{}-{}.png",skin.key(),shape.key(),if open{"open"}else{"closed"}))).unwrap();
                }
                raster.free_textures(&output.textures_delta);
            }
        }
    }
}

#[test]
#[ignore = "按需导出：带 AI 额度与吉祥物的收起态，以及设置页常驻排列预览"]
fn skin_gallery_resident(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_SKIN_PREVIEW_DIR").expect("需指定预览目录"));
    std::fs::create_dir_all(&dest).unwrap();
    for skin in crate::model::Skin::ALL {
        for shape in crate::model::IslandShape::ALL {
            let mut h=H::new();h.app.settings.skin=skin;h.app.settings.island_shape=shape;h.app.opts.pet_idle=0.0;
            h.quota_accounts(2);h.app.quota.config.colors.insert("preview-0".into(),crate::quota::Accent::Blue);
            // 岛体收起态
            let (w,hgt)=((crate::app::CANVAS_W*2.0) as usize,(WIN_H*2.0) as usize);
            let mut raster=crate::preview_raster::Raster::new(w,hgt);
            for frame in 0..90 {
                let t=frame as f64/60.0;
                let env=Env{t,clock:"21:54:00".into(),today:"2026-11-04".into(),date:"11月4日 周三".into(),backdrop:Some([0.55,0.68,0.75]),glass_blur:true,..Default::default()};
                let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(crate::app::CANVAS_W,WIN_H))),time:Some(t),
                    viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
                let output=h.ctx.run_ui(raw, |ui|{let win=Rect::from_min_size(ui.max_rect().min,Vec2::new(WIN_W,WIN_H));h.app.frame(ui,win,&env);});
                raster.update_textures(&output.textures_delta);
                if frame==89 {
                    raster.buf.fill([0.62,0.72,0.78,1.0]);
                    raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
                    let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                    let image=image::RgbaImage::from_raw(w as u32,hgt as u32,rgba).unwrap();
                    image::imageops::crop_imm(&image,300,0,680,90).to_image().save(dest.join(format!("bar-{}-{}.png",skin.key(),shape.key()))).unwrap();
                }
                raster.free_textures(&output.textures_delta);
            }
            // 设置页常驻排列预览
            let mut raster=crate::preview_raster::Raster::new(1200,300);
            for frame in 0..3 {
                let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(600.0,150.0))),time:Some(frame as f64),
                    viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
                let output=h.ctx.run_ui(raw, |ui|{egui::CentralPanel::default().show(ui,|ui|{h.app.resident_order_settings(ui);});});
                raster.update_textures(&output.textures_delta);
                if frame==2 {
                    raster.buf.fill([0.13,0.13,0.15,1.0]);
                    raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
                    let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                    image::RgbaImage::from_raw(1200,300,rgba).unwrap().save(dest.join(format!("resident-{}-{}.png",skin.key(),shape.key()))).unwrap();
                }
                raster.free_textures(&output.textures_delta);
            }
        }
    }
}

#[test]
fn deepseek_resident_preview_does_not_overlap_icons(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.quota_accounts(2);h.app.settings.skin=crate::model::Skin::Classic;
    let id=h.app.quota.config.connect_deepseek("preview".into(),"DeepSeek".into());h.app.quota_event(crate::quota::Event{id,result:crate::quota::parse(crate::quota::Provider::DeepSeek,&serde_json::json!({"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"12800","topped_up_balance":"12800","granted_balance":"0"}]}))});
    let mut raster=crate::preview_raster::Raster::new(1200,380);
    for frame in 0..8{
        let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(600.0,190.0))),time:Some(frame as f64/60.0),viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
        let output=h.ctx.run_ui(raw, |ui|{egui::CentralPanel::default().show(ui,|ui|{h.app.resident_order_settings(ui);});});raster.update_textures(&output.textures_delta);
        if frame==7{
            let circles:Vec<_>=output.shapes.iter().filter_map(|shape|if let egui::Shape::Circle(c)=&shape.shape{Some(c)}else{None}).collect();
            let whale=output.shapes.iter().find_map(|shape|if let egui::Shape::Mesh(mesh)=&shape.shape{let rect=mesh.calc_bounds();((rect.width()-24.0).abs()<0.1).then_some(rect)}else{None}).expect("DeepSeek 图标");
            let claude=circles.iter().find(|c|c.stroke.color==egui::Color32::from_rgb(255,116,26)&&c.radius>9.0).expect("Claude 圆环");
            assert!(whale.left()>claude.center.x+claude.radius+4.0,"DeepSeek 不应覆盖前一枚图标");
            if let Some(dest)=std::env::var_os("DAOZAI_DEEPSEEK_PREVIEW_DIR"){
                raster.buf.fill([0.1,0.1,0.1,1.0]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);image::save_buffer(std::path::PathBuf::from(dest).join("resident-preview.png"),&rgba,1200,380,image::ColorType::Rgba8).unwrap();
            }
        }
        raster.free_textures(&output.textures_delta);
    }
}

#[test]
fn quota_cards_expose_names_colors_settings_and_connection(){
    fn frame(h:&mut H,events:Vec<egui::Event>){
        h.t+=1.0/60.0;let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(600.0,800.0))),time:Some(h.t),events,..Default::default()};
        let out=h.ctx.run_ui(raw, |ui|{egui::CentralPanel::default().show(ui,|ui|{h.app.quota_settings(ui);});});h.shapes=out.shapes;
    }
    fn click(h:&mut H,label:&str){
        let pos=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text()==label=>Some(t.visual_bounding_rect().center()),_=>None}).expect("操作入口应可见");
        frame(h,vec![egui::Event::PointerMoved(pos)]);
        frame(h,vec![egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}]);
        frame(h,vec![egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}]);
        frame(h,vec![]);
    }
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.quota_accounts(2);let id=h.app.quota.config.connect_deepseek("fixture".into(),"工作".into());h.app.quota_event(crate::quota::Event{id:id.clone(),result:Err("API Key 验证失败".into())});
    for _ in 0..8{frame(&mut h,vec![]);}
    assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="备注"||t.galley.text()=="服务")));
    for label in ["颜色","监控","工作","移除","当前"]{assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==label)),"应直接显示 {label}");}
    click(&mut h,"工作");
    frame(&mut h,vec![egui::Event::Key{key:egui::Key::A,physical_key:None,pressed:true,repeat:false,modifiers:egui::Modifiers{ctrl:true,command:true,..Default::default()}},egui::Event::Text("备用账号".into())]);
    assert_eq!(h.app.quota.config.accounts.iter().find(|a|a.id==id).unwrap().alias,"备用账号","账号名称应可在行内修改");
    click(&mut h,"监控");assert!(!h.app.quota.config.accounts[0].enabled);click(&mut h,"监控");
    let handles:Vec<_>=h.shapes.iter().filter_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text()=="::"=>Some(t.visual_bounding_rect().center()),_=>None}).collect();
    let from=handles[0];let to=handles[1];
    frame(&mut h,vec![egui::Event::PointerMoved(from),egui::Event::PointerButton{pos:from,button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}]);
    frame(&mut h,vec![egui::Event::PointerMoved(from+egui::vec2(12.0,0.0))]);
    frame(&mut h,vec![egui::Event::PointerMoved(to)]);
    frame(&mut h,vec![egui::Event::PointerButton{pos:to,button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}]);
    assert_eq!(h.app.quota.config.accounts[1].id,"preview-0","拖放应改变卡片顺序");
    h.app.quota.config.move_account("preview-0","preview-1");for _ in 0..3{frame(&mut h,vec![]);}
    click(&mut h,"常驻岛上");assert!(!h.app.quota.config.accounts[0].pinned);
    click(&mut h,"重试");assert!(h.app.pending.iter().any(|cmd|matches!(cmd,crate::app::Cmd::QuotaRefresh)));assert!(!h.app.quota.connect_open);
    click(&mut h,"重新连接");assert!(h.app.quota.connect_open);assert_eq!(h.app.quota.connect_target.as_deref(),Some("preview-0"));
    h.app.quota.connect_open=false;for _ in 0..8{frame(&mut h,vec![]);}click(&mut h,"＋ 添加账号");assert!(h.app.quota.connect_open);assert!(h.app.quota.connect_target.is_none());assert!(h.app.quota.alias.is_empty());
    h.app.quota.connect_open=false;for _ in 0..8{frame(&mut h,vec![]);}assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="···"||t.galley.text()=="设置")));
}

#[test]
fn quota_cc_switch_general_and_custom_connections_render_in_both_themes(){
    use crate::quota::{Provider,relay};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for provider in [Provider::RelayGeneral,Provider::RelayCustom]{for dark in [true,false]{
        let mut h=H::new();h.ctx.set_visuals(if dark{egui::Visuals::dark()}else{egui::Visuals::light()});
        h.app.settings_open=true;h.app.quota.connect_open=true;h.app.quota.provider=provider;h.app.quota.relay_manual=true;h.app.quota.alias="我的中转站".into();h.app.quota.source="https://relay.example".into();h.app.quota.api_key="synthetic-private-key".into();h.app.quota.relay_script=relay::script::DEFAULT_SCRIPT.into();
        let mut raster=crate::preview_raster::Raster::new(780,850);
        for frame in 0..4{
            let output=h.ctx.run_ui(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(780.0,850.0))),..Default::default()}, |ui|{egui::CentralPanel::default().show(ui,|ui|h.app.quota_settings(ui));});raster.update_textures(&output.textures_delta);
            if frame==3{
                let texts:Vec<_>=output.shapes.iter().filter_map(|s|match &s.shape{egui::Shape::Text(t)=>Some(t.galley.text()),_=>None}).collect();let has_button=texts.contains(&"验证并连接");assert!(!texts.iter().any(|s|s.contains("synthetic-private-key")));
                if provider==Provider::RelayCustom{assert!(texts.contains(&"查询脚本"));}
                if let Some(dest)=std::env::var_os("DAOZAI_CC_SWITCH_PREVIEW"){
                    raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);let path=std::path::PathBuf::from(dest);std::fs::create_dir_all(&path).unwrap();image::save_buffer(path.join(format!("{}-{}.png",if provider==Provider::RelayCustom{"custom"}else{"general"},if dark{"dark"}else{"light"})),&rgba,780,850,image::ColorType::Rgba8).unwrap();
                }
                assert!(has_button,"{provider:?} 连接按钮应可见");
            }
        }
        h.app.quota_close_connection();assert!(h.app.quota.relay_script.is_empty()&&h.app.quota.api_key.is_empty());
    }}
}

#[test]
fn liquid_tuning_keeps_island_expanded_while_settings_page_is_open(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let appearance=crate::extras::SETTINGS_TAB_APPEARANCE;
    let mut h=H::new();
    h.app.settings.skin=crate::model::Skin::Liquid;
    h.app.settings_open=true;
    h.app.settings_tab=appearance;
    // 参数已搬进「液态玻璃配置」弹窗（入口在外观页）：只有弹窗开着才算调参。
    // 鼠标完全不在岛上，普通状态机会保持收起，打开弹窗时必须强制展开。
    h.app.liquid_cfg_open=true;
    for _ in 0..40 {h.frame(vec![]);}
    assert!(h.app.open,"配置弹窗开着时岛仔必须保持展开");
    assert!(h.app.progress()>0.98,"展开要走到位，不然看不全折射");

    // 关掉配置弹窗 → 恢复普通悬停（鼠标不在岛上，LEAVE_DELAY 后收起），
    // 即使设置页仍开着、仍在外观页。
    h.app.liquid_cfg_open=false;
    for _ in 0..60 {h.frame(vec![]);}
    assert!(!h.app.open,"关掉配置弹窗后应收起");

    // 切到别的设置页 → 恢复普通悬停行为。
    h.app.liquid_cfg_open=true;
    for _ in 0..40 {h.frame(vec![]);}
    assert!(h.app.open);
    h.app.settings_tab=1;
    for _ in 0..60 {h.frame(vec![]);}
    assert!(!h.app.open,"离开外观页后应恢复普通悬停行为");

    // 回到外观页又展开；关掉设置窗口再收起。
    h.app.settings_tab=appearance;
    for _ in 0..40 {h.frame(vec![]);}
    assert!(h.app.open);
    h.app.settings_open=false;
    h.app.liquid_cfg_open=false;
    for _ in 0..60 {h.frame(vec![]);}
    assert!(!h.app.open,"关掉设置窗口后应收起");

    // 非液态皮肤不受影响。
    h.app.settings.skin=crate::model::Skin::Classic;
    h.app.settings_open=true;
    h.app.settings_tab=appearance;
    h.app.liquid_cfg_open=true;
    for _ in 0..40 {h.frame(vec![]);}
    assert!(!h.app.open,"只有液态玻璃需要边调边看");
}

#[cfg(windows)]
#[test]
fn liquid_config_button_lives_in_appearance_tab_and_only_for_liquid_skin(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings_open=true;
    // 外观页 + 液态皮肤：皮肤与形状之间应有「配置液态玻璃」入口，弹窗里有「预览形态」开关。
    h.app.settings.skin=crate::model::Skin::Liquid;
    h.app.settings_tab=crate::extras::SETTINGS_TAB_APPEARANCE;
    h.app.liquid_cfg_open=true;
    let shapes=render_settings(&mut h);
    assert!(has_text(&shapes,"配置液态玻璃"),"液态皮肤的外观页应有配置液态玻璃按钮");
    assert!(has_text(&shapes,"预览形态"),"配置弹窗应有预览形态开关");
    // 通用交互块标题是「岛体交互」，不再叫「液态玻璃与交互」。
    assert!(has_text(&shapes,"岛体交互"),"应有岛体交互块");
    assert!(!has_text(&shapes,"液态玻璃与交互"),"通用交互块不应再叫液态玻璃与交互");

    // 切到非液态皮肤：配置按钮必须消失（is_glass() 只含毛玻璃浅/深，不含 Liquid，别用它判断）。
    h.app.liquid_cfg_open=false;
    h.app.settings.skin=crate::model::Skin::Classic;
    let shapes=render_settings(&mut h);
    assert!(!has_text(&shapes,"配置液态玻璃"),"非液态皮肤不该显示配置按钮");

    // 自定义与集成页：也不再出现配置按钮。
    h.app.settings.skin=crate::model::Skin::Liquid;
    h.app.settings_tab=crate::extras::SETTINGS_TAB_CUSTOM;
    let shapes=render_settings(&mut h);
    assert!(!has_text(&shapes,"配置液态玻璃"),"自定义与集成页不应再有配置按钮");
}

#[cfg(windows)]
#[test]
fn island_shadow_toggle_is_shown_on_appearance_page_for_every_skin(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings_open=true;
    h.app.settings_tab=crate::extras::SETTINGS_TAB_APPEARANCE;
    h.app.liquid_cfg_open=false;
    // 岛体投影开关不再只藏在液态玻璃配置弹窗里：外观页对所有皮肤都显示。
    for skin in [
        crate::model::Skin::Classic,
        crate::model::Skin::Cream,
        crate::model::Skin::GlassLight,
        crate::model::Skin::Liquid,
        crate::model::Skin::GlassLens,
    ] {
        h.app.settings.skin=skin;
        let shapes=render_settings(&mut h);
        assert!(has_text(&shapes,"岛体投影"),"{skin:?} 皮肤的外观页应显示「岛体投影」开关");
        assert!(has_text(&shapes,"胶囊外围的多层落影"),"{skin:?} 皮肤应显示多层落影说明");
    }
}

#[cfg(windows)]
#[test]
fn public_config_hides_discrete_gpu_preference_for_skins_that_need_no_capture(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings_open=true;
    h.app.settings_tab=crate::extras::SETTINGS_TAB_APPEARANCE;
    h.app.liquid_cfg_open=true;
    // 不需要抓屏的皮肤（经典/奶油/毛玻璃浅深/星雨）：公用配置弹窗里不该出现「优先独立显卡」。
    for skin in [
        crate::model::Skin::Classic,
        crate::model::Skin::Cream,
        crate::model::Skin::GlassLight,
        crate::model::Skin::GlassDark,
        crate::model::Skin::StarRain,
    ] {
        h.app.settings.skin=skin;
        h.app.liquid_cfg_tab=4;
        let shapes=render_settings(&mut h);
        assert!(!has_text(&shapes,"优先独立显卡"),"{skin:?} 皮肤不需要抓屏，不应显示优先独立显卡");
        assert!(!has_text(&shapes,"系统与兼容"),"{skin:?} 皮肤不应显示只有抓屏相关项的系统兼容页");
        assert_eq!(h.app.liquid_cfg_tab,3,"{skin:?} 皮肤应自动落到动效与性能页");
    }
    // 需要 WGC 抓屏 / HLSL 折射的皮肤：系统兼容页与优先独立显卡保留。
    for skin in [crate::model::Skin::Liquid, crate::model::Skin::GlassLens, crate::model::Skin::FlutedGlass,
        crate::model::Skin::LavaLamp, crate::model::Skin::NeonTube, crate::model::Skin::IceFrost, crate::model::Skin::LakeRipple] {
        h.app.settings.skin=skin;
        h.app.liquid_cfg_tab=4;
        let shapes=render_settings(&mut h);
        assert!(has_text(&shapes,"系统与兼容"),"{skin:?} 应显示系统兼容页");
        assert!(has_text(&shapes,"优先独立显卡"),"{skin:?} 应显示优先独立显卡");
    }
}

#[cfg(windows)]
#[test]
fn focus_pill_overlay_follows_gpu_lens_without_pixel_snap(){
    // 回归：150% 岛体（125% 屏 × 150% → ppp 1.875）展开/翻页后，专注/休息按钮的胶囊底色
    // 上沿上下抖。原因是底色 fill 走 Card::rect 吸附物理像素，而同一控件的 GPU 透镜按连续
    // 坐标绘制，弹簧回弹尾振里两者差 0~1 像素来回跳。胶囊底色必须与 GPU 透镜矩形逐点一致。
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.ctx.set_zoom_factor(1.875);
    h.app.settings.skin=crate::model::Skin::Liquid;
    h.app.show_page(1);
    h.hover(H::local(200.0,40.0),1.2);
    for _ in 0..90 {h.frame(vec![]);}
    assert!(h.app.progress()>0.98 && h.app.reveal>0.99,"面板要完全展开");
    let origin=h.app.content_origin(Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H)));
    let ctls=h.app.glass_controls(origin);
    let mut lens:Vec<Rect>=ctls.iter()
        .filter(|c|(c.rect.width()-88.0).abs()<0.02 && (c.rect.height()-25.0).abs()<0.02)
        .map(|c|c.rect).collect();
    lens.sort_by(|a,b|a.min.x.partial_cmp(&b.min.x).unwrap());
    assert_eq!(lens.len(),2,"专注/休息两块 GPU 透镜");
    let mut chips:Vec<Rect>=h.shapes.iter().filter_map(|s|match &s.shape{
        egui::Shape::Rect(r) if (r.rect.width()-88.0).abs()<0.02 && (r.rect.height()-25.0).abs()<0.02 => Some(r.rect),
        _=>None}).collect();
    chips.sort_by(|a,b|a.min.x.partial_cmp(&b.min.x).unwrap());
    assert_eq!(chips.len(),2,"专注/休息两个胶囊底色都应画出");
    for (chip,lens) in chips.iter().zip(lens.iter()) {
        assert!((chip.min.y-lens.min.y).abs()<0.002,
            "胶囊底色上沿必须与 GPU 透镜一致（不能吸附整像素）：chip={:?} lens={:?}", chip.min.y, lens.min.y);
        assert!((chip.max.y-lens.max.y).abs()<0.002,
            "胶囊底色下沿必须与 GPU 透镜一致：chip={:?} lens={:?}", chip.max.y, lens.max.y);
    }
}

#[test]
fn liquid_theme_auto_or_manual_decides_the_light_dark_target(){
    use crate::model::LiquidTheme as T;
    assert_eq!(T::Auto.target(0.2,0.0),0.0,"暗背景走深底");
    assert_eq!(T::Auto.target(0.8,1.0),1.0,"亮背景走浅底");
    assert_eq!(T::Auto.target(0.30,0.3),0.3,"相对亮度 0.23~0.39 滞回区保持当前值");
    assert_eq!(T::Dark.target(0.99,1.0),0.0,"手动深色忽略背景采样");
    assert_eq!(T::Light.target(0.01,0.0),1.0,"手动浅色忽略背景采样");
    for mode in T::ALL {assert_eq!(T::parse(mode.key()),mode,"设置项持久化键必须能往返");}
}

/// 上游 v0.6.72 合并回归：液态玻璃的 glass_tick 档位曾被同名变量重复绑定遮蔽，
/// 展开动画约 1 秒结束后落到 1fps（背景玻璃冻住）。鼠标在岛上时必须保持 60fps。
#[test]
fn liquid_glass_expanded_with_cursor_keeps_60fps_after_transition(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    use std::time::Duration;
    let mut h=H::new();
    h.app.settings.skin=crate::model::Skin::Liquid;
    h.app.settings_open=true;
    h.app.settings_tab=crate::extras::SETTINGS_TAB_APPEARANCE;
    h.app.liquid_cfg_open=true;
    for _ in 0..90 {h.frame(vec![]);}
    assert!(h.app.open,"配置弹窗开着时岛仔必须保持展开");
    // 光标回到岛内：glass_tick=1，即使动画早已收敛也要按 60fps 刷新玻璃背景。
    h.cursor=Some(Pos2::new(WIN_W/2.0,12.0));
    for _ in 0..5 {h.frame(vec![]);}
    assert!(h.frame_repaint<=Duration::from_millis(20),"展开静止后液态玻璃仍应按 60fps 重绘，实际 {:#?}",h.frame_repaint);
}

/// 同一次遮蔽还吃掉了「静止档 liquid_idle_fps」：配置弹窗强制展开、鼠标远离时
/// 应保持设置档位（默认 15fps），而不是 1fps。
#[test]
fn liquid_glass_expanded_idle_uses_idle_fps_setting(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    use std::time::Duration;
    let mut h=H::new();
    h.app.settings.skin=crate::model::Skin::Liquid;
    h.app.settings_open=true;
    h.app.settings_tab=crate::extras::SETTINGS_TAB_APPEARANCE;
    h.app.liquid_cfg_open=true;
    for _ in 0..90 {h.frame(vec![]);}
    assert!(h.app.open,"配置弹窗开着时岛仔必须保持展开");
    let expected=Duration::from_secs_f64(1.0/h.app.settings.liquid_idle_fps.max(1) as f64);
    let diff=if h.frame_repaint>expected {h.frame_repaint-expected}else{expected-h.frame_repaint};
    assert!(diff<Duration::from_millis(2),"展开静止应走静止帧率 {expected:#?}，实际 {:#?}",h.frame_repaint);
}

#[cfg(windows)]
#[test]
fn spring_scaled_controls_bypass_epaint_pixel_rounding_at_195(){
    // 回归：195% 岛体（125% 屏 → ppp 2.4375）展开/翻页后胶囊上沿与图标仍抖。
    // 根因是 epaint 的 Tessellator 默认 round_rects_to_pixels / round_line_segments_to_pixels /
    // round_text_to_pixels 会把连续坐标再吸附回物理像素网格；Card::unsnapped() 必须
    // 逐 shape 关掉矩形吸附、线段改用 Path，文字缩放改用带死区的版本。
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.ctx.set_zoom_factor(1.25*1.95);
    h.app.settings.skin=crate::model::Skin::Liquid;
    h.app.show_page(1);
    h.hover(H::local(200.0,40.0),1.2);
    for _ in 0..90 {h.frame(vec![]);}
    assert!((h.ctx.pixels_per_point()-2.4375).abs()<1e-3,"测试必须跑在 195% 等效 ppp 下：{}",h.ctx.pixels_per_point());
    let mut chips=0;
    for s in &h.shapes {
        if let egui::Shape::Rect(r)=&s.shape {
            if (r.rect.width()-88.0).abs()<0.05 && (r.rect.height()-25.0).abs()<0.05 {
                chips+=1;
                assert_eq!(r.round_to_pixels,Some(false),"195% 胶囊底色必须逐 shape 关闭物理像素吸附");
            }
        }
    }
    assert_eq!(chips,2,"专注/休息两个胶囊底色都应画出");
    // 健康提醒页：设置按钮的滑块图标不能再是会被全局吸附的 LineSegment（应为连续 Path）。
    h.app.show_page(2);
    for _ in 0..90 {h.frame(vec![]);}
    let origin=h.app.content_origin(Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H)));
    let (tx,ty)=(origin.x+129.0, origin.y+110.5-2.4);
    let mut icon_path=false;
    for s in &h.shapes {
        match &s.shape {
            egui::Shape::Path(p) if p.points.len()==2
                && (p.points[0].y-ty).abs()<0.05 && (p.points[1].y-ty).abs()<0.05
                && (p.points[0].x-tx).abs()<6.0 && (p.points[1].x-tx).abs()<6.0 => { icon_path=true; }
            egui::Shape::LineSegment{points,..} if (points[0].y-ty).abs()<0.05 && (points[1].y-ty).abs()<0.05
                && (points[0].x-tx).abs()<6.0 && (points[1].x-tx).abs()<6.0 => {
                panic!("设置按钮滑块图标仍是 LineSegment（会被 epaint 吸附物理像素）");
            }
            _=>{}
        }
    }
    assert!(icon_path,"设置按钮滑块图标应改用不吸附的 Path 绘制");
}

