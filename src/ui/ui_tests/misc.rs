//! misc 相关 UI 测试。
use super::*;

#[test]
fn glass_lens_foreground_keeps_egui_controls() {
    // 玻璃透镜的 HLSL PS（glass_lens_ps.bin）只画岛体棚灯光学，fs 里从未使用
    // crect/cprm/cstyle 控件数组 → 不画控件透镜。若把它误判成"GPU 已画控件"，
    // 翻页箭头的黑色圆底、设置齿轮的 hover 提亮都会一起消失。锁定这两个语义。
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.skin=crate::model::Skin::GlassLens;
    assert!(!h.app.glassy(), "玻璃透镜前景走普通皮肤样式，egui 才画圆底与 hover");
    assert!(!h.app.hlsl_glass_pass(), "lens_ps 不画控件透镜，前景控件必须回退矢量");
    assert!(!h.app.ctl_glass_ready_for_controls(), "玻璃透镜下不得发布 GPU 控件透镜");
    h.app.settings.skin=crate::model::Skin::Liquid;
    assert!(h.app.glassy() && h.app.hlsl_glass_pass(), "液态玻璃仍由 HLSL 画控件透镜");
}

#[test]
fn new_hlsl_skins_select_their_own_shader_and_keep_egui_controls() {
    // 熔岩灯 / 霓虹灯管 / 冰晶霜花 / 湖面水波：独立预编译 PS（lens 家族投影语义），
    // 需要抓屏、不画控件透镜、前景走 egui；四款都带持续动画（冰晶霜花是霜雾/冷光/闪点呼吸）。
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    for (skin, code, animates) in [
        (crate::model::Skin::LavaLamp, 3u8, true),
        (crate::model::Skin::NeonTube, 4, true),
        (crate::model::Skin::IceFrost, 5, true),
        (crate::model::Skin::LakeRipple, 6, true),
    ] {
        h.app.settings.skin=skin;
        assert!(h.app.needs_glass_pass(),"{skin:?} 需要 WGC 抓屏做 HLSL pass");
        assert!(!h.app.glassy() && !h.app.hlsl_glass_pass(),"{skin:?} 的 PS 不画控件透镜，前景走 egui");
        h.frame(vec![]);
        assert!(crate::gpu_glass::lens_hlsl(),"{skin:?} 复用 lens 家族投影语义");
        assert!(!crate::gpu_glass::fluted_hlsl(),"{skin:?} 不是长虹玻璃");
        assert_eq!(crate::gpu_glass::skin_hlsl(),code,"{skin:?} 应选中自己的预编译 PS");
        assert_eq!(skin.animates(),animates,"{skin:?} 动画标记");
    }
    h.app.settings.skin=crate::model::Skin::Classic;
    h.frame(vec![]);
    assert_eq!(crate::gpu_glass::skin_hlsl(),0,"切回普通皮肤要清掉 PS 编码");
    assert!(!crate::gpu_glass::lens_hlsl());
}

#[test]
fn fluted_glass_uses_hlsl_refraction_pass() {
    // 长虹玻璃是真折射皮肤：需要 WGC 抓屏，runtime 选 fluted_glass_ps.bin（lens 家族语义），
    // 但 PS 不处理控件透镜，前景仍走 egui 普通样式（与玻璃透镜一致）。
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.skin=crate::model::Skin::FlutedGlass;
    assert!(h.app.needs_glass_pass(), "长虹玻璃需要抓屏做棱纹折射");
    h.frame(vec![]);
    assert!(crate::gpu_glass::lens_hlsl(), "长虹玻璃复用 lens 家族的投影/底座语义");
    assert!(crate::gpu_glass::fluted_hlsl(), "runtime 应切到 fluted_glass_ps.bin");
    assert!(!h.app.glassy() && !h.app.hlsl_glass_pass(), "棱纹 PS 不画控件透镜，前景走 egui");

    h.app.settings.skin=crate::model::Skin::GlassLens;
    h.frame(vec![]);
    assert!(crate::gpu_glass::lens_hlsl() && !crate::gpu_glass::fluted_hlsl(), "切回玻璃透镜应选 lens_ps");

    h.app.settings.skin=crate::model::Skin::Classic;
    h.frame(vec![]);
    assert!(!crate::gpu_glass::lens_hlsl() && !crate::gpu_glass::fluted_hlsl(), "切回普通皮肤应清掉两个标志");
}

#[test]
fn notice_detail_takes_over_gpu_glass_controls() {
    // 右侧圆形通知点开详情后，底层页面的翻页/设置控件透镜不得残留：
    // 通知详情页接管面板时 ctl_glass_ready 必须为 false，关闭后恢复。
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.skin=crate::model::Skin::Liquid;
    h.app.open=true;
    h.app.reveal=1.0;
    assert!(h.app.ctl_glass_ready_for_controls(), "液态展开态应有 GPU 控件透镜");
    h.app.notice_details=true;
    assert!(!h.app.ctl_glass_ready_for_controls(), "通知详情页应清掉底层翻页/设置玻璃");
    h.app.notice_details=false;
    assert!(h.app.ctl_glass_ready_for_controls(), "关掉详情后恢复控件玻璃");
}

#[test]
fn glass_pill_rim_stays_on_outline_while_collapsing() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for ppp in [1.0,1.25,1.5,2.0] {
        let mut h=H::new();
        h.app.settings.skin=crate::model::Skin::GlassLight;
        h.app.settings.island_shape=crate::model::IslandShape::Pill;
        h.ctx.set_zoom_factor(ppp);
        h.hover(Pos2::new(WIN_W/2.0,15.0),1.5);
        assert!(h.app.progress()>0.99);
        h.cursor=None;
        let mut raster=crate::preview_raster::Raster::new((crate::app::CANVAS_W*ppp) as usize,(WIN_H*ppp) as usize);
        let mut checked=0;
        for frame in 0..100 {
            h.frame(vec![egui::Event::PointerGone]);
            let rims=h.shapes.iter().filter_map(|s|match &s.shape {
                egui::Shape::Rect(r) if r.rect.width()>100.0 && r.rect.height()>=10.0=>Some((s.clone(),r.rect,if r.stroke.is_empty(){r.fill.a() as f32/255.0}else{0.0})),
                _=>None,
            }).collect::<Vec<_>>();
            for (shape,rect,alpha) in rims {
                checked+=1;
                raster.buf.fill([0.0;4]);
                raster.draw(&h.ctx.tessellate(vec![shape],ppp),ppp);
                let y=(rect.center().y*ppp).floor() as usize;
                let left=((rect.left()+4.0)*ppp).ceil() as usize;
                let right=((rect.right()-4.0)*ppp).floor() as usize;
                for x in left..right {
                    assert!((raster.buf[y*raster.w+x][3]-alpha).abs()<0.02,"胶囊中心出现接缝：ppp={ppp}, frame={frame}, rect={rect:?}, x={x}, alpha={alpha}, actual={}",raster.buf[y*raster.w+x][3]);
                }
            }
        }
        assert!(checked>=100,"应覆盖完整收起动画");
    }
}

#[test]
fn arrows_and_dots_switch_pages() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    h.hover(Pos2::new(WIN_W / 2.0, 12.0), 1.0);
    h.click(H::local(398.0, 68.0));
    assert_eq!(h.app.page, 1);
    h.hover(H::local(300.0, 60.0), 0.8);
    h.click(H::local(21.0, 68.0));
    assert_eq!(h.app.page, 0);
    h.hover(H::local(300.0, 60.0), 0.8);
    h.click(H::local(398.0, 68.0));
    h.hover(H::local(300.0, 60.0), 0.8);
    h.click(H::local(398.0, 68.0));
    assert_eq!(h.app.page, 2);
}

#[test]
fn wheel_navigation_reaches_every_page_in_both_directions(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.shelf.items.clear();h.app.todos.items.clear();
    h.app.set_page_visible(11,false); // 测试假定原 9 页，关掉默认开启的时光岛
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);
    h.hover(H::local(210.0,18.0),0.3);
    for (delta,pages) in [(-40.0,[1,2,3,4,5,6,7,8,0]),(40.0,[8,7,6,5,4,3,2,1,0])] {
        for page in pages {
            h.wheel(delta);
            assert_eq!(h.app.page,page,"滚轮翻页不能被空的置物架或待办卡住");
            h.hover(H::local(210.0,18.0),0.25);
        }
    }
}

#[test]
fn wheel_scrolls_lists_only_inside_content_and_respects_edges(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.todos.items=(0..4).map(|i|crate::model::TodoItem{text:format!("任务 {i}"),done_on:None,due:None,reminded:false,..Default::default()}).collect();
    h.app.shelf.items=(0..6).map(|i|std::path::PathBuf::from(format!("scroll-test-{i}.txt"))).collect();
    for page in [3,4] {
        h.app.show_page(page);h.hover(H::local(300.0,60.0),1.0);
        h.wheel(-40.0);
        assert_eq!(h.app.page,page,"有更多内容时应先滚动列表");
        assert_eq!(if page==3 {h.app.shelf_first}else{h.app.todo_first},1);
        h.hover(H::local(300.0,60.0),0.25);h.wheel(-40.0);
        assert_eq!(h.app.page,page,"内容溢出时滚到底也应留在本页");
        h.app.show_page(page);h.hover(H::local(210.0,18.0),0.3);h.wheel(-40.0);
        assert_eq!(h.app.page,page+1,"顶栏滚轮不应被内容列表拦截");
    }
}

#[test]
fn wheel_handles_small_deltas_without_skipping_pages_on_bursts(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);h.hover(H::local(210.0,18.0),0.3);
    for _ in 0..16 {h.wheel(-0.5);}
    assert_eq!(h.app.page,1,"高精度滚轮的小幅输入应能累积成一次翻页");
    h.hover(H::local(210.0,18.0),0.3);
    for _ in 0..5 {h.wheel(-40.0);}
    assert_eq!(h.app.page,2,"一次连续滚动不能瞬间跳过多个页面");
}

#[test]
fn kiro_cancelled_or_closed_connections_cannot_save_late_results(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for close_settings in [false,true]{
        let mut h=H::new();let saved=h.app.quota.config.clone();h.app.settings_open=true;h.app.quota.connect_open=true;
        let(connect,tx)=crate::quota::kiro::Connect::pending(None);h.app.quota.kiro_connecting=Some(connect);
        if close_settings{h.app.settings_open=false;}else{h.app.quota.connect_open=false;}
        h.app.quota_tick();assert!(h.app.quota.kiro_connecting.as_ref().unwrap().cancelled());
        tx.send(Ok(crate::quota::kiro::Connected{source:"kiro.json".into(),label:"Kiro".into(),snapshot:kiro_snapshot(900.0,1000.0)})).unwrap();
        h.app.quota_tick();assert_eq!(h.app.quota.config,saved);assert!(h.app.quota.kiro_connecting.is_none());assert!(h.app.quota.rows.is_empty());
    }
}

#[test]
fn kiro_logo_and_point_details_fit_the_card(){
    use crate::quota::{Amount,Event,Provider,Snapshot,Window};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.quota.config.accounts.push(crate::quota::Account{id:"kiro".into(),provider:Provider::Kiro,alias:"Kiro".into(),source:"kiro.json".into(),slot:None,enabled:true,pinned:true});
    h.app.quota.config.selected="kiro".into();
    let reset=Some((chrono::Local::now()+chrono::Duration::days(20)).timestamp());
    h.app.quota_event(Event{id:"kiro".into(),result:Ok(Snapshot{kiro:kiro_snapshot(904.09,1000.0).kiro,plan:"KIRO PRO".into(),at:chrono::Utc::now().timestamp(),
        windows:vec![Window{label:"月度额度".into(),seconds:None,remaining:90.4,reset,amount:Some(Amount::new(904.09,1000.0))}],..Default::default()})});
    h.app.show_page(6);h.hover(H::local(300.0,60.0),1.0);
    let center=H::local(103.0,105.0);
    let inner=h.shapes.iter().filter_map(|shape|match &shape.shape{
        egui::Shape::Circle(circle) if circle.center.distance(center)<0.5 && circle.radius>15.0 && circle.stroke.width>0.0=>Some(circle.radius-circle.stroke.width/2.0),
        egui::Shape::Path(path) if path.points.len()>2 && path.stroke.width>0.0=>{let radius=path.points[0].distance(center);((15.0..35.0).contains(&radius) && path.points.iter().all(|point|(point.distance(center)-radius).abs()<0.5)).then_some(radius-path.stroke.width/2.0)},
        _=>None}).reduce(f32::min).unwrap_or(35.0);
    let text=|wanted:&str|h.shapes.iter().find_map(|shape|match &shape.shape{egui::Shape::Text(text)if text.galley.text()==wanted=>Some(text.visual_bounding_rect()),_=>None});
    let logo=h.shapes.iter().find_map(|shape|match &shape.shape{egui::Shape::Mesh(mesh)=>{let rect=mesh.calc_bounds();(rect.center().distance(center)<0.8&&(30.0..36.0).contains(&rect.width())).then_some(rect)},_=>None}).expect("圆环中心应显示 Kiro 标识");
    for corner in [logo.left_top(),logo.right_top(),logo.left_bottom(),logo.right_bottom()]{assert!(corner.distance(center)+0.5<inner,"标识应位于额度环内");}
    let center_area=Rect::from_center_size(center,Vec2::splat(40.0));
    assert!(!h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(t) if center_area.intersects(t.visual_bounding_rect()))),"圆环中心应只显示 Kiro 标识");
    let label=text("月度额度剩余").expect("周期说明");let value=text("904.1 / 1000 点").expect("剩余量与总额");
    assert!(!label.intersects(value),"说明与数值不得重叠");
    assert!(h.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Text(text) if text.galley.text()=="Kiro · KIRO PRO")),"套餐名应显示");
    if let Some(dest)=std::env::var_os("DAOZAI_KIRO_PREVIEW_DIR"){
        let mut raster=crate::preview_raster::Raster::new((WIN_W*2.0) as usize,(WIN_H*2.0) as usize);
        let t=h.t+1.0/60.0;
        let env=Env{t,clock:"09:41:00".into(),today:"2026-10-31".into(),date:"10月31日 周六".into(),battery:h.power.0,charging:h.power.1,media:h.media.clone(),bt_ready:true,..Default::default()};
        let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H))),time:Some(t),
            viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
        let output=h.ctx.run_ui(raw, |ui|{let win=ui.max_rect();h.app.frame(ui,win,&env);});
        raster.update_textures(&output.textures_delta);
        raster.buf.fill([0.09,0.11,0.18,1.0]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
        let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
        image::save_buffer(std::path::PathBuf::from(&dest).join("kiro-credits.png"),&rgba,raster.w as u32,raster.h as u32,image::ColorType::Rgba8).unwrap();
        raster.free_textures(&output.textures_delta);
    }
}

#[test]
#[ignore="按需导出 Kiro 积分池、万元额套餐及设置明细"]
fn kiro_credit_pools_gallery(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_KIRO_PREVIEW_DIR").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    for(skin,name)in [(crate::model::Skin::Classic,"dark"),(crate::model::Skin::GlassLight,"light")]{for pools in [false,true]{
        let mut h=H::new();h.app.settings.skin=skin;let mut snapshot=kiro_snapshot(10000.0,10000.0);
        if pools{snapshot=crate::quota::parse(crate::quota::Provider::Kiro,&serde_json::json!({"userInfo":{"userId":"ui-kiro-user"},"subscriptionInfo":{"subscriptionTitle":"KIRO PRO"},"usageBreakdownList":[{"resourceType":"CREDIT","usageLimitWithPrecision":1000,"currentUsageWithPrecision":1000,"nextDateReset":1796083200_i64,"freeTrialInfo":{"freeTrialStatus":"ACTIVE","usageLimit":500,"currentUsage":100,"freeTrialExpiry":1827619200_i64},"bonuses":[{"status":"ACTIVE","displayName":"加购点数","usageLimit":125,"currentUsage":25,"expiresAt":1827619200_i64}]}]})).unwrap();}
        let id="kiro".to_owned();h.app.quota.config.accounts.push(crate::quota::Account{id:id.clone(),provider:crate::quota::Provider::Kiro,alias:"Kiro".into(),source:"kiro.json".into(),slot:None,enabled:true,pinned:true});h.app.quota.config.selected=id.clone();h.app.quota_event(crate::quota::Event{id,result:Ok(snapshot)});h.app.show_page(6);
        let mut raster=feature_raster();shoot_feature(&mut h,&mut raster,&dest,&format!("kiro-{name}-{}",if pools{"pools"}else{"power"}),75,Some(H::local(300.0,60.0)),"2026-11-11");
        if pools{
            h.app.settings.settings_theme=if name=="light"{crate::settings_theme::SettingsTheme::Light}else{crate::settings_theme::SettingsTheme::Dark};h.app.settings_tab=11;h.app.open_settings();h.ctx.set_embed_viewports(false);
            let size=egui::vec2(650.0,650.0);let ppp=1.5;let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();
            egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{let id=viewport.ids.this;let raw=egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,size)),viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(ppp),..Default::default()})).collect(),..Default::default()};*capture.lock().unwrap()=Some(ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui)));});
            let mut raster=crate::preview_raster::Raster::new(975,975);
            for frame in 0..6{let root=h.ctx.run_ui(egui::RawInput::default(), |ui| h.app.settings_ui(ui.ctx(),false));raster.update_textures(&root.textures_delta);let child=output.lock().unwrap().take().unwrap();raster.update_textures(&child.textures_delta);
                if frame==5{raster.buf.fill([0.1,0.1,0.1,1.0]);raster.draw(&h.ctx.tessellate(child.shapes,child.pixels_per_point),child.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);image::save_buffer(dest.join(format!("kiro-{name}-settings.png")),&rgba,975,975,image::ColorType::Rgba8).unwrap();}raster.free_textures(&root.textures_delta);raster.free_textures(&child.textures_delta);
            }
        }
    }}
}

#[test]
#[ignore="按需导出 Kiro 模拟数据与连接状态界面，不读取真实账号"]
fn kiro_simulated_states_gallery(){
    use crate::quota::{Account,Event,Provider};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_KIRO_PREVIEW_DIR").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    let at=chrono::DateTime::parse_from_rfc3339("2026-11-11T01:41:00Z").unwrap().timestamp();
    let expires=chrono::DateTime::parse_from_rfc3339("2027-11-01T00:00:00Z").unwrap().timestamp();
    for(skin,theme)in [(crate::model::Skin::Classic,"dark"),(crate::model::Skin::GlassLight,"light")]{
        for scene in ["monthly","pools","overage","small","power","loading","expired","stale","details","connecting","cancelled","identity"]{
            let mut h=H::new();h.app.settings.skin=skin;h.app.settings.pet=false;
            let mut value=serde_json::json!({"userInfo":{"userId":"simulation-user-a"},"subscriptionInfo":{"subscriptionTitle":"KIRO PRO"},"usageBreakdownList":[{"resourceType":"CREDIT","usageLimitWithPrecision":1000.0,"currentUsageWithPrecision":95.91,"nextDateReset":1796083200_i64}]});
            if matches!(scene,"pools"|"details"){
                value["usageBreakdownList"][0]["currentUsageWithPrecision"]=serde_json::json!(1000.0);
                value["usageBreakdownList"][0]["freeTrialInfo"]=serde_json::json!({"freeTrialStatus":"ACTIVE","usageLimit":500,"currentUsage":100,"freeTrialExpiry":expires});
                value["usageBreakdownList"][0]["bonuses"]=serde_json::json!([{"status":"ACTIVE","displayName":"加购点数","usageLimit":125,"currentUsage":25,"expiresAt":expires}]);
            }else if scene=="overage"{
                value["usageBreakdownList"][0]["currentUsageWithPrecision"]=serde_json::json!(1080.0);
                value["usageBreakdownList"][0]["currentOveragesWithPrecision"]=serde_json::json!(80.0);
                value["usageBreakdownList"][0]["overageCapWithPrecision"]=serde_json::json!(200.0);
                value["overageConfiguration"]=serde_json::json!({"overageStatus":"ENABLED"});
            }else if scene=="small"{value["usageBreakdownList"][0]["currentUsageWithPrecision"]=serde_json::json!(999.99);}
            else if scene=="power"{value["subscriptionInfo"]["subscriptionTitle"]=serde_json::json!("KIRO POWER");value["usageBreakdownList"][0]["usageLimitWithPrecision"]=serde_json::json!(10000.0);value["usageBreakdownList"][0]["currentUsageWithPrecision"]=serde_json::json!(0.0);}
            let mut snapshot=crate::quota::parse(Provider::Kiro,&value).unwrap();snapshot.at=at;
            let id="kiro-simulation".to_owned();let owner=snapshot.kiro.as_ref().unwrap().owner.clone();
            h.app.quota.config.accounts.push(Account{id:id.clone(),provider:Provider::Kiro,alias:"Kiro".into(),source:"simulation-kiro.json".into(),slot:Some(owner),enabled:true,pinned:true});h.app.quota.config.selected=id.clone();
            if !matches!(scene,"loading"|"expired"|"connecting"|"cancelled"){
                h.app.quota_event(Event{id:id.clone(),result:Ok(snapshot)});
            }
            match scene{
                "loading"=>{h.app.quota.busy.insert(id.clone());},
                "expired"=>h.app.quota_event(Event{id:id.clone(),result:Err("Kiro 登录已过期，请打开 Kiro 重新登录后刷新额度".into())}),
                "stale"=>{h.app.quota_event(Event{id:id.clone(),result:Err("无法连接 Kiro 额度服务，请检查网络或代理".into())});assert_eq!(h.app.quota.rows[&id].as_ref().unwrap().at,at);assert!(h.app.quota.stale.contains_key(&id));},
                "identity"=>{
                    let account=h.app.quota.config.accounts[0].clone();let mut other=value.clone();other["userInfo"]["userId"]=serde_json::json!("simulation-user-b");let other=crate::quota::parse(Provider::Kiro,&other).unwrap();
                    let error=crate::quota::kiro::check_owner(&account,&other).unwrap_err();h.app.quota_event(Event{id:id.clone(),result:Err(error)});
                    assert_eq!(h.app.quota.rows[&id].as_ref().unwrap().kiro.as_ref().unwrap().owner,account.slot.unwrap());
                },
                _=>{}
            }
            let settings=matches!(scene,"details"|"connecting"|"cancelled"|"identity");
            if settings{
                h.app.settings.settings_theme=if theme=="light"{crate::settings_theme::SettingsTheme::Light}else{crate::settings_theme::SettingsTheme::Dark};h.app.settings_tab=11;h.app.open_settings();h.ctx.set_embed_viewports(false);
                let _pending=if matches!(scene,"connecting"|"cancelled"){
                    h.app.quota.config.accounts.clear();h.app.quota.provider=Provider::Kiro;h.app.quota.alias="个人账号".into();h.app.quota.connect_open=true;
                    let(mut connect,tx)=crate::quota::kiro::Connect::pending(None);if scene=="cancelled"{connect.cancel();}h.app.quota.kiro_connecting=Some(connect);Some(tx)
                }else{None};
                let size=egui::vec2(690.0,620.0);let ppp=1.5;let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();
                egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{let id=viewport.ids.this;let raw=egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,size)),viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(ppp),..Default::default()})).collect(),..Default::default()};*capture.lock().unwrap()=Some(ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui)));});
                let mut raster=crate::preview_raster::Raster::new(1035,930);
                for frame in 0..8{
                    let root=h.ctx.run_ui(egui::RawInput::default(), |ui| h.app.settings_ui(ui.ctx(),false));raster.update_textures(&root.textures_delta);let child=output.lock().unwrap().take().unwrap();raster.update_textures(&child.textures_delta);
                    if frame==7{
                        if scene=="identity"{let count=child.shapes.iter().filter_map(|s|match &s.shape{egui::Shape::Text(t)=>Some(t.galley.text().matches("月度额度").count()),_=>None}).sum::<usize>();assert_eq!(count,1,"普通套餐只显示一行月度额度");}
                        raster.buf.fill([0.20,0.24,0.32,1.0]);raster.draw(&h.ctx.tessellate(child.shapes,child.pixels_per_point),child.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);image::save_buffer(dest.join(format!("{theme}-{scene}.png")),&rgba,1035,930,image::ColorType::Rgba8).unwrap();}
                    raster.free_textures(&root.textures_delta);raster.free_textures(&child.textures_delta);
                }
            }else{
                h.app.show_page(6);let mut raster=feature_raster();
                for frame in 0..75{
                    h.t+=1.0/60.0;let cursor=Some(H::local(300.0,60.0));
                    let env=Env{t:h.t,clock:"09:41:00".into(),today:"2026-11-11".into(),date:"11月11日 周三".into(),cursor,bt_ready:true,..Default::default()};
                    let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(crate::app::CANVAS_W,WIN_H))),time:Some(h.t),events:vec![egui::Event::PointerMoved(cursor.unwrap())],viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
                    let output=h.ctx.run_ui(raw, |ui|{h.app.frame(ui,Rect::from_min_size(ui.max_rect().min,Vec2::new(WIN_W,WIN_H)),&env);});raster.update_textures(&output.textures_delta);
                    if frame==74{
                        let texts=output.shapes.iter().filter_map(|s|match &s.shape{egui::Shape::Text(t)=>Some(t.galley.text()),_=>None}).collect::<Vec<_>>().join(" ");
                        if scene=="small"{assert!(texts.contains("0.01"));}if scene=="loading"{assert!(texts.contains("正在更新"));}if scene=="expired"{assert!(texts.contains("登录已过期"));}
                        raster.buf.fill([0.20,0.24,0.32,1.0]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                        let image=image::RgbaImage::from_raw(raster.w as u32,raster.h as u32,rgba).unwrap();image::imageops::crop_imm(&image,200,0,880,380).to_image().save(dest.join(format!("{theme}-{scene}.png"))).unwrap();
                    }raster.free_textures(&output.textures_delta);
                }
            }
        }
    }
}

#[test]
fn page_visibility_is_saved_and_sets_the_starting_page() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    assert_eq!(h.app.settings.visible_pages,[true,true,true,true,true,true,true,true,true,false,false,true]);
    assert!(h.app.settings.show_battery);
    h.app.settings.show_battery=false;
    h.app.set_page_visible(0,false);
    h.app.set_page_visible(3,false);
    h.app.settings.save();
    let settings=crate::model::Settings::load();
    assert!(!settings.show_battery);
    assert_eq!(settings.visible_pages,[false,true,true,false,true,true,true,true,true,false,false,true]);
    let restarted=App::new(&h.ctx,Options{fetch_lyrics:false,pet_idle:1e9,..Default::default()});
    assert_eq!(restarted.page(),1);
    assert_eq!(restarted.settings.visible_pages,settings.visible_pages);
    assert!(!restarted.settings.show_battery);
    std::fs::write(crate::model::config_dir().join("settings.txt"),"visible_pages=000000\n").unwrap();
    assert_eq!(crate::model::Settings::load().visible_pages,[true,false,false,false,false,false,false,false,false,false,false,false]);
    std::fs::write(crate::model::config_dir().join("settings.txt"),"visible_pages=1000000\n").unwrap();
    let legacy=crate::model::Settings::load();
    assert_eq!(legacy.visible_pages,[true,false,false,false,false,false,false,true,true,false,false,true],"旧版页面开关应保留，并开启新增的日程页与天气页与时光岛");
    assert_eq!(legacy.hidden_settings_pages,[false;12],"旧版关闭的页面应保留设置入口");
    std::fs::write(crate::model::config_dir().join("settings.txt"),"visible_pages=invalid\n").unwrap();
    assert_eq!(crate::model::Settings::load().visible_pages,[true,true,true,true,true,true,true,true,true,false,false,true]);
}

#[test]
fn page_visibility_skips_hidden_pages_in_every_navigation_control() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    for page in [1,3,4,6,7,8,11] {h.app.set_page_visible(page,false);}
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);
    for expected in [2,5,0] {
        h.click(H::local(398.0,68.0));
        assert_eq!(h.app.page,expected);
        h.hover(H::local(300.0,60.0),0.7);
    }
    h.click(H::local(PW/2.0+6.0,132.8));
    assert_eq!(h.app.page,2,"底部圆点应仅包含启用的页面");
    h.hover(H::local(300.0,60.0),0.7);
    h.frame(vec![egui::Event::Key{key:egui::Key::ArrowRight,physical_key:None,pressed:true,repeat:false,modifiers:Default::default()}]);
    assert_eq!(h.app.page,5);
    h.frame(vec![egui::Event::Key{key:egui::Key::ArrowRight,physical_key:None,pressed:false,repeat:false,modifiers:Default::default()}]);
    h.hover(H::local(300.0,60.0),0.7);
    h.frame(vec![egui::Event::MouseWheel{unit:egui::MouseWheelUnit::Point,delta:Vec2::new(0.0,40.0),phase:egui::TouchPhase::Move,modifiers:Default::default(),source:egui::MouseWheelSource::Unknown}]);
    assert_eq!(h.app.page,2,"滚轮应跳过隐藏页面");
    h.click(H::local(21.0,68.0));
    assert_eq!(h.app.page,0);
}

#[test]
fn page_visibility_moves_away_from_hidden_page_and_keeps_one_page() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.go(4,1.0);
    h.app.adding=true;
    h.app.set_page_visible(4,false);
    assert_eq!(h.app.page,0);
    assert!(!h.app.is_editing());
    for page in [0,1,3,5,6,7,8,11] {h.app.set_page_visible(page,false);}
    assert_eq!(h.app.page,2);
    h.app.set_page_visible(2,false);
    assert!(h.app.settings.visible_pages[2],"不能关闭最后一个页面");
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);
    h.click(H::local(398.0,68.0));
    h.click(H::local(21.0,68.0));
    assert_eq!(h.app.page,2);
    h.app.set_page_visible(5,true);
    h.hover(H::local(300.0,60.0),0.7);
    h.click(H::local(398.0,68.0));
    assert_eq!(h.app.page,5,"重新开启的页面应恢复导航");
}

#[test]
fn page_visibility_does_not_reopen_hidden_pages_through_shortcuts_or_drops() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.set_page_visible(5,false);
    h.app.show_page(5);
    assert_eq!(h.app.page,0);
    assert!(h.app.settings_open);
    assert_eq!(h.app.settings_tab,7,"隐藏页面的入口应进入对应设置");
    h.app.set_page_visible(3,false);
    let file=crate::model::config_dir().join("shelf-hidden.txt");
    std::fs::create_dir_all(crate::model::config_dir()).unwrap();
    std::fs::write(&file,"test").unwrap();
    h.app.on_drop(vec![file]);
    assert_eq!(h.app.page,0);
    assert!(h.app.shelf.items.is_empty());
}

#[test]
fn about_links_open_directly_on_click(){
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let ctx=egui::Context::default();
    let opened=std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    fn draw(ctx:&egui::Context,opened:&std::rc::Rc<std::cell::RefCell<Vec<String>>>,events:Vec<egui::Event>)->egui::FullOutput{
        let sink=opened.clone();
        ctx.run_ui(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(700.0,700.0))),events,..Default::default()}, |ui|{
            egui::CentralPanel::default().show(ui,|ui|{
                crate::extras::about_upstream_with(ui,|url|sink.borrow_mut().push(url.to_string()));
                ui.add_space(10.0);
            });
        })
    }
    let out=draw(&ctx,&opened,vec![]);
    // 找到两个链接文字位置
    let mut pos=Vec::new();
    for sh in &out.shapes {
        if let egui::Shape::Text(t)=&sh.shape {
            let text=t.galley.text();
            if text=="github.com/cayww/daozai-custom" || text=="github.com/Renly1994/xiaotang-daozai" {
                pos.push((text.to_string(),t.visual_bounding_rect().center()));
            }
        }
    }
    assert_eq!(pos.len(),2,"应渲染两个项目链接，实际 {:?}",pos.iter().map(|x|&x.0).collect::<Vec<_>>());
    for (_label,p) in pos {
        let _=draw(&ctx,&opened,vec![egui::Event::PointerMoved(p),egui::Event::PointerButton{pos:p,button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}]);
        draw(&ctx,&opened,vec![egui::Event::PointerButton{pos:p,button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}]);
    }
    let urls=opened.borrow().clone();
    assert!(urls.iter().any(|u|u=="https://github.com/cayww/daozai-custom"),"点击定制仓库链接应立即打开，实际 {:?}",urls);
    assert!(urls.iter().any(|u|u=="https://github.com/Renly1994/xiaotang-daozai"),"点击上游仓库链接应立即打开，实际 {:?}",urls);
    let after=draw(&ctx,&opened,vec![]);
    assert_eq!(after.viewport_output[&egui::ViewportId::ROOT].repaint_delay,std::time::Duration::ZERO,"点击链接后应立即请求重绘，避免等主视口下一次轮询");
}

#[test]
fn timer_counts_elapsed_time_after_sleep() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = H::new();
    h.frame(vec![]);
    h.app.pomo.running = true;
    h.app.pomo.remaining = 120.0;
    h.t += 60.0;
    h.frame(vec![]);
    assert!(h.app.pomo.remaining < 61.0, "挂起恢复后必须补算实际流逝时间");
}

#[test]
fn reminders_are_visible_while_collapsed_and_can_be_disabled(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.frame(vec![]);
    h.t+=2701.0;h.frame(vec![]);assert!(h.app.notice.is_some());assert!(h.cmds.iter().any(|c|matches!(c,crate::app::Cmd::Notify(t,..)if t.contains("喝水"))));
    h.app.water.remind=false;h.app.settings.sit_remind=false;h.app.notice=None;h.cmds.clear();h.t+=2800.0;h.frame(vec![]);assert!(h.app.notice.is_none());
}

#[test]
fn singing_microphone_moves_relative_to_the_face_and_disappears_on_pause(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.app.settings.pet=true;
    h.media=crate::smtc::NowPlaying{title:"Track".into(),artist:"Artist".into(),playing:true,duration:120.0,..Default::default()};
    for _ in 0..120 {h.frame(vec![]);}
    let head=|shapes:&[egui::epaint::ClippedShape]|shapes.iter().find_map(|s|match &s.shape {
        egui::Shape::Circle(circle) if (circle.radius-2.6).abs()<0.01=>Some(circle.center),_=>None,
    });
    let mut offsets=Vec::new();
    for _ in 0..120 {
        h.frame(vec![]);
        let head=head(&h.shapes).expect("演唱应显示球头麦克风");
        let eyes:Vec<_>=h.shapes.iter().filter_map(|s|match &s.shape {
            egui::Shape::Path(p) if p.points.len()==13 && (p.stroke.width-2.8).abs()<0.01=>Some(p.points.iter().map(|p|p.y).sum::<f32>()/13.0),_=>None,
        }).collect();
        assert_eq!(eyes.len(),2);offsets.push(head.y-(eyes[0]+eyes[1])/2.0);
    }
    if crate::bar_layout::animations_enabled(){
        let range=offsets.iter().copied().fold(f32::NEG_INFINITY,f32::max)-offsets.iter().copied().fold(f32::INFINITY,f32::min);
        assert!(range>0.4,"麦克风需要有独立动态");
    }
    h.media.playing=false;for _ in 0..90 {h.frame(vec![]);}
    assert!(head(&h.shapes).is_none(),"暂停后应收起麦克风");
}

#[test]
fn mascot_wakes_before_returning_to_idle(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.app.opts.pet_idle=45.0;
    h.frame(vec![]);h.t+=190.0;for _ in 0..60 {h.frame(vec![]);}
    assert_eq!(format!("{:?}",h.app.pet_state()),"Sleeping");
    h.cursor=Some(Pos2::new(550.0,100.0));h.frame(vec![egui::Event::PointerMoved(h.cursor.unwrap())]);
    assert_eq!(format!("{:?}",h.app.pet_state()),"Waking");
    for _ in 0..180 {h.frame(vec![]);}
    assert_eq!(format!("{:?}",h.app.pet_state()),"Awake");
}

#[test]
fn mascot_power_and_network_recover_without_stale_warning(){
    use crate::extras::PetState;
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.power=(Some(15),false);h.frame(vec![]);assert_eq!(h.app.pet_state(),PetState::Worried);
    h.power.1=true;h.frame(vec![]);assert_eq!(h.app.pet_state(),PetState::Awake);
    h.network=Some(false);h.frame(vec![]);assert_eq!(h.app.pet_state(),PetState::Worried);
    h.network=Some(true);h.frame(vec![]);assert_eq!(h.app.pet_state(),PetState::Awake);
    h.power=(None,false);h.network=None;h.frame(vec![]);assert_eq!(h.app.pet_state(),PetState::Awake);
}

#[test]
fn mascot_system_idle_wakes_once_then_follows_pointer(){
    use crate::extras::PetState;
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.app.opts.pet_idle=45.0;
    h.system_idle=Some(200.0);h.frame(vec![]);assert_eq!(h.app.pet_state(),PetState::Sleeping);
    h.system_idle=Some(0.0);h.frame(vec![]);assert_eq!(h.app.pet_state(),PetState::Waking);
    for _ in 0..180 {h.frame(vec![]);}assert_eq!(h.app.pet_state(),PetState::Awake);
    h.cursor=Some(Pos2::new(WIN_W/2.0,50.0));
    for _ in 0..60 {h.frame(vec![]);}assert_eq!(h.app.pet_state(),PetState::Curious);assert!(!h.app.open);
}

#[test]
#[ignore = "按需导出吉祥物的实际渲染画面"]
fn mascot_expression_gallery(){
    use crate::extras::PetState;
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::env::var_os("DAOZAI_PET_PREVIEW_DIR").map(std::path::PathBuf::from)
        .unwrap_or_else(||std::env::temp_dir().join(format!("daozai-pet-preview-{}",std::process::id())));
    std::fs::create_dir_all(&dest).unwrap();
    let states=[("awake",PetState::Awake),("curious",PetState::Curious),("waking",PetState::Waking),
        ("happy",PetState::Happy),("satisfied",PetState::Satisfied),("music",PetState::Music),
        ("worried",PetState::Worried),("focused",PetState::Focused),("dozing",PetState::Dozing),("sleeping",PetState::Sleeping)];
    for (name,state) in states {
        let mut h=H::new();h.app.pet.react(state);
        let mut raster=crate::preview_raster::Raster::new(1280,380);
        let last=if state==PetState::Waking{42}else{79};
        for frame in 0..=last {
            let t=frame as f64/60.0;
            let env=Env{t,clock:"09:41:00".into(),today:"2026-10-31".into(),date:"10月31日 周六".into(),..Default::default()};
            let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H))),time:Some(t),
                viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
            let output=h.ctx.run_ui(raw, |ui|{
                    let win=ui.max_rect();h.app.frame(ui,win,&env);
                });
            raster.update_textures(&output.textures_delta);
            if frame==last {
                raster.buf.fill([0.09,0.11,0.18,1.0]);
                raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
                let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                assert!(rgba.chunks_exact(4).any(|p|p[0]>230&&p[1]>230&&p[2]>230),"表情画面不能空白：{name}");
                image::save_buffer(dest.join(format!("{name}.png")),&rgba,1280,380,image::ColorType::Rgba8).unwrap();
            }
            raster.free_textures(&output.textures_delta);
        }
    }
    eprintln!("表情预览：{}",dest.display());
}

#[test]
#[ignore="按需导出接入程序后的十二组表情"]
fn mascot_integrated_expression_gallery(){
    use crate::pet_expressions::Expression;
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_PET_INTEGRATED_PREVIEW").expect("需指定预览目录"));
    std::fs::create_dir_all(&dest).unwrap();
    for (name,skin) in [("classic",crate::model::Skin::Classic),("cream",crate::model::Skin::Cream),("glass",crate::model::Skin::GlassLight)] {
        let mut h=H::new();h.app.settings.pet=true;h.app.settings.minimal=false;h.app.settings.skin=skin;
        let mut raster=crate::preview_raster::Raster::new(1280,540);
        let mut sequence=0;
        for (index,expression) in Expression::ALL.into_iter().enumerate() {
            for frame in 0..=(expression.duration()*20.0).ceil() as usize {
                if frame==1 {h.app.pet.expressions.play(expression);}
                let t=sequence as f64/20.0;sequence+=1;
                let env=Env{t,clock:"09:41:00".into(),today:"2026-11-06".into(),date:"11月6日 周五".into(),idle_seconds:Some(0.0),..Default::default()};
                let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H))),time:Some(t),
                    viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
                let output=h.ctx.run_ui(raw, |ui|{
                    let win=ui.max_rect();h.app.frame(ui,win,&env);
                });
                raster.update_textures(&output.textures_delta);
                if frame>0 {
                    raster.buf.fill([0.95,0.96,0.98,1.0]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
                    let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);let image=image::RgbaImage::from_raw(1280,540,rgba).unwrap();
                    image::imageops::crop_imm(&image,440,0,400,100).to_image().save(dest.join(format!("{name}-{index:02}-{frame:03}.png"))).unwrap();
                }
                raster.free_textures(&output.textures_delta);
            }
        }
    }
}

/// 微信语音来电：响铃期间任务栏持续闪动，按秒渲染岛体，排查样式问题。
#[test]
#[ignore="生成来电响铃时的岛体逐帧画面，供人工查看"]
fn preview_wechat_call_ringing(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::env::var_os("DAOZAI_CALL_PREVIEW_DIR").map(std::path::PathBuf::from)
        .unwrap_or_else(||std::env::temp_dir().join(format!("daozai-call-preview-{}",std::process::id())));
    std::fs::create_dir_all(&dest).unwrap();
    // 单条提醒 / 响铃期间反复提醒 / 来电窗口在另一个进程里（被当成第二个账号）。
    for (scenario,minimal) in [("single",false),("single",true),("ringing",false),("ringing",true),("twoproc",false),("twoproc",true)] {
        let mode=format!("{scenario}-{}",if minimal{"minimal"}else{"normal"});
        let mut h=H::new();h.app.settings.wechat_notifications=true;h.app.settings.minimal=minimal;
        let mut raster=crate::preview_raster::Raster::new(1280,380);
        for frame in 0..=(16*60) {
            let t=frame as f64/60.0;
            match scenario {
                "single" if frame==60=>h.app.receive_wechat_reminder_from(4242,0x1234),
                "ringing" if frame>=60 && t<12.0 && frame%330==60=>h.app.receive_wechat_reminder_from(4242,0x1234),
                "twoproc" if frame==60=>h.app.receive_wechat_reminder_from(4242,0x1234),
                "twoproc" if frame==120=>h.app.receive_wechat_reminder_from(4343,0x5678),
                _=>{}
            }
            let env=Env{t,clock:"09:41:00".into(),today:"2026-10-31".into(),date:"10月31日 周六".into(),..Default::default()};
            let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(WIN_W,WIN_H))),time:Some(t),
                viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
            let output=h.ctx.run_ui(raw, |ui|{let win=ui.max_rect();h.app.frame(ui,win,&env);});
            raster.update_textures(&output.textures_delta);
            if frame%60==0 {
                raster.buf.fill([0.09,0.11,0.18,1.0]);
                raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
                let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                image::save_buffer(dest.join(format!("{mode}-{:04.1}s.png",t)),&rgba,1280,380,image::ColorType::Rgba8).unwrap();
            }
            raster.free_textures(&output.textures_delta);
        }
    }
    eprintln!("来电预览：{}",dest.display());
}

#[test]
fn repeated_system_changes_merge_without_losing_history(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.frame(vec![]);
    h.app.alert("系统音量","音量 20%",5,false);h.frame(vec![]);
    h.app.alert("系统音量","音量 30%",5,false);h.frame(vec![]);
    assert_eq!(h.app.notice.as_ref().unwrap().body,"音量 30%");assert_eq!(h.app.history.len(),2);assert!(h.app.alerts.is_empty());
}

#[test]
fn switching_to_rest_waits_for_the_start_button(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);h.app.go(1,1.0);h.hover(H::local(260.0,70.0),1.0);
    h.click(H::local(296.0,106.5));
    assert!(h.app.pomo.phase==crate::app::Phase::Rest);
    assert!(!h.app.pomo.running,"切换阶段应等待用户点击开始");
}

#[test]
fn volume_hud_drag_maps_pointer_to_percentage(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.frame(vec![]);
    h.app.alert("系统音量","音量 0%",5,false);
    for _ in 0..60 {h.frame(vec![]);}
    assert!(!h.app.open);
    h.click_notice_badge();
    // 缩短后的系统音量条仍支持点击和拖动。
    let (x0,y)=if h.app.compact_notices(){(WIN_W/2.0+(h.app.current_width()-44.0)/2.0+8.0+crate::app::HUD_TRACK_X,55.0)}else{(WIN_W/2.0-h.app.current_width()/2.0+h.app.pet_space()+crate::app::HUD_TRACK_X,19.0)};
    let press=Pos2::new(x0+52.0,y);
    h.cursor=Some(press);h.frame(vec![egui::Event::PointerMoved(press)]);
    h.frame(vec![egui::Event::PointerButton{pos:press,button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}]);
    let to=Pos2::new(x0+105.0,y);
    h.cursor=Some(to);h.frame(vec![egui::Event::PointerMoved(to)]);
    h.frame(vec![egui::Event::PointerButton{pos:to,button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}]);
    let last=h.cmds.iter().rev().find_map(|c|match c{crate::app::Cmd::SetVolume(v)=>Some(*v),_=>None});
    assert_eq!(last,Some(70));
}

#[test]
fn bluetooth_connection_soon_after_initial_scan_is_not_suppressed(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.frame(vec![]);
    h.t=2.0;
    h.bt=vec![crate::bt::Device{id:"shokz".into(),name:"Shokz".into(),battery:Some(100),kind:crate::bt::DeviceKind::Bone,..Default::default()}];
    h.frame(vec![]);
    assert_eq!(h.app.notice.as_ref().map(|a|a.title.as_str()),Some("蓝牙设备"));
}

#[test]
fn device_icon_keeps_one_texture_across_animation_scales(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let h=H::new();
    // 常驻条拉宽/展开时 Card.s 会连续变化；SVG 图标必须始终用同一张缓存纹理。
    for scale in [0.72_f32,0.83,0.95,1.0] {
        for _ in 0..3 {
            let mut out=h.ctx.run_ui(egui::RawInput::default(),|ui|{
                let mut c=crate::paint::Card::new(ui,Pos2::ZERO,ui.max_rect());
                c.s=scale;
                crate::extras::device_icon(&c,crate::bt::DeviceKind::Phone,20.0,15.0,10.0);
            });
            out.textures_delta.clear();
        }
    }
    let count={
        let manager=h.ctx.tex_manager();
        let textures=manager.read();
        textures.allocated().filter(|(_,meta)|meta.name.contains("smartphone-bold.svg")).count()
    };
    assert_eq!(count,1,"动画缩放不能为同一手机图标反复光栅化新纹理");
}

#[test]
fn hud_expands_smoothly_from_collapsed_width(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    for _ in 0..60 { h.frame(vec![]); }
    let before=h.app.current_width();
    h.app.alert("大写锁定","已开启",5,false);
    h.frame(vec![]);
    assert!(h.app.current_width()-before < 30.0, "提示条不能在第一帧突然跳到目标宽度");
}

#[test]
fn hud_repeated_volume_changes_do_not_restart_entrance(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.frame(vec![]);
    h.app.alert("系统音量","音量 20%",5,false);
    for _ in 0..45 {h.frame(vec![]);}
    let before=h.app.current_width();
    h.app.alert("系统音量","音量 30%",5,false);
    h.frame(vec![]);
    assert!((h.app.current_width()-before).abs()<5.0);
    assert_eq!(h.app.notice.as_ref().unwrap().body,"音量 30%");
}

#[test]
fn hud_shrinks_smoothly_after_expiration(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    for _ in 0..90 {h.frame(vec![]);}let collapsed=h.app.current_width();
    h.app.alert("大写锁定","已开启",5,false);
    for _ in 0..60 {h.frame(vec![]);}
    let before=h.app.current_width();
    h.t+=2.0;
    h.frame(vec![]);
    assert!(h.app.notice.is_none());
    assert!(h.app.current_width()>collapsed+5.0);
    assert!(h.app.current_width()<before);
}

#[test]
fn bluetooth_badge_follows_connect_and_disconnect(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    // 首次扫描已连接的设备，记录但不作为新连接提醒。
    h.bt=vec![crate::bt::Device{id:"buds".into(),name:"Buds".into(),battery:Some(80),kind:crate::bt::DeviceKind::Earbuds,..Default::default()}];h.frame(vec![]);
    assert!(h.app.notice.is_none());
    assert_eq!(h.app.bt_shown.first().map(|d|d.name.as_str()),Some("Buds"));
    // 之后断开、再连上，各弹一条 HUD 通知。
    h.t=20.0;h.bt.clear();h.frame(vec![]);
    assert_eq!(h.app.notice.as_ref().map(|a|a.body.as_str()),Some("Buds · 已断开"));
    assert!(h.app.bt_shown.is_empty());
    h.t=30.0;h.bt=vec![crate::bt::Device{id:"buds".into(),name:"Buds".into(),battery:Some(80),kind:crate::bt::DeviceKind::Earbuds,..Default::default()}];h.frame(vec![]);
    assert_eq!(h.app.notice.as_ref().map(|a|a.body.as_str()),Some("Buds · 电量 80%"));
    // 没有设备时不留残留状态。
    h.t=40.0;h.bt.clear();h.frame(vec![]);
    assert!(h.app.bt_shown.is_empty()&&h.app.notice.as_ref().is_none_or(|a|a.title!="蓝牙设备"||a.body=="Buds · 已断开"));
}

#[cfg(feature = "__upstream_tests_off__")]
#[test]
fn header_grip_has_uniform_fill_at_fractional_dpi() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let bounds=crate::display_layout::Bounds{left:0,top:0,right:1920,bottom:1080};
    let mut h=H::new();
    let ppp=1.75;
    island_drag_header(&mut h,bounds,ppp);
    let grip=h.shapes.iter().find(|s|matches!(&s.shape,egui::Shape::Rect(r)
        if (r.rect.height()-2.6).abs()<0.01 && (r.rect.top()-7.5).abs()<0.01)).expect("拖动短条应可见");
    let egui::Shape::Rect(r)=&grip.shape else {unreachable!()};
    let mut raster=crate::preview_raster::Raster::new((r.rect.right()*ppp).ceil() as usize+1,32);
    raster.draw(&h.ctx.tessellate(vec![grip.clone()],ppp),ppp);
    let row=(r.rect.center().y*ppp).floor() as usize*raster.w;
    let expected=r.fill.r() as f32/255.0;
    for x in (r.rect.left()*ppp+3.0).ceil() as usize..(r.rect.right()*ppp-3.0).floor() as usize {
        assert!((raster.buf[row+x][0]-expected).abs()<0.01,"横条中线像素 {x} 应与填充色一致");
    }
}

#[cfg(feature = "__upstream_tests_off__")]
#[test]
fn frame_control_fluid_left_keeps_gear_and_next_arrow_whole() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.skin=crate::model::Skin::Fluid;
    h.app.settings.dock=crate::model::Dock::Left;
    h.app.settings.island_shape=crate::model::IslandShape::Pill;
    h.app.settings.island_size=105;
    h.app.settings.pet=false;
    h.media=crate::smtc::NowPlaying{title:"测试曲目".into(),artist:"测试歌手".into(),duration:120.0,..Default::default()};
    let check=|h:&H|{
        let mut drawn=[false;2];
        for part in &h.shapes {
            let bounds=part.shape.visual_bounding_rect();
            let x=bounds.center().x-crate::app::PILL_GAP;
            let index=match &part.shape {
                egui::Shape::Path(path) if path.closed && path.points.len()==64 && (x-394.0).abs()<0.5=>0,
                egui::Shape::Circle(circle) if (circle.radius-9.0).abs()<0.5 && (x-398.0).abs()<0.5=>1,
                _=>continue,
            };
            if part.clip_rect.intersect(bounds).is_positive() {
                assert!(part.clip_rect.contains_rect(bounds),"右侧控件 {index} 不能只露出一部分，进度 {}",h.app.progress());
                drawn[index]=true;
            }
        }
        for (id,size) in [("page-settings",28.0),("nav-r",26.0)] {
            for live in [true,false] {
                if let Some(r)=h.ctx.read_response(egui::Id::unique(("card",live,id))).filter(|r|r.interact_rect.is_positive()) {
                    assert!((r.interact_rect.size()-Vec2::splat(size)).length()<0.01,"{id} 不能只有一部分可点击");
                }
            }
        }
        drawn
    };
    for _ in 0..12 {frame_control_draw(&mut h,None,vec![]);}
    let edge=Pos2::new(24.0,crate::side_dock::SIDE_H/2.0);
    for _ in 0..120 {
        frame_control_draw(&mut h,Some(edge),vec![egui::Event::PointerMoved(edge)]);
        check(&h);
    }
    assert!(h.app.open);
    assert_eq!(check(&h),[true,true],"展开后必须完整显示设置和右翻页");
    for id in ["page-settings","nav-r"] {
        assert!(h.ctx.read_response(egui::Id::unique(("card",true,id))).is_some_and(|r|r.interact_rect.is_positive()));
    }
    for _ in 0..96 {
        frame_control_draw(&mut h,None,vec![egui::Event::PointerGone]);
        check(&h);
    }
    assert!(!h.app.open);
    assert_eq!(check(&h),[false,false]);
}

#[test]
fn hud_titles_and_states_share_the_icon_center_without_overlapping() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for (title,body,left,right) in [
        ("网络连接","Wi-Fi · 网络已连接","Wi-Fi","网络已连接"),
        ("网络连接","以太网 · 网络已断开","以太网","网络已断开"),
        ("大写锁定","已开启","大写锁定","已开启"),
        ("键盘输入语言","中文","输入语言","中文"),
        ("电源已连接","当前电量 76%","电源已连接","当前电量 76%"),
        ("已切换电池供电","当前电量 76%","电池供电","当前电量 76%"),
    ] {
        let mut h=H::new();h.frame(vec![]);h.app.alert(title,body,5,false);
        for _ in 0..60{h.frame(vec![]);}
        h.click_notice_badge();
        let find=|needle:&str|h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()==needle=>Some(t.visual_bounding_rect()),_=>None}).unwrap_or_else(||panic!("未显示状态文字：{needle}"));
        let l=find(left);let r=find(right);
        assert!((l.center().y-19.0).abs()<1.0 && (r.center().y-19.0).abs()<1.0,"{title} 应垂直居中");
        assert!(l.right()+8.0<=r.left(),"{title} 的标题和状态应留出间距");
    }
}

#[test]
fn reminder_wheels_select_date_hour_and_minute_without_typing(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let day=chrono::Local::now().date_naive()+chrono::Duration::days(2);let original=format!("{day} 09:00");
    h.app.todos.items=vec![crate::model::TodoItem{text:"准备方案".into(),due:Some(original.clone()),done_on:None,reminded:false,..Default::default()}];
    h.app.open_task_reminder(0);
    for x in [235.0,290.0,346.0] {h.hover(H::local(x,77.0),0.4);h.wheel(-40.0);}
    assert_eq!(h.app.todos.items[0].due,Some(original),"调整时不能提前写入提醒");
    h.picker_click("完成");
    let next=day+chrono::Duration::days(1);
    assert_eq!(h.app.todos.items[0].due,Some(format!("{next} 10:01")));
    assert!(h.app.task_dialog.is_none());
}

#[test]
fn reminder_wheels_support_clicks_and_dragging(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let day=chrono::Local::now().date_naive()+chrono::Duration::days(2);
    h.app.todos.items=vec![crate::model::TodoItem{text:"确认方案".into(),due:Some(format!("{day} 10:30")),done_on:None,reminded:false,..Default::default()}];
    h.app.open_task_reminder(0);h.hover(H::local(300.0,60.0),1.0);
    h.click(H::local(346.0,96.0));h.click(H::local(290.0,58.0));
    let start=H::local(235.0,77.0);h.cursor=Some(start);
    h.frame(vec![egui::Event::PointerMoved(start),egui::Event::PointerButton{pos:start,button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}]);
    for y in [59.0,41.0]{let point=H::local(235.0,y);h.cursor=Some(point);h.frame(vec![egui::Event::PointerMoved(point)]);}
    let end=H::local(235.0,41.0);
    h.frame(vec![egui::Event::PointerButton{pos:end,button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}]);
    h.picker_click("完成");
    assert_eq!(h.app.todos.items[0].due,Some(format!("{} 09:31",day+chrono::Duration::days(2))));
    assert!(h.app.todos.items[0].done_on.is_none());
}

#[test]
fn reminder_wheels_accumulate_small_trackpad_movements(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    let day=chrono::Local::now().date_naive()+chrono::Duration::days(2);
    h.app.todos.items=vec![crate::model::TodoItem{text:"检查进度".into(),due:Some(format!("{day} 10:30")),done_on:None,reminded:false,..Default::default()}];
    h.app.open_task_reminder(0);h.hover(H::local(346.0,77.0),1.0);
    for _ in 0..80{h.wheel(-0.5);}
    h.picker_click("完成");
    assert_eq!(h.app.todos.items[0].due,Some(format!("{day} 10:31")));
    assert_eq!(h.app.page(),4,"操作时间滚轮不能触发翻页");
}

#[test]
fn remove_icons_are_centered_in_their_buttons_at_each_scale(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for scale in [1.0,1.25,1.5,2.0]{
        let mut h=H::new();h.ctx.set_pixels_per_point(scale);
        h.app.todos.items=["第一项","第二项","第三项"].into_iter().map(|text|crate::model::TodoItem{text:text.into(),due:None,done_on:None,reminded:false,..Default::default()}).collect();
        h.app.show_page(4);h.hover(H::local(300.0,60.0),1.0);
        for i in 0..3usize{
            let button=h.ctx.read_response(egui::Id::unique(("card",true,("todo-delete",i)))).unwrap().rect;
            let ink=h.shapes.iter().filter_map(|s|match &s.shape{
                egui::Shape::Text(t) if t.galley.text()=="×" && button.contains(t.visual_bounding_rect().center())=>Some(t.visual_bounding_rect()),
                egui::Shape::LineSegment{points,..} if points.iter().all(|p|button.shrink(2.0).contains(*p)) && (points[0].x-points[1].x).abs()>2.0 && (points[0].y-points[1].y).abs()>2.0=>Some(Rect::from_two_pos(points[0],points[1])),
                _=>None,
            }).fold(Rect::NOTHING,|a,b|a.union(b));
            assert!(ink.is_positive(),"删除按钮应有可见图案");
            // 17px 宽按钮中心落在 .5px，线段像素吸附后固有约 0.5px 偏差。
            assert!(ink.center().distance(button.center())<0.75,"缩放 {scale}：删除图案中心 {:?} 偏离按钮中心 {:?}",ink.center(),button.center());
        }
        let second = h.ctx.read_response(egui::Id::unique(("card", true, ("todo-delete", 1usize)))).unwrap().rect;
        h.click(second.center());
        assert_eq!(h.app.todos.items.iter().map(|t|t.text.as_str()).collect::<Vec<_>>(),["第一项","第三项"]);
        assert!(h.app.todos.items.iter().all(|t|t.done_on.is_none()),"删除入口不能同时勾选其他待办");
    }
}

#[test]
fn hidden_components_do_not_keep_static_pages_animating(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.settings.pet=false;
    h.app.show_page(4);h.hover(H::local(300.0,60.0),2.0);
    assert!(!h.animating);
    let mut moving=crate::anim::Spring::new(0.0,230.0,0.9);moving.target=200.0;
    h.app.shelf_x.insert("hidden.txt".into(),moving);
    h.frame(vec![]);
    assert!(!h.animating,"离开置物页后，未完成的文件动画不能让其他页面持续刷新");
    h.app.shelf_x.clear();h.app.pomo.running=true;
    h.hover(H::local(300.0,60.0),1.5);
    assert!(!h.animating,"待办页没有显示专注动画，计时继续但不应强制连续刷新");
}

#[test]
fn native_app_icon_uses_bounded_resolution(){
    let icon=crate::theme::app_icon();
    assert!(icon.width<=128 && icon.height<=128,"原生窗口图标不需要常驻完整的 1024 像素品牌原图");
    assert_eq!(icon.rgba.len(),(icon.width*icon.height*4)as usize);
    assert!(std::sync::Arc::ptr_eq(&icon,&crate::theme::app_icon()));
}

#[test]
fn page_order_persists_and_controls_navigation() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.page_order=[5,2,0,1,3,4,6,7,8,9,10,11];
    h.app.settings.save();
    let settings=crate::model::Settings::load();
    assert_eq!(settings.page_order,[5,2,0,1,3,4,6,7,8,9,10,11]);
    let restarted=App::new(&h.ctx,Options{fetch_lyrics:false,pet_idle:1e9,..Default::default()});
    assert_eq!(restarted.page(),5);
    for page in [1,3,4,6,7,8,11] {h.app.set_page_visible(page,false);}
    h.hover(Pos2::new(WIN_W/2.0,12.0),1.0);
    for expected in [5,2,0] {
        h.click(H::local(398.0,68.0));
        assert_eq!(h.app.page,expected);
        h.hover(H::local(300.0,60.0),0.7);
    }
    h.click(H::local(21.0,68.0));
    assert_eq!(h.app.page,2);
    h.app.set_page_visible(2,false);
    assert_eq!(h.app.page,5);
    for invalid in ["0,0,1,2,3,4,5,6","8,1,2,3,4,5,6,7","0,1","invalid"] {
        std::fs::write(crate::model::config_dir().join("settings.txt"),format!("page_order={invalid}\n")).unwrap();
        assert_eq!(crate::model::Settings::load().page_order,[0,1,2,3,4,5,6,7,8,9,10,11]);
    }
}

#[test]
fn page_order_drag_applies_on_release_and_saves() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.settings_tab=10;h.app.open_settings();h.ctx.set_embed_viewports(false);
    fn draw(h:&mut H,events:Vec<egui::Event>){
        let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();
        h.t+=0.02;let time=h.t;
        egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
            let id=viewport.ids.this;
            let raw=egui::RawInput{viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(690.0,1000.0))),time:Some(time),events:events.clone(),viewports:std::iter::once((id,egui::ViewportInfo::default())).collect(),..Default::default()};
            *capture.lock().unwrap()=Some(ctx.run_ui(raw, |ui| (viewport.viewport_ui_cb)(ui)));
        });
        let _=h.ctx.run_ui(egui::RawInput::default(), |ui| h.app.settings_ui(ui.ctx(),false));
        let child=output.lock().unwrap().take().unwrap();h.shapes=child.shapes;
    }
    for _ in 0..3 {draw(&mut h,vec![]);}
    let point=|h:&H,label:&str|h.shapes.iter().find_map(|s|match &s.shape {egui::Shape::Text(t) if t.galley.text()==label=>Some(t.visual_bounding_rect().left_center()),_=>None}).unwrap();
    let from=point(&h,"播放控制与同步歌词")+egui::vec2(-18.0,-6.0);
    let to=point(&h,"喝水与久坐提醒");
    let button=|pos,pressed|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
    draw(&mut h,vec![egui::Event::PointerMoved(from),button(from,true)]);
    draw(&mut h,vec![egui::Event::PointerMoved(from+egui::vec2(0.0,10.0))]);
    draw(&mut h,vec![egui::Event::PointerMoved(to)]);
    assert_eq!(h.app.settings.page_order,[0,1,2,3,4,5,6,7,8,9,10,11]);
    draw(&mut h,vec![button(to,false)]);
    assert_eq!(h.app.settings.page_order,[1,2,0,3,4,5,6,7,8,9,10,11]);
    assert_eq!(crate::model::Settings::load().page_order,h.app.settings.page_order);
}

#[test]
fn clock_seconds_formats_and_persists(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();assert!(!h.app.settings.clock_seconds);
    assert_eq!(h.app.settings.clock_text("23:59:58"),"23:59");
    h.app.settings.clock_seconds=true;
    for (input,expected) in [("00:00:00","00:00:00"),("23:59:59","23:59:59"),("13:05","13:05:00"),("invalid","--:--:--")] {
        assert_eq!(h.app.settings.clock_text(input),expected);
    }
    h.app.settings.clock_12h=true;h.app.settings.clock_period=1;
    for (input,expected) in [("00:00:01","上午 12:00:01"),("12:00:00","下午 12:00:00"),("13:05:08","下午 1:05:08")] {
        assert_eq!(h.app.settings.clock_text(input),expected);
    }
    h.app.settings.clock_period=2;
    assert_eq!(h.app.settings.clock_text("23:59:59"),"晚上 11:59:59");
    for enabled in [true,false] {
        h.app.settings.clock_seconds=enabled;h.app.settings.save();
        assert_eq!(crate::model::Settings::load().clock_seconds,enabled);
    }
}

#[test]
fn clock_residency_only_hides_the_collapsed_clock(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for (seconds,twelve,period) in [(false,false,0),(true,false,0),(true,true,2)] {
        let mut h=H::new();h.app.settings.pet=false;h.power=(Some(76),false);h.quota_accounts(2);
        h.app.settings.clock_seconds=seconds;h.app.settings.clock_12h=twelve;h.app.settings.clock_period=period;
        h.app.weather.snapshot=Some(crate::weather::Snapshot{temp:19.0,..Default::default()});
        let digits=if seconds {if twelve{"9:41:00"}else{"09:41:00"}}else{"09:41"};
        let visible=|h:&H|h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()==digits));
        for _ in 0..90{h.frame(vec![]);}assert!(visible(&h));let width=h.app.resident.target.width;
        h.app.settings.show_clock=false;
        for _ in 0..90{h.frame(vec![]);}
        assert!(!visible(&h));assert!(h.app.resident.target.x[crate::bar_layout::CLOCK].is_none());
        assert!(h.app.resident.target.width<width,"关闭时间应收回常驻占位");
        h.hover(Pos2::new(WIN_W/2.0,15.0),1.0);assert!(visible(&h),"展开顶栏仍应显示时间");
        h.cursor=None;for _ in 0..120{h.frame(vec![]);}
        for dock in [crate::model::Dock::Left,crate::model::Dock::Right] {
            h.app.settings.dock=dock;
            for _ in 0..90{side_frame(&mut h,Some(Pos2::new(250.0,580.0)));}
            assert!(!h.app.side_items().contains(&crate::side_dock::SideItem::Clock));
            assert!(!h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t)if t.galley.text()=="41")),"侧边收起态也应隐藏时间");
        }
        h.app.settings.show_clock=true;h.app.settings.dock=crate::model::Dock::Top;
        for _ in 0..90{h.frame(vec![]);}
        assert!(visible(&h));assert_eq!(h.app.resident.target.width,width,"重新开启时间应恢复布局");
    }
}

#[test]
fn clock_seconds_setting_toggles_and_saves(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();h.app.open_settings();h.ctx.set_embed_viewports(false);
    let mut raster=crate::preview_raster::Raster::new(780,1800);
    fn frame(h:&mut H,raster:&mut crate::preview_raster::Raster,events:Vec<egui::Event>){
        h.t+=1.0/60.0;let time=h.t;
        let output=std::sync::Arc::new(Mutex::new(None));let capture=output.clone();
        egui::Context::set_immediate_viewport_renderer(move|ctx,mut viewport|{
            let id=viewport.ids.this;
            *capture.lock().unwrap()=Some(ctx.run_ui(egui::RawInput{time:Some(time),viewport_id:id,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(780.0,1800.0))),events:events.clone(),viewports:std::iter::once((id,egui::ViewportInfo{native_pixels_per_point:Some(1.0),..Default::default()})).collect(),..Default::default()}, |ui| (viewport.viewport_ui_cb)(ui)));
        });
        let root=h.ctx.run_ui(egui::RawInput{time:Some(time),..Default::default()}, |ui| h.app.settings_ui(ui.ctx(),false));let child=output.lock().unwrap().take().unwrap();
        raster.update_textures(&root.textures_delta);raster.update_textures(&child.textures_delta);h.shapes=child.shapes;
    }
    for _ in 0..3{frame(&mut h,&mut raster,vec![]);}
    let label=|h:&H|h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()=="显示秒数"&&s.clip_rect.contains_rect(t.visual_bounding_rect())=>Some(t.visual_bounding_rect()),_=>None});
    assert!(!h.app.settings.clock_seconds);
    for enabled in [true,false] {
        let title=label(&h).expect("常规设置应提供显示秒数开关");
        let toggle=h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Rect(r)if (r.rect.width()-34.0).abs()<0.1&&(r.rect.height()-20.0).abs()<0.1&&(r.rect.top()-title.top()).abs()<18.0=>Some(r.rect.center()),_=>None}).expect("秒数开关应与文字对齐");
        for pressed in [true,false]{frame(&mut h,&mut raster,vec![egui::Event::PointerMoved(toggle),egui::Event::PointerButton{pos:toggle,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()}]);}
        frame(&mut h,&mut raster,vec![]);
        assert_eq!(h.app.settings.clock_seconds,enabled);assert_eq!(crate::model::Settings::load().clock_seconds,enabled);
        if let Some(dest)=std::env::var_os("DAOZAI_CLOCK_PREVIEW_DIR") {
            let dest=std::path::PathBuf::from(dest);std::fs::create_dir_all(&dest).unwrap();
            raster.buf.fill([0.08,0.08,0.09,1.0]);raster.draw(&h.ctx.tessellate(h.shapes.clone(),1.0),1.0);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
            image::save_buffer(dest.join(if enabled{"settings-on.png"}else{"settings-off.png"}),&rgba,780,1800,image::ColorType::Rgba8).unwrap();
        }
    }
}

#[test]
fn clock_12h_formats_boundaries_and_persists() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    assert!(!h.app.settings.clock_12h);
    assert_eq!(h.app.settings.clock_text("23:59:00"),"23:59");
    assert_eq!(h.app.settings.clock_period,0);
    h.app.settings.clock_12h=true;
    assert_eq!(h.app.settings.clock_text("00:00"),"12:00");
    assert_eq!(h.app.settings.clock_text("23:59"),"11:59");
    h.app.settings.clock_period=1;
    for (input,expected) in [("00:00:00","上午 12:00"),("11:59:00","上午 11:59"),("12:00:00","下午 12:00"),("13:05:00","下午 1:05"),("23:59:00","下午 11:59")] {
        assert_eq!(h.app.settings.clock_text(input),expected);
    }
    assert_eq!(h.app.settings.clock_text("13:05"),"下午 1:05");
    h.app.settings.save();
    assert!(crate::model::Settings::load().clock_12h);
    h.app.settings.pet=false;
    h.quota_accounts(5);
    for _ in 0..90 { h.frame(vec![]); }
    let text_rect=|label:&str|h.shapes.iter().find_map(|s|match &s.shape {
        egui::Shape::Text(t) if t.galley.text()==label=>Some(t.visual_bounding_rect()),_=>None,
    }).unwrap();
    assert!(h.app.resident.current().x[crate::bar_layout::quota_slot(4)].unwrap()+WIN_W/2.0+13.5<text_rect("上午").left());
    h.hover(H::local(200.0,40.0),1.0);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="9:41")));
    h.app.settings.clock_period=0;
    h.app.settings.clock_12h=false;
    h.app.settings.save();
    assert!(!crate::model::Settings::load().clock_12h);
    h.frame(vec![]);
    assert!(h.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="09:41")));
}

#[test]
fn clock_period_boundaries_and_both_formats() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    for twelve in [false,true] {
        h.app.settings.clock_12h=twelve;
        h.app.settings.clock_period=2;
        for (time,label) in [("00:00","凌晨"),("05:59","凌晨"),("06:00","上午"),("10:59","上午"),("11:00","中午"),("12:59","中午"),("13:00","下午"),("16:59","下午"),("17:00","傍晚"),("18:59","傍晚"),("19:00","晚上"),("23:59","晚上")] {
            assert!(h.app.settings.clock_text(time).starts_with(&format!("{label} ")));
        }
        assert_eq!(h.app.settings.clock_text("19:30"),if twelve {"晚上 7:30"}else{"晚上 19:30"});
        for mode in 0..=2 {
            h.app.settings.clock_period=mode;
            h.app.settings.save();
            let loaded=crate::model::Settings::load();
            assert_eq!(loaded.clock_period,mode);
            assert_eq!(loaded.clock_12h,twelve);
        }
    }
}

#[test]
fn clock_period_visually_centers_with_digits() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let h=H::new();
    let mut raster=crate::preview_raster::Raster::new(420,230);
    for scale in [1.0,1.25,1.5,2.0] {
        let output=h.ctx.run_ui(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(420.0,230.0))),..Default::default()}, |ui|{
            egui::CentralPanel::default().show(ui,|ui|{
                let mut c=crate::paint::Card::new(ui,Pos2::ZERO,ui.max_rect());c.s=scale;
                for (i,period) in ["凌晨","上午","中午","下午","傍晚","晚上"].iter().enumerate() {
                    for (j,size) in [12.5,15.5].iter().enumerate() {
                        crate::paint::clock(&c,10.0+j as f32*100.0,18.0+i as f32*18.0,&format!("{period} 12:59"),*size);
                    }
                }
            });
        });
        let texts:Vec<_>=output.shapes.iter().filter_map(|s|match &s.shape{egui::Shape::Text(t)=>Some(t),_=>None}).collect();
        for pair in texts.chunks_exact(2) {
            assert!((pair[0].visual_bounding_rect().center().y-pair[1].visual_bounding_rect().center().y).abs()<0.1,"时段文字与数字应按可见字形垂直居中，缩放 {scale}");
        }
        raster.update_textures(&output.textures_delta);
        if scale==2.0 {
            if let Some(dest)=std::env::var_os("DAOZAI_CLOCK_ALIGNMENT_PREVIEW") {
                raster.buf.fill([0.0,0.0,0.0,1.0]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);
                let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                image::save_buffer(dest,&rgba,420,230,image::ColorType::Rgba8).unwrap();
            }
        }
    }
}

#[test]
fn avoidance_picker_add_remove_and_save() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.ctx.set_visuals(egui::Visuals::dark());
    assert!(h.app.settings.avoid_browsers);
    assert!(h.app.settings.avoid_apps.is_empty());
    h.app.settings.browser_minimal=true;
    h.app.avoidance.entries=vec![
        crate::avoidance::Candidate{path:r"D:\Quark\quark.exe".into(),name:"夸克浏览器".into(),title:"新标签页".into(),browser:true},
        crate::avoidance::Candidate{path:r"C:\Windows\System32\notepad.exe".into(),name:"记事本".into(),title:"未命名 - 记事本".into(),browser:false},
    ];
    fn draw(h:&mut H,events:Vec<egui::Event>)->egui::FullOutput {
        h.t+=1.0/60.0;
        h.ctx.run_ui(egui::RawInput{time:Some(h.t),screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(600.0,560.0))),events,..Default::default()}, |ui|{
            egui::CentralPanel::default().show(ui,|ui|{
                ui.heading("常规");
                h.app.avoidance.settings(ui,&mut h.app.settings);
            });
            h.app.avoidance.dialog(ui.ctx(),&mut h.app.settings);
        })
    }
    fn click(h:&mut H,point:Pos2){
        let mut down=draw(h,vec![egui::Event::PointerMoved(point),egui::Event::PointerButton{pos:point,button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}]);
        down.textures_delta.clear();
        let mut up=draw(h,vec![egui::Event::PointerMoved(point),egui::Event::PointerButton{pos:point,button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}]);
        up.textures_delta.clear();
    }
    fn point(out:&egui::FullOutput,label:&str)->Pos2 {
        out.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text()==label=>Some(t.visual_bounding_rect().center()),_=>None}).unwrap_or_else(||panic!("未找到 {label}"))
    }
    h.app.avoidance.open=true;
    let mut raster=crate::preview_raster::Raster::new(600,560);
    let mut out=draw(&mut h,vec![]);raster.update_textures(&out.textures_delta);out.textures_delta.clear();
    for _ in 0..40 {std::thread::sleep(std::time::Duration::from_millis(10));out=draw(&mut h,vec![]);raster.update_textures(&out.textures_delta);out.textures_delta.clear();}
    assert!(out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="浏览器规则已覆盖")));
    if let Some(dest)=std::env::var_os("DAOZAI_AVOID_PREVIEW_DIR") {
        std::fs::create_dir_all(&dest).unwrap();raster.buf.fill([0.0,0.0,0.0,1.0]);
        raster.draw(&h.ctx.tessellate(out.shapes.clone(),out.pixels_per_point),out.pixels_per_point);
        let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);image::save_buffer(std::path::Path::new(&dest).join("添加应用.png"),&rgba,600,560,image::ColorType::Rgba8).unwrap();
    }
    click(&mut h,point(&out,"记事本"));
    let mut out=draw(&mut h,vec![]);
    click(&mut h,point(&out,"添加"));
    out.textures_delta.clear();
    assert!(!h.app.avoidance.open);
    assert_eq!(h.app.settings.avoid_apps.len(),1);
    h.app.settings.avoid_browsers=false;h.app.settings.save();
    let loaded=crate::model::Settings::load();
    assert!(!loaded.avoid_browsers);assert!(loaded.browser_minimal);
    assert_eq!(loaded.avoid_apps,h.app.settings.avoid_apps);
    let mut out=draw(&mut h,vec![]);raster.update_textures(&out.textures_delta);out.textures_delta.clear();
    for _ in 0..40{std::thread::sleep(std::time::Duration::from_millis(20));out=draw(&mut h,vec![]);raster.update_textures(&out.textures_delta);out.textures_delta.clear();}
    assert!(!out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="记事本")),"图标区不应常驻显示应用名称");
    if let Some(dest)=std::env::var_os("DAOZAI_AVOID_PREVIEW_DIR") {
        raster.buf.fill([0.0,0.0,0.0,1.0]);raster.draw(&h.ctx.tessellate(out.shapes.clone(),out.pixels_per_point),out.pixels_per_point);
        let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);image::save_buffer(std::path::Path::new(&dest).join("图标区域.png"),&rgba,600,560,image::ColorType::Rgba8).unwrap();
    }
    click(&mut h,point(&out,"×"));assert!(h.app.settings.avoid_apps.is_empty());
    h.app.settings.save();assert!(crate::model::Settings::load().avoid_apps.is_empty());
}

#[test]
fn six_minutes_without_interaction_do_not_restart_static_animation_or_grow_textures(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.settings.pet=false;h.app.water.remind=false;
    for _ in 0..120{h.frame(vec![]);}
    let textures=h.ctx.tex_manager().read().num_allocated();
    for second in 3..=363 {
        h.t=second as f64;h.system_idle=Some(second as f64);h.frame(vec![]);
        assert!(!h.animating,"空闲到第 {second} 秒不应重新进入连续动画");
        assert_eq!(h.ctx.tex_manager().read().num_allocated(),textures,"空闲纹理数不能持续增长");
    }
}

#[test]
fn avoidance_icon_area_stays_one_row_and_scrolls() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.ctx.set_visuals(egui::Visuals::dark());h.app.settings.browser_minimal=true;
    fn draw(h:&mut H,events:Vec<egui::Event>)->egui::FullOutput {
        h.t+=1.0/60.0;
        h.ctx.run_ui(egui::RawInput{time:Some(h.t),screen_rect:Some(Rect::from_min_size(Pos2::ZERO,egui::vec2(420.0,560.0))),events,..Default::default()}, |ui|{
            egui::CentralPanel::default().show(ui,|ui|{h.app.avoidance.settings(ui,&mut h.app.settings);});
        })
    }
    fn text(out:&egui::FullOutput,label:&str)->Rect {
        out.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t) if t.galley.text()==label=>Some(t.visual_bounding_rect()),_=>None}).unwrap()
    }
    let footer="切到插件浮窗时，宿主窗口仍遮住岛就会继续避让。";
    h.app.settings.avoid_apps=vec![("D:/sample/A.exe".into(),"A应用".into())];
    draw(&mut h,vec![]);let one=draw(&mut h,vec![]);let baseline=text(&one,footer).top();
    let cross=text(&one,"×").center();
    assert!(one.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Circle(c) if c.radius<=7.1 && c.center.distance(cross)<3.0)),"移除角标应为小圆点，不能被按钮最小尺寸撑大");
    h.app.settings.avoid_apps=(0..30).map(|i|(format!("D:/sample/{i}.exe"),format!("{}应用",char::from_u32(65+i).unwrap()))).collect();
    draw(&mut h,vec![]);let many=draw(&mut h,vec![]);
    assert!((text(&many,footer).top()-baseline).abs()<1.0,"应用增多时始终保持单行高度");
    let first=text(&many,"A");let pointer=first.center();
    draw(&mut h,vec![egui::Event::PointerMoved(pointer),egui::Event::MouseWheel{unit:egui::MouseWheelUnit::Point,delta:egui::vec2(0.0,-150.0),phase:egui::TouchPhase::Move,modifiers:Default::default(),source:egui::MouseWheelSource::Unknown}]);
    let mut scrolled=draw(&mut h,vec![]);for _ in 0..30{scrolled=draw(&mut h,vec![]);}
    assert!((text(&scrolled,footer).top()-text(&many,footer).top()).abs()<1.0,"滚动图标不能移动区域下方内容");
    assert!(scrolled.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="A" && t.visual_bounding_rect().left()<first.left()-10.0)) || !scrolled.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="A")),"应能滚动查看后续应用");
}

#[test]
#[ignore = "按需导出 DeepSeek 余额界面"]
fn deepseek_balance_gallery(){
    use crate::quota::{Provider,Event};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_DEEPSEEK_PREVIEW_DIR").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    for skin in [crate::model::Skin::Classic,crate::model::Skin::Cream,crate::model::Skin::GlassLight,crate::model::Skin::GlassDark]{
    for (name,amount,stale,count) in [("normal","4.18",false,2),("large","12800.00",false,2),("overflow","128000.00",false,5),("stale","12800.00",true,2),("loading","4.18",false,2),("error","4.18",false,2)] {for open in [false,true]{
        let mut h=H::new();h.app.settings.pet=false;h.app.settings.skin=skin;h.app.settings.show_battery=true;h.quota_accounts(count);
        h.app.quota.config.accounts[1].provider=Provider::Claude;h.app.quota.config.accounts[1].alias="Claude".into();h.app.quota.config.accounts[0].alias="Codex".into();
        let id=h.app.quota.config.connect_deepseek("preview".into(),"DeepSeek".into());
        let snapshot=crate::quota::parse(Provider::DeepSeek,&serde_json::json!({"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":amount,"topped_up_balance":amount,"granted_balance":"0.00"}]})).unwrap();
        h.app.quota_event(Event{id:id.clone(),result:Ok(snapshot)});if stale{h.app.quota_event(Event{id:id.clone(),result:Err("无法连接".into())});}
        if name=="loading"{h.app.quota.rows.remove(&id);h.app.quota.busy.insert(id.clone());}
        if name=="error"{h.app.quota.rows.remove(&id);h.app.quota_event(Event{id,result:Err("暂时无法查询余额，请稍后重试".into())});}
        if open{h.app.show_page(6);}
        let mut raster=crate::preview_raster::Raster::new(1280,380);
        for frame in 0..90{
            let t=frame as f64/60.0;let env=Env{t,clock:"09:41:00".into(),battery:Some(80),charging:true,cursor:if open{Some(Pos2::new(320.0,60.0))}else{None},..Default::default()};
            let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(640.0,190.0))),time:Some(t),viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
            let output=h.ctx.run_ui(raw, |ui|{h.app.frame(ui,ui.max_rect(),&env);});
            raster.update_textures(&output.textures_delta);
            if frame==89{
                raster.buf.fill([0.09,0.11,0.18,1.0]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                image::save_buffer(dest.join(format!("{}-{name}-{}.png",skin.key(),if open{"open"}else{"closed"})),&rgba,1280,380,image::ColorType::Rgba8).unwrap();
            }
            raster.free_textures(&output.textures_delta);
        }
    }}}
}

#[test]
#[ignore = "按需导出 DeepSeek 连接状态提示"]
fn deepseek_connection_preview(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.app.quota.provider=crate::quota::Provider::DeepSeek;h.app.quota.note="DeepSeek 已连接".into();
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_DEEPSEEK_PREVIEW_DIR").expect("需指定预览目录"));
    let mut raster=crate::preview_raster::Raster::new(1200,1400);
    for frame in 0..8{
        let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(600.0,700.0))),time:Some(frame as f64/60.0),viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
        let output=h.ctx.run_ui(raw, |ui|{egui::CentralPanel::default().show(ui,|ui|{h.app.quota_settings(ui);});});raster.update_textures(&output.textures_delta);
        if frame==7{raster.buf.fill([0.1,0.1,0.1,1.0]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);image::save_buffer(dest.join("connection-status.png"),&rgba,1200,1400,image::ColorType::Rgba8).unwrap();}
        raster.free_textures(&output.textures_delta);
    }
}

#[test]
#[ignore="按需导出每周待办与剪贴板的实际画面"]
fn feature_gallery(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_FEATURE_PREVIEW_DIR").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    let today="2026-11-04";// 周三
    let todos=||{
        let mut a=crate::model::TodoItem::new("写周报");a.repeat=0b001_0000;
        let mut b=crate::model::TodoItem::new("站会");b.repeat=crate::model::REPEAT_WORKDAYS;b.due=Some("2026-11-04 09:30".into());b.done_on=Some("2026-11-04".into());
        let mut c=crate::model::TodoItem::new("健身");c.repeat=0b000_0101;
        let d=crate::model::TodoItem::new("回复设计评审意见");
        vec![a,b,c,d]
    };
    let mut h=H::new();let mut r=feature_raster();h.app.todos.items=todos();h.app.show_page(4);
    shoot_feature(&mut h,&mut r,&dest,"todo-page",90,Some(H::local(120.0,60.0)),today);
    let mut h=H::new();let mut r=feature_raster();h.app.todos.items=todos();h.app.show_page(4);
    shoot_feature(&mut h,&mut r,&dest,"todo-editor-0",30,Some(H::local(120.0,60.0)),today);
    h.app.open_task_dialog(2);
    shoot_feature(&mut h,&mut r,&dest,"todo-editor",60,Some(H::local(120.0,60.0)),today);
    let mut h=H::new();let mut r=feature_raster();h.app.todos.items=todos();h.app.show_page(4);
    shoot_feature(&mut h,&mut r,&dest,"todo-picker-0",30,Some(H::local(120.0,60.0)),today);
    h.app.open_task_reminder(3);
    shoot_feature(&mut h,&mut r,&dest,"todo-picker",60,Some(H::local(120.0,60.0)),today);
    // 剪贴板
    let mut h=H::new();let mut r=feature_raster();h.app.show_page(3);h.app.shelf_tab=1;
    shoot_feature(&mut h,&mut r,&dest,"clip-empty",60,Some(H::local(120.0,60.0)),today);
    {let mut hist=h.app.clipboard.lock();hist.items.clear();
        for (i,t) in ["https://github.com/Renly1994/xiaotang-daozai/releases","会议纪要：\n1. 周三前确认岛仔竖版方案\n2. 剪贴板记录上线","13800138000","SELECT * FROM todo WHERE repeat > 0 ORDER BY due;","验证码 482913"].iter().enumerate(){hist.push(t,&format!("09:{:02}",30+i));}
        hist.items[3].pinned=true;}
    shoot_feature(&mut h,&mut r,&dest,"clip-list",30,Some(H::local(200.0,66.0)),today);
    h.app.shelf_tab=0;
    let file=std::env::temp_dir().join("岛仔周报.docx");std::fs::write(&file,b"x").unwrap();h.app.shelf.items=vec![file];
    shoot_feature(&mut h,&mut r,&dest,"shelf-files",30,Some(H::local(120.0,60.0)),today);
    h.app.confirm_clear=Some(h.app.t);
    shoot_feature(&mut h,&mut r,&dest,"shelf-confirm",5,Some(H::local(120.0,60.0)),today);
    h.app.settings.clipboard_history=false;h.app.shelf_tab=1;
    shoot_feature(&mut h,&mut r,&dest,"clip-off",30,Some(H::local(120.0,60.0)),today);
}

#[test]
fn workbuddy_and_deepseek_balances_stay_ordered_and_clickable(){
    use crate::quota::{Provider,Event};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();h.quota_accounts(5);h.app.settings.pet=false;
    let wb=h.app.quota.config.connect_workbuddy("fixture".into(),"WorkBuddy".into());
    let ds=h.app.quota.config.connect_deepseek("fixture".into(),"DeepSeek".into());
    h.app.quota_event(Event{id:wb.clone(),result:crate::quota::parse(Provider::WorkBuddy,&serde_json::json!({"code":0,"data":{"Packages":[{"CycleRemainCapacity":"28560"}]}}))});
    h.app.quota_event(Event{id:ds.clone(),result:crate::quota::parse(Provider::DeepSeek,&serde_json::json!({"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"4.18","granted_balance":"0","topped_up_balance":"4.18"}]}))});
    for _ in 0..90{h.frame(vec![]);}
    let rect=|label:&str|h.shapes.iter().find_map(|s|match &s.shape{egui::Shape::Text(t)if t.galley.text()==label=>Some(t.visual_bounding_rect()),_=>None}).expect("两个余额应同时显示");
    let credits=rect("2.85万");let balance=rect("¥4.1");assert!(credits.right()+20.0<balance.left());
    assert_eq!(h.app.quota_bar_indices().iter().skip(5).map(|i|h.app.quota.config.accounts[*i].provider).collect::<Vec<_>>(),vec![Provider::WorkBuddy,Provider::DeepSeek]);
    h.click(credits.center());assert_eq!(h.app.quota.config.selected,wb);assert_eq!(h.app.page(),6);
}

#[test]
#[ignore = "按需导出 WorkBuddy 与 DeepSeek 并排界面"]
fn workbuddy_balance_gallery(){
    use crate::quota::{Provider,Event};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_DEEPSEEK_PREVIEW_DIR").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    for skin in [crate::model::Skin::Classic,crate::model::Skin::Cream,crate::model::Skin::GlassLight,crate::model::Skin::GlassDark]{
    for (name,amount,stale,count) in [("workbuddy","4.18",false,3)] {for open in [false,true]{
        let mut h=H::new();h.app.settings.pet=false;h.app.settings.skin=skin;h.app.settings.show_battery=true;h.quota_accounts(count);
        h.app.quota.config.accounts[1].provider=Provider::Claude;h.app.quota.config.accounts[1].alias="Claude".into();h.app.quota.config.accounts[0].alias="Codex".into();
        let id=h.app.quota.config.connect_deepseek("preview".into(),"DeepSeek".into());
        let snapshot=crate::quota::parse(Provider::DeepSeek,&serde_json::json!({"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":amount,"topped_up_balance":amount,"granted_balance":"0.00"}]})).unwrap();
        h.app.quota_event(Event{id:id.clone(),result:Ok(snapshot)});if stale{h.app.quota_event(Event{id:id.clone(),result:Err("无法连接".into())});}
        if name=="loading"{h.app.quota.rows.remove(&id);h.app.quota.busy.insert(id.clone());}
        if name=="error"{h.app.quota.rows.remove(&id);h.app.quota_event(Event{id,result:Err("暂时无法查询余额，请稍后重试".into())});}
        let wb=h.app.quota.config.connect_workbuddy("preview".into(),"WorkBuddy".into());
        h.app.quota_event(Event{id:wb,result:crate::quota::parse(Provider::WorkBuddy,&serde_json::json!({"code":0,"data":{"Packages":[{"CycleRemainCapacity":"2000"}],"CreditGroups":[{"Kind":"plan_base","CycleRemainCapacity":"500"},{"Kind":"benefit","CycleRemainCapacity":"1500"}]}}))});
        if open{h.app.show_page(6);}
        let mut raster=crate::preview_raster::Raster::new(1280,380);
        for frame in 0..90{
            let t=frame as f64/60.0;let env=Env{t,clock:"09:41:00".into(),battery:Some(80),charging:true,cursor:if open{Some(Pos2::new(320.0,60.0))}else{None},..Default::default()};
            let raw=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(640.0,190.0))),time:Some(t),viewports:std::iter::once((egui::ViewportId::ROOT,egui::ViewportInfo{native_pixels_per_point:Some(2.0),..Default::default()})).collect(),..Default::default()};
            let output=h.ctx.run_ui(raw, |ui|{h.app.frame(ui,ui.max_rect(),&env);});
            raster.update_textures(&output.textures_delta);
            if frame==89{
                raster.buf.fill([0.09,0.11,0.18,1.0]);raster.draw(&h.ctx.tessellate(output.shapes,output.pixels_per_point),output.pixels_per_point);let mut rgba=Vec::new();raster.to_rgba8(&mut rgba);
                image::save_buffer(dest.join(format!("{}-{name}-{}.png",skin.key(),if open{"open"}else{"closed"})),&rgba,1280,380,image::ColorType::Rgba8).unwrap();
            }
            raster.free_textures(&output.textures_delta);
        }
    }}}
}

#[test]
fn messenger_capsule_grows_during_opening(){
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.wechat_notifications=true;
    h.app.receive_wechat_reminder();
    h.app.alerts.clear();
    h.app.notice=None;
    for opening in [true,false,true,false] {
        h.cursor=opening.then_some(Pos2::new(WIN_W/2.0,12.0));
        let mut sampled=false;
        for _ in 0..90 {
            h.frame(vec![]);
            let appear=h.app.messenger_appear();
            if (0.02..0.95).contains(&appear) {
                let button=h.ctx.read_response(egui::Id::unique(("card",true,"微信".to_string()))).unwrap();
                sampled|=(1.0..crate::app::UNREAD_W-1.0).contains(&button.rect.width());
            }
        }
        assert!(sampled && h.app.open==opening,"每次展开与收回都应经过中间尺寸");
    }
}

#[test]
#[ignore="按需导出微信 / QQ 未读胶囊的实际画面"]
fn unread_gallery(){
    use crate::app::Messenger;
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let dest=std::path::PathBuf::from(std::env::var_os("DAOZAI_FEATURE_PREVIEW_DIR").expect("需指定预览目录"));std::fs::create_dir_all(&dest).unwrap();
    let fill=|h:&mut H,n:usize|{
        h.app.settings.wechat_notifications=true;h.app.settings.read_notifications=true;h.app.settings.pet=false;
        let all=[(Messenger::Wechat,101),(Messenger::Qq,0),(Messenger::Wechat,202),(Messenger::Wechat,303),(Messenger::Qq,0)];
        for (source,pid) in all.into_iter().take(n){
            if source==Messenger::Wechat {h.app.receive_wechat_reminder_from(pid,0);} else {h.app.receive_notification("QQ".into(),"QQ".into(),"测试".into());}
        }
        h.app.alerts.clear();h.app.notice=None;h.app.bell.until=0.0;
    };
    for dock in [crate::model::Dock::Top,crate::model::Dock::Left,crate::model::Dock::Right]{
        let key=dock.key();
        for n in [1,2,3,4]{
            let mut h=H::new();h.app.settings.dock=dock;fill(&mut h,n);
            let side=dock.is_side();
            let (w,hgt)=if side {(crate::side_dock::SIDE_W,crate::side_dock::SIDE_H)} else {(crate::app::CANVAS_W,WIN_H)};
            let mut r=if side {feature_raster_sized(w,hgt)} else {feature_raster()};
            let away=Some(Pos2::new(if side {w/2.0} else {WIN_W/2.0},hgt-6.0));
            let near=if dock==crate::model::Dock::Left {Pos2::new(8.0,hgt/2.0)} else if dock==crate::model::Dock::Right {Pos2::new(w-8.0,hgt/2.0)} else {Pos2::new(WIN_W/2.0,12.0)};
            if n!=3 {shoot_unread(&mut h,&mut r,&dest,&format!("unread-{key}-{n}-collapsed"),60,away);}
            shoot_unread(&mut h,&mut r,&dest,&format!("unread-{key}-{n}-open"),80,Some(near));
        }
        // 微信多开：两个微信账号；两个微信账号 + QQ。
        for (tag,qq) in [("multi2",false),("multi3",true)]{
            let mut h=H::new();h.app.settings.dock=dock;fill(&mut h,0);
            h.app.receive_wechat_reminder_from(101,0);h.app.receive_wechat_reminder_from(202,0);
            if qq {h.app.receive_notification("QQ".into(),"QQ".into(),"测试".into());}
            h.app.alerts.clear();h.app.notice=None;h.app.bell.until=0.0;
            let side=dock.is_side();
            let (w,hgt)=if side {(crate::side_dock::SIDE_W,crate::side_dock::SIDE_H)} else {(crate::app::CANVAS_W,WIN_H)};
            let mut r=if side {feature_raster_sized(w,hgt)} else {feature_raster()};
            let away=Some(Pos2::new(if side {w/2.0} else {WIN_W/2.0},hgt-6.0));
            let near=if dock==crate::model::Dock::Left {Pos2::new(8.0,hgt/2.0)} else if dock==crate::model::Dock::Right {Pos2::new(w-8.0,hgt/2.0)} else {Pos2::new(WIN_W/2.0,12.0)};
            shoot_unread(&mut h,&mut r,&dest,&format!("unread-{key}-{tag}-collapsed"),60,away);
            shoot_unread(&mut h,&mut r,&dest,&format!("unread-{key}-{tag}-open"),80,Some(near));
        }
    }
}

#[test]
fn wheel_short_lists_turn_pages(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    for count in [0,1,5]{
        h.app.shelf.items=(0..count).map(|i|std::path::PathBuf::from(format!("scroll-test-{i}.txt"))).collect();
        for (delta,page) in [(-40.0,4),(40.0,2)]{
            h.app.show_page(3);h.hover(H::local(300.0,60.0),0.5);h.wheel(delta);
            assert_eq!(h.app.page,page,"置物架未溢出应翻页，条数 {count}");
        }
    }
    for count in [0,1,3]{
        h.app.todos.items=(0..count).map(|i|crate::model::TodoItem{text:format!("任务 {i}"),..Default::default()}).collect();
        for (delta,page) in [(-40.0,5),(40.0,3)]{
            h.app.show_page(4);h.hover(H::local(300.0,60.0),0.5);h.wheel(delta);
            assert_eq!(h.app.page,page,"待办未溢出应翻页，条数 {count}");
        }
    }
    for count in [0,1,crate::pages::CLIP_ROWS]{
        h.app.clipboard.lock().items.clear();
        for i in 0..count{h.app.clipboard.lock().push(&i.to_string(),"09:00");}
        for (delta,page) in [(-40.0,4),(40.0,2)]{
            h.app.show_page(3);h.app.shelf_tab=1;h.hover(H::local(300.0,60.0),0.5);h.wheel(delta);
            assert_eq!(h.app.page,page,"剪贴板未溢出应翻页，条数 {count}");
        }
    }
    let day=chrono::NaiveDate::from_ymd_opt(2026,10,28).unwrap();
    let start=day.and_hms_opt(10,0,0).unwrap().and_local_timezone(chrono::Local).earliest().unwrap().timestamp();
    h.app.calendar.view.day=day;h.app.calendar.view.month=crate::calendar::month_start(day);h.app.calendar.view.loaded=Some(h.app.calendar.view.month);
    for (count,ended,all_day) in [(0,false,false),(1,false,false),(5,false,false),(8,true,false),(4,false,true)]{
        h.app.calendar.view.events=(0..count).map(|i|crate::mail::Meeting{all_day,title:format!("日程 {i}"),start:if ended{start-7200}else{start+i*60},end:Some(if ended{start-3600}else{start+3600}),at:String::new(),uid:format!("wheel-{i}")}).collect();
        for (delta,page) in [(-40.0,8),(40.0,6)]{
            h.app.show_page(7);h.hover(H::local(300.0,160.0),0.5);h.wheel(delta);
            assert_eq!(h.app.page,page,"日历可见列表未溢出应翻页，条数 {count}");
        }
    }
    h.app.calendar.view.events=(0..6).map(|i|crate::mail::Meeting{all_day:false,title:format!("日程 {i}"),start:start+i*60,end:Some(start+3600),at:String::new(),uid:format!("wheel-long-{i}")}).collect();
    h.app.show_page(7);
    for (delta,first) in [(40.0,0),(-40.0,1),(-40.0,1),(40.0,0),(40.0,0)]{
        h.hover(H::local(300.0,160.0),0.5);h.wheel(delta);
        assert_eq!(h.app.page,7,"日历溢出后边界也应留在本页");assert_eq!(h.app.calendar.view.first,first);
    }
}

#[test]
fn local_reader_moves_and_restores_after_switching_the_main_list() {
    use crate::mail_manage::{Action,Folder};
    let _guard=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=managed_mail_fixture();h.app.settings.mail_sync_operations=false;
    let item=h.app.mail.recent[0].clone();
    for folder in [Folder::Inbox,Folder::Trash]{
        h.app.mail_open_reader(&item);h.app.mail_toggle_trash();
        assert!(h.app.mail_reader_ready(&item,folder));
        h.app.mail_manage_request(Some(&item.account),folder,Action::Move{uid:item.uid});
        assert!(h.app.mail_rows().iter().any(|m|m.uid==item.uid));
    }
    h.app.mail_manage_request(Some(&item.account),Folder::Trash,Action::Move{uid:item.uid});
    assert!(h.app.mail.manage.message.contains("刷新"));
}

#[test]
fn closed_modules_stop_their_reminders_and_timers(){
    use crate::app::{FOCUS_PAGE,TODO_PAGE,WATER_PAGE};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    for open in [true,false] {
        let mut h=H::new();h.frame(vec![]);
        h.app.pomo.running=true;h.app.pomo.remaining=0.5;
        for page in [FOCUS_PAGE,TODO_PAGE,WATER_PAGE] {h.app.set_page_visible(page,open);}
        h.app.water.remind=true;h.app.water.drunk_ml=0;h.app.last_reminder=h.t-1e6;
        h.app.todos.items.push(crate::model::TodoItem{text:"交周报".into(),due:Some("2026-10-28 09:40".into()),..Default::default()});
        if !open {assert!(!h.app.pomo.running,"关闭专注模块时立即停止计时");h.app.pomo.running=true;}
        for _ in 0..60 {h.frame(vec![]);}
        assert_eq!(raised(&h,"喝水时间到了"),open,"饮水模块开启={open}");
        assert_eq!(raised(&h,"待办到时间了"),open,"待办模块开启={open}");
        assert_eq!(raised(&h,"专注计时"),open,"专注模块开启={open}");
        if !open {assert!(!h.app.pomo.running && h.app.todos.items[0].due.is_some() && !h.app.todos.items[0].reminded,"关闭期间不消耗提醒，重新开启后仍会提醒");}
    }
}

#[test]
fn background_services_follow_the_module_switch(){
    use crate::app::{MAIL_PAGE,QUOTA_PAGE,SHELF_PAGE};
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());let mut h=H::new();
    h.app.settings.mail_enabled=true;h.app.settings.clipboard_history=true;h.app.quota.config.enabled=true;
    assert!(h.app.mail_active() && h.app.clipboard_active() && h.app.quota_active());
    for page in [MAIL_PAGE,QUOTA_PAGE,SHELF_PAGE] {h.app.set_page_visible(page,false);}
    assert!(!h.app.mail_active() && !h.app.clipboard_active() && !h.app.quota_active(),"页面开关就是模块总开关");
    h.frame(vec![]);
    assert!(!h.app.clipboard.is_enabled(),"置物架关闭后不再记录剪贴板");
    for page in [MAIL_PAGE,QUOTA_PAGE,SHELF_PAGE] {h.app.set_page_visible(page,true);}
    h.app.settings.mail_enabled=false;h.app.settings.clipboard_history=false;h.app.quota.config.enabled=false;
    assert!(!h.app.mail_active() && !h.app.clipboard_active() && !h.app.quota_active(),"模块内的开关仍然有效");
}

#[test]
fn liquid_tuning_preview_form_switches_collapsed_and_expanded(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.skin=crate::model::Skin::Liquid;
    h.app.settings_open=true;
    h.app.settings_tab=crate::extras::SETTINGS_TAB_APPEARANCE;
    h.app.liquid_cfg_open=true;
    // 默认展开态：和原来一致，强制展开到位。
    for _ in 0..40 {h.frame(vec![]);}
    assert!(h.app.open && h.app.progress()>0.98,"默认预览形态应为展开态");

    // 切到收起态：即使弹窗仍开着、鼠标不在岛上，也必须收回胶囊。
    h.app.liquid_preview_collapsed=true;
    for _ in 0..80 {h.frame(vec![]);}
    assert!(!h.app.open,"收起态预览时岛仔应收成胶囊");
    assert!(h.app.progress()<0.02,"收起要走到位才能看清收起态玻璃");

    // 切回展开态：再次强制展开。
    h.app.liquid_preview_collapsed=false;
    for _ in 0..40 {h.frame(vec![]);}
    assert!(h.app.open && h.app.progress()>0.98,"切回展开态应重新展开");
}

#[test]
fn control_scale_follows_spring_for_appear_and_press(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    let ctl=crate::app::Ctl::Play;
    let i=ctl.idx();
    h.app.ctl_appear[i].snap(0.0);h.app.ctl_press[i].snap(0.0);
    assert!((h.app.ctl_scale(ctl)-0.94).abs()<0.005,"入场从 0.94 开始张开（6% 文字死区内）");
    h.app.ctl_appear[i].snap(1.0);
    assert!((h.app.ctl_scale(ctl)-1.0).abs()<0.005,"展开到位后回到原尺寸");
    h.app.ctl_press[i].snap(1.0);
    let pressed=h.app.ctl_scale(ctl);
    assert!(pressed>1.02 && pressed<1.06,"按下要胀起来，且幅度压在 6% 死区以内：{pressed}");
}

#[test]
fn control_press_spring_overshoots_before_settling(){
    // 积分器本身的欠阻尼行为（按压已固定 ζ=1.0，这里只验 Spring 的实现）。
    let mut s=crate::anim::Spring::new(0.0,300.0,0.5);
    s.target=1.0;
    let mut peak=0.0f32;
    for _ in 0..60 {s.step(1.0/60.0);peak=peak.max(s.pos);}
    assert!(peak>1.05,"k=300 ζ=0.5 必须有过冲，峰值实测 {peak}");
    assert!((s.pos-1.0).abs()<0.02,"最后要停在目标值");
}

#[test]
fn liquid_ink_follows_material_for_legibility(){
    // 需求：液态皮肤文字/描边 ink 随背景明暗切换，保证任何壁纸上都看得清。
    // 深背景（liquid_k 低）用白字 GLASS_DARK，浅背景（liquid_k 高）用深墨字 GLASS_LIGHT。
    // 切换阈值走 liquid_k 自带的滞回 + 平滑，不逐帧跳变。
    let mut h=H::new();
    h.app.settings.skin=crate::model::Skin::Liquid;
    h.app.set_liquid_k_for_test(0.0);  // 深背景
    let p=h.app.skin_palette().expect("液态皮肤必须有调色板");
    assert_eq!(p.ink,[255,255,255],"深背景用白字");
    h.app.set_liquid_k_for_test(1.0);  // 浅背景
    let q=h.app.skin_palette().expect("液态皮肤必须有调色板");
    assert_eq!(q.ink,[22,22,26],"浅背景用深墨字");
    assert_ne!(p.ink,q.ink,"两种材质必须给出不同的 ink");
}

/// 切到更高的页面时，`expanded_height` 会立刻变大、`progress` 回落；内容坐标
/// 不能跟着 reveal 一起上下滑（那会表现为整页文字上下抖）。
#[test]
fn page_flip_to_taller_page_does_not_slide_content(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.show_page(1);
    for _ in 0..120 { h.frame(vec![]); }
    h.app.go(7,1.0);
    let mut ys=Vec::new();
    for _ in 0..60 {
        h.frame(vec![]);
        // 标题现在画在独立 header 上，会随面板高度动画上下移动；这里用正文里的
        // 「日历 / 列表」分段验收内容本身不滑。
        if let Some(r)=find_text_bounds(&h.shapes,"日历") { ys.push(r.min.y); }
    }
    assert!(ys.len()>20,"切页过渡里应能取到新页正文：{ys:?}");
    let first=ys[0];
    let dev=ys.iter().map(|y|(y-first).abs()).fold(0.0f32,f32::max);
    assert!(dev<0.01,"切页过渡中页面正文不应上下移动，实测位移 {dev}px：{ys:?}");
}

/// 上游 v0.6.70 回归：无线设备页标题是"无线设备"，不是兜底的"岛仔设置"。
/// 详情页由 wireless_detail 自己画"‹ 无线 设备"，通用页眉必须让位，否则两套字重叠。
#[test]
fn wireless_page_uses_upstream_title() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.settings.visible_pages[crate::app::BLUETOOTH_PAGE]=true;
    h.app.show_page(crate::app::BLUETOOTH_PAGE);
    h.hover(Pos2::new(200.0,100.0),1.2);
    let labels:Vec<String>=h.shapes.iter().filter_map(|cl|if let egui::Shape::Text(t)=&cl.shape{Some(t.galley.text().to_string())}else{None}).collect();
    let has=|text:&str| labels.iter().any(|s|s==text);
    assert!(has("无线")&&has("设备"),"无线设备页应显示《无线设备》标题");
    assert!(!has("岛仔"),"不应再落到《岛仔设置》兜底标题");
    // 详情态：通用页眉不画，避免和 wireless_detail 的返回标题叠字。
    h.app.wireless_focus=Some("usb:test".into());
    h.app.wireless_devices=vec![crate::bt::Device{id:"usb:test".into(),kind:crate::bt::DeviceKind::Receiver24G,..Default::default()},
                               crate::bt::Device{id:"bt:other".into(),kind:crate::bt::DeviceKind::Headphones,..Default::default()}];
    h.frame(vec![]);
    assert!(!h.shapes.iter().any(|cl|matches!(&cl.shape,egui::Shape::Text(t)if t.galley.text()=="岛仔")),
        "详情页不该同时出现通用页眉");
}

/// 上游 v0.6.70：无线页正文按 194 高布局；本地漏掉时只有 PH=140，
/// 底部快捷切换行会直接压在"已连接/设备名"文字上。
#[test]
fn wireless_page_content_height_matches_upstream() {
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    h.app.page=crate::app::BLUETOOTH_PAGE;
    // 没装快捷切换插件时 expanded_height 就等于正文高度。
    assert_eq!(h.app.expanded_height(),194.0);
}

#[test]
fn download_capsule_progress_fills_whole_chip(){
    let _g = ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h = H::new();
    h.app.status_live=vec![crate::island_status::Status {
        id:"dl".into(), text:"下载 · a.zip".into(), detail:String::new(), seconds:0.0,
        progress:Some(0.5), color:"blue".into(), click:String::new(), priority:3,
        ttl:0.0, icon:String::new(), app:String::new(), badge:None, banner_only:false, paused:false,
    }];
    h.frame(vec![]);
    let tone=crate::extras::status_color("blue");
    let chip=h.shapes.iter().find_map(|s|match &s.shape {
        egui::Shape::Rect(r) if r.fill==egui::Color32::from_rgba_unmultiplied(24,27,33,205) && r.rect.height()>6.0 => Some(r.rect),
        _=>None,
    }).expect("应画出深色衬底胶囊");
    let (fill,clip)=h.shapes.iter().find_map(|s|match &s.shape {
        egui::Shape::Rect(r) if r.fill==tone && r.rect.height()>6.0 => Some((r.rect,s.clip_rect)),
        _=>None,
    }).expect("应画出状态色进度填充");
    assert!((fill.height()-chip.height()).abs()<0.6,"进度应从底部细条改为填满胶囊高度");
    assert!((clip.width()-chip.width()*0.5).abs()<2.0,"50% 进度应填满约一半胶囊宽度");
}

#[test]
fn lake_ripple_blank_click_spawns_drop_but_control_click_does_not(){
    // 湖面水波：点空白处要从点击点落水（写入 ripple 槽位），点中控件则由控件消费掉、不落水。
    let _g = ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h = H::new();
    h.app.settings.skin = crate::model::Skin::LakeRipple;
    h.app.show_page(4); // 待办页：左侧 x<122 为空白区
    h.hover(H::local(60.0, 80.0), 1.5);
    assert!(h.app.open && h.app.reveal > 0.55, "待办页应完全展开再点击");
    crate::gpu_glass::clear_ripple_drops();
    h.click(H::local(60.0, 80.0));
    let (drops, n) = crate::gpu_glass::ripple_drops();
    assert_eq!(n, 1, "空白处点击应落下一滴");
    // 局部坐标相对岛体中心、y 向上：x=60-419/2=-149.5；y=面板半高-80。
    assert!((drops[0].x + 149.5).abs() < 1.0, "点击点 x 应对齐面板局部坐标：{}", drops[0].x);
    assert!(drops[0].y < 0.0 && drops[0].y > -80.0, "点击点 y 应从顶原点翻成 y 向上：{}", drops[0].y);
    assert!(drops[0].t0 > 0.0 && drops[0].amp > 0.0);
    // 点「新增待办」输入区（c.hit 128,34,193,18）：被控件消费，不落水。
    crate::gpu_glass::clear_ripple_drops();
    h.click(H::local(200.0, 43.0));
    assert_eq!(crate::gpu_glass::ripple_drops().1, 0, "点中控件不应再落水");
}
#[test]
fn shelf_long_filename_label_and_tooltip_stay_inside_the_panel(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    let long="这是一个非常非常非常非常非常非常非常非常非常非常长的文件名_超长测试_v2_final_2026.pdf";
    let path=format!(r"C:\Users\cay\Downloads\{}",long);
    let path_text=path.clone();
    h.app.shelf.items=vec![std::path::PathBuf::from(&path)];
    h.app.show_page(3);
    let tip_at=|h:&H| h.shapes.iter().find_map(|s|match &s.shape{
        egui::Shape::Text(t) if t.galley.text()==path_text.as_str() => Some(t.visual_bounding_rect()),
        _=>None,
    });
    // 空白处悬停不应弹出路径提示。
    h.hover(H::local(60.0,60.0),1.0);
    assert!(tip_at(&h).is_none(),"未悬停文件时不应显示路径提示");
    // 悬停文件卡片中央：卡片文件名省略，提示显示完整路径但折行且限制宽度。
    h.hover(H::local(209.5,66.0),0.3);
    for _ in 0..90 { h.frame(vec![]); } // 指针静止后提示才出现
    let label=h.shapes.iter().find_map(|s|match &s.shape{
        egui::Shape::Text(t) if t.galley.text().starts_with("这是一个") && t.galley.text().ends_with('…') => Some(t.visual_bounding_rect()),
        _=>None,
    }).expect("置物架卡片应显示省略后的文件名");
    assert!(label.width()<=62.0,"卡片文件名不应超出单元格：{}",label.width());
    let tip=tip_at(&h).expect("悬停文件应显示完整路径提示");
    let text=h.shapes.iter().find_map(|s|match &s.shape{
        egui::Shape::Text(t) if t.galley.text()==path_text.as_str() => Some(t),
        _=>None,
    }).unwrap();
    assert!(text.galley.rows.len()>1,"长路径提示应自动折行，实际 {} 行",text.galley.rows.len());
    assert!(tip.width()<=300.0,"提示框宽度应限制在岛体内：{}",tip.width());
}

#[test]
fn shelf_click_opens_the_file(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    let file=std::env::temp_dir().join(format!("daozai-shelf-click-{}.txt",std::process::id()));
    std::fs::write(&file,b"x").unwrap();
    h.app.shelf.items=vec![file.clone()];
    h.app.show_page(3);
    h.hover(H::local(209.5,66.0),1.0);
    h.click(H::local(209.5,66.0));
    assert!(h.cmds.contains(&crate::app::Cmd::Reveal(file.clone())),"点击置物架文件应在资源管理器中定位：{:?}",h.cmds);
    let _=std::fs::remove_file(&file);
}

#[test]
fn shelf_click_with_small_pointer_movement_still_opens_the_file(){
    let _g=ENV_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let mut h=H::new();
    let file=std::env::temp_dir().join(format!("daozai-shelf-click-small-{}.txt",std::process::id()));
    std::fs::write(&file,b"x").unwrap();
    h.app.shelf.items=vec![file.clone()];
    h.app.show_page(3);
    let press=H::local(209.5,66.0);
    h.hover(press,1.0);
    h.cursor=Some(press);h.frame(vec![egui::Event::PointerMoved(press)]);
    h.frame(vec![egui::Event::PointerButton{pos:press,button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}]);
    let release=press+egui::vec2(2.0,1.0);
    h.cursor=Some(release);h.frame(vec![egui::Event::PointerMoved(release)]);
    h.frame(vec![egui::Event::PointerButton{pos:release,button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}]);
    assert!(h.cmds.contains(&crate::app::Cmd::Reveal(file.clone())),"轻微移动后点击也应定位文件：{:?}",h.cmds);
    let _=std::fs::remove_file(&file);
}
