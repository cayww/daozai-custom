//! App 的 paint 相关方法。
use super::*;

impl App {
    /// 状态条目的应用图标：先用内置品牌图标，再尝试从本机应用提取系统图标。
    fn status_app_icon(&self, ctx: &egui::Context, app: &str) -> Option<egui::TextureHandle> {
        let key = app.trim().to_ascii_lowercase();
        if key.is_empty() { return None; }
        let mut keep_color = false;
        let svg: &[u8] = if key.contains("workbuddy") {
            keep_color = true;
            include_bytes!("../../../assets/ai-icons/workbuddy.svg")
        } else if key.contains("claude") {
            include_bytes!("../../../assets/ai-icons/claude.svg")
        } else if key.contains("codex") {
            include_bytes!("../../../assets/ai-icons/codex.svg")
        } else if key.contains("kimi") {
            include_bytes!("../../../assets/ai-icons/kimi.svg")
        } else if key.contains("deepseek") {
            include_bytes!("../../../assets/ai-icons/deepseek.svg")
        } else if key.contains("antigravity") {
            include_bytes!("../../../assets/ai-icons/antigravity.svg")
        } else if key.contains("chrome") || key.contains("edge") || key.contains("firefox") || key.contains("browser") || key.contains("浏览器") {
            include_bytes!("../../../assets/settings-icons/system/browser.svg")
        } else {
            let path = crate::state::app_icon::resolve(app)?;
            return self.status_icons.borrow_mut().get(ctx, &path).and_then(|p| p.image);
        };
        let id = egui::Id::unique(("status-app-icon", key.as_str(), 18u32));
        if let Some(tex) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) { return Some(tex); }
        let mut image = egui_extras::image::load_svg_bytes_with_size(
            svg,
            egui::load::SizeHint::Size { width: 18, height: 18, maintain_aspect_ratio: true },
            &Default::default(),
        ).ok()?;
        if !keep_color { for pixel in image.pixels_mut() { *pixel = Color32::from_white_alpha(pixel.a()); } }
        let tex = ctx.load_texture(format!("status-app-{key}"), image, egui::TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
        Some(tex)
    }

    /// 上游插件画布用的岛体主题色；对接本地皮肤实现。
    #[cfg(feature="sdk-js")]
    pub(crate) fn island_palette(&self)->Option<crate::skin_paint::Palette> { self.skin_palette() }
    #[cfg(feature="sdk-js")]
    pub(crate) fn island_overlay_fill(&self)->Color32 { self.preview_fill() }
    /// 测试专用：直接设定材质明暗系数，验证两套主题的选择逻辑。
    #[cfg(test)]
    pub(crate) fn set_liquid_k_for_test(&mut self, v: f32) {
        self.liquid_k = v;
    }
    /// 设置页预览用的岛体底色：没有真实模糊，毛玻璃按较实的玻璃表现。
    pub(crate) fn preview_fill(&self)->Color32 {
        use crate::skin_spec::BodyFill;
        match self.effective_skin().spec().fill {
            // 设置页预览没有真实模糊，毛玻璃按较实的玻璃表现。
            BodyFill::Ground{rgb:(r,g,b),preview_alpha}=>Color32::from_rgba_unmultiplied(r,g,b,preview_alpha),
            _=>self.glass_fill(),
        }
    }
    /// 岛体底色：经典为纯黑；奶油为暖白；毛玻璃按当前着色量叠加深色或浅色玻璃。
    pub(super) fn glass_fill(&self)->Color32 {
        use crate::skin_spec::BodyFill;
        let alpha=(self.glass_tint.clamp(0.0,1.0)*255.0).round() as u8;
        // 兜底底色来自皮肤规格表（skin_spec::BodyFill）：通知胶囊 / 设置页预览 / settling 回退都用它。
        match self.effective_skin().spec().fill {
            BodyFill::Rgba(r,g,b,a)=>Color32::from_rgba_unmultiplied(r,g,b,a),
            BodyFill::Ground{rgb:(r,g,b),..}=>Color32::from_rgba_unmultiplied(r,g,b,alpha),
            BodyFill::Fluid=>self.fluid.compose(0.5,0.5,1.0,1.0,0.0),
            BodyFill::LiquidAdaptive=>if self.liquid_k>0.5 {Color32::from_rgba_unmultiplied(248,248,250,215)}else{Color32::from_rgba_unmultiplied(24,27,33,215)},
        }
    }
    /// 毛玻璃边缘高光：浅色玻璃更亮，像苹果的玻璃边缘。
    pub(super) fn glass_rim(&self)->Color32 {
        let strength=self.effective_skin().spec().rim_strength.unwrap_or_else(||glass::rim_alpha()*0.7);
        Color32::from_white_alpha((255.0*strength).round() as u8)
    }
    /// 绘制岛体（或通知胶囊）的本体：经典皮肤为纯黑；毛玻璃为着色底 + 顶部柔光 + 边缘高光。
    pub(super) fn paint_body(&mut self,painter:&egui::Painter,rect:Rect,flare:f32,flare_h:f32,radius:f32,feather:f32,origin:Pos2){
        let skin=self.effective_skin();
        // 非液态皮肤不画 HLSL 玻璃：必须显式关掉，否则会沿用上一次液态皮肤
        // 发布的 body_rect（通常是收起态），在悬浮云/毛玻璃背景里留下不会随展开
        // 变大的折射残影。渲染循环的玻璃参数在 UI 之前构建，双保险见 winit_runner。
        // 液态玻璃与玻璃透镜都走 D3D11 HLSL 折射 pass。
        // 但叠加型插件材质（跑马灯等）仍需要材质 pass 拿到本帧岛体几何：先发布几何，
        // 再照常画基础皮肤。
        if !skin.is_gpu_glass() {
            if self.needs_glass_pass() {
                self.paint_gpu_glass(painter,rect,flare,flare_h,radius,origin);
            } else {
                crate::gpu_glass::set_active(false);
            }
        }
        if skin.is_gpu_glass() {
            // 显示器拓扑刚变过（切扩展/复制/仅主屏）后的稳定期：桌面还在播重建动画，
            // 抓屏会拿到「向内收拢 + 四周发黑」的中间态，旧纹理也是旧拓扑的画面。
            // 这一小段（2s）临时回退：长虹玻璃用下面的 egui 顶点着色棱纹版（不抓屏），
            // 其它 HLSL 玻璃用纯色兜底，比继续用旧画面花掉要好。
            if crate::wgc::settling() {
                if skin != model::Skin::FlutedGlass {
                    let (r,g,b)=if self.liquid_k>0.5 {(248u8,248u8,250u8)}else{(24u8,27u8,33u8)};
                    painter.rect_filled(rect,radius,Color32::from_rgba_unmultiplied(r,g,b,225));
                    painter.rect_stroke(rect,radius,egui::Stroke::new(1.0_f32,Color32::from_white_alpha(80)),egui::StrokeKind::Inside);
                    return;
                }
            } else {
                self.paint_gpu_glass(painter,rect,flare,flare_h,radius,origin);
                return;
            }
        }
        if skin==model::Skin::Fluid {
            // 胶囊 + 顶部停靠：和毛玻璃共用 egui 的精确圆角矩形，颜色走一张小纹理。
            // 旧的「按行梯形条 + 折线圆弧 + 手工羽化带」只在悬浮云上用，
            // 直线转圆弧处的折角感正是它独有、毛玻璃没有的瑕疵。
            if self.settings.island_shape==model::IslandShape::Pill && !self.dock().is_side() {
                self.paint_fluid_pill(painter,rect,radius);
                return;
            }
            let pill=self.settings.island_shape==model::IslandShape::Pill;
            let (map,frame)=shape::EdgeMap::of(rect,if pill {model::Dock::Top}else{self.dock()});
            let mut rows=shape::sections(frame,flare,flare_h,radius);
            if pill {
                let mid=frame.center().y;
                rows.retain(|row|row.0>mid && row.0>=frame.bottom()-radius);
                let top=rows.iter().rev().map(|&(y,l,r)|(2.0*mid-y,l,r)).collect::<Vec<_>>();
                rows.splice(0..0,top);
            }
            let expand=self.progress().clamp(0.0,1.0);
            let mut mesh=shape::shade_mesh(frame,rows,feather,&|x,y|{
                let p=map.apply(Pos2::new(x,y))-rect.min;
                self.fluid.compose(p.x,p.y,rect.width(),rect.height(),expand)
            });
            if self.dock().is_side() && !pill {
                for vertex in &mut mesh.vertices {vertex.pos=map.apply(vertex.pos);}
            }
            painter.add(egui::Shape::mesh(mesh));
            return;
        }
        // 极光：和悬浮云同一套顶点着色网格（EdgeMap + sections + shade_mesh），
        // 逐顶点采样 aurora_compose，光带被刘海 / 胶囊轮廓天然裁住；不抓屏、不依赖系统模糊。
        if skin==model::Skin::Aurora {
            let pill=self.settings.island_shape==model::IslandShape::Pill;
            let (map,frame)=shape::EdgeMap::of(rect,if pill {model::Dock::Top}else{self.dock()});
            let mut rows=shape::sections(frame,flare,flare_h,radius);
            if pill {
                let mid=frame.center().y;
                rows.retain(|row|row.0>mid && row.0>=frame.bottom()-radius);
                let top=rows.iter().rev().map(|&(y,l,r)|(2.0*mid-y,l,r)).collect::<Vec<_>>();
                rows.splice(0..0,top);
            }
            let expand=self.progress().clamp(0.0,1.0);
            let (w,h,t)=(rect.width(),rect.height(),self.t);
            let mut mesh=shape::shade_mesh(frame,rows,feather,&|x,y|{
                let p=map.apply(Pos2::new(x,y))-rect.min;
                crate::render::themed_skins::aurora_compose(p.x,p.y,w,h,t,expand)
            });
            if self.dock()!=model::Dock::Top && !pill {
                for vertex in &mut mesh.vertices {vertex.pos=map.apply(vertex.pos);}
            }
            painter.add(egui::Shape::mesh(mesh));
            return;
        }
        // CRT 终端：墨绿荧光底 + 回扫亮带（顶点着色网格）+ 沿轮廓裁剪的扫描线。
        if skin==model::Skin::CrtTerminal {
            let pill=self.settings.island_shape==model::IslandShape::Pill;
            let (map,frame)=shape::EdgeMap::of(rect,if pill {model::Dock::Top}else{self.dock()});
            let mut rows=shape::sections(frame,flare,flare_h,radius);
            if pill {
                let mid=frame.center().y;
                rows.retain(|row|row.0>mid && row.0>=frame.bottom()-radius);
                let top=rows.iter().rev().map(|&(y,l,r)|(2.0*mid-y,l,r)).collect::<Vec<_>>();
                rows.splice(0..0,top);
            }
            let expand=self.progress().clamp(0.0,1.0);
            let (w,h,t)=(rect.width(),rect.height(),self.t);
            let mut mesh=shape::shade_mesh(frame,rows.clone(),feather,&|x,y|{
                let p=map.apply(Pos2::new(x,y))-rect.min;
                crate::render::themed_skins::crt_compose(p.x,p.y,w,h,t,expand)
            });
            if self.dock()!=model::Dock::Top && !pill {
                for vertex in &mut mesh.vertices {vertex.pos=map.apply(vertex.pos);}
            }
            painter.add(egui::Shape::mesh(mesh));
            // 扫描线每 3 逻辑像素一条，按岛体轮廓逐行裁剪；宽度随缩放走，避免高 DPI 下发虚。
            let scale=self.settings.island_scale().max(0.5);
            crate::render::themed_skins::crt_scanlines(painter,&rows,map,3.0*scale,96);
            return;
        }
        // 长虹玻璃：乳白半透底 + 细密竖向圆柱棱纹（需要更密的横向采样列，棱纹才不被网格抹平）。
        if skin==model::Skin::FlutedGlass {
            let pill=self.settings.island_shape==model::IslandShape::Pill;
            let (map,frame)=shape::EdgeMap::of(rect,if pill {model::Dock::Top}else{self.dock()});
            let mut rows=shape::sections(frame,flare,flare_h,radius);
            if pill {
                let mid=frame.center().y;
                rows.retain(|row|row.0>mid && row.0>=frame.bottom()-radius);
                let top=rows.iter().rev().map(|&(y,l,r)|(2.0*mid-y,l,r)).collect::<Vec<_>>();
                rows.splice(0..0,top);
            }
            let expand=self.progress().clamp(0.0,1.0);
            let (w,h)=(rect.width(),rect.height());
            let mut mesh=shape::shade_mesh_with_step(frame,rows,feather,2.5,320,&|x,y|{
                let p=map.apply(Pos2::new(x,y))-rect.min;
                crate::render::themed_skins::fluted_compose(p.x,p.y,w,h,expand)
            });
            if self.dock()!=model::Dock::Top && !pill {
                for vertex in &mut mesh.vertices {vertex.pos=map.apply(vertex.pos);}
            }
            painter.add(egui::Shape::mesh(mesh));
            return;
        }
        // 星雨 / 深海：D3D11 egui 绘制的定制皮肤，不依赖 HLSL 玻璃 pass。
        if skin==model::Skin::StarRain || skin==model::Skin::DeepSea || skin==model::Skin::Starfield {
            // 先画岛体形状（用 glass_fill 给的专属底色），再叠动态特效。
            if self.settings.island_shape==model::IslandShape::Pill {
                let rr=radius.min(rect.height().min(rect.width())*0.5);
                painter.rect_filled(rect,rr,self.glass_fill());
            } else if self.dock().is_side() {
                shape::fill_docked(painter,rect,self.dock(),flare,flare_h,radius,self.glass_fill(),feather);
            } else {
                shape::fill(painter,rect,flare,flare_h,radius,self.glass_fill(),feather);
            }
            // 特效只画在岛体矩形内；圆角/刘海外的点由圆形裁剪近似（点很小，越界极少）。
            let scale=self.settings.island_scale();
            if skin==model::Skin::StarRain {
                crate::render::themed_skins::star_rain(painter,rect,self.t,scale);
            } else if skin==model::Skin::Starfield {
                crate::render::themed_skins::starfield(painter,rect,self.t,scale);
            } else {
                crate::render::themed_skins::deep_sea(painter,rect,self.t,scale);
            }
            return;
        }
        if self.settings.island_shape==model::IslandShape::Pill {
            let radius=radius.min(rect.height().min(rect.width())*0.5);
            painter.rect_filled(rect,radius,self.glass_fill());
            if skin.is_glass() && rect.height()>=10.0 {
                painter.rect_stroke(rect,radius,egui::Stroke::new(1.0_f32,self.glass_rim()),egui::StrokeKind::Inside);
            }
            return;
        }
        let dock=self.dock();
        if dock.is_side() {
            shape::fill_docked(painter,rect,dock,flare,flare_h,radius,self.glass_fill(),feather);
            if !skin.is_glass() {return;}
            if skin==model::Skin::GlassLight {
                let sheen=Color32::from_white_alpha(15);
                shape::fill_gradient_docked(painter,rect,dock,flare,flare_h,radius,sheen,Color32::TRANSPARENT,(rect.width()*0.6).min(64.0),feather);
            }
            if rect.height()>=20.0 && rect.width()>=10.0 {
                let edge=if dock==model::Dock::Left {Rect::from_min_max(rect.min+Vec2::new(0.0,0.5),rect.max-Vec2::new(0.5,0.5))}
                    else {Rect::from_min_max(rect.min+Vec2::new(0.5,0.5),rect.max-Vec2::new(0.0,0.5))};
                painter.add(egui::Shape::line(shape::outline_docked(edge,dock,flare,flare_h,(radius-0.5).max(0.0)),egui::Stroke::new(1.0_f32,self.glass_rim())));
            }
            return;
        }
        shape::fill(painter,rect,flare,flare_h,radius,self.glass_fill(),feather);
        if !skin.is_glass() {return;}
        // 玻璃厚度带来的上亮下暗：顶部白光在前 60% 高度（最多 64 点）内淡出；浅色玻璃更亮。
        if skin==model::Skin::GlassLight {
            let sheen=Color32::from_white_alpha(15);
            shape::fill_gradient(painter,rect,flare,flare_h,radius,sheen,Color32::TRANSPARENT,(rect.height()*0.6).min(64.0),feather);
        }
        if rect.height()>=10.0 && rect.width()>=20.0 {
            let edge=Rect::from_min_max(rect.min+Vec2::new(0.5,0.0),rect.max-Vec2::new(0.5,0.5));
            painter.add(egui::Shape::line(shape::outline(edge,flare,flare_h,(radius-0.5).max(0.0)),egui::Stroke::new(1.0_f32,self.glass_rim())));
        }
    }
    /// 控件能不能走 GPU 玻璃：内容揭开、没有二级页/任务弹窗。
    ///
    /// 日程编辑器**放行**：整页表单的按钮（全天/提醒分段/删除/取消/保存）都注册了
    /// 控件几何，透镜跟图标逐像素对齐；编辑器替换了 panel_body，chrome 控件在
    /// `ctl_geom` 里一并消失。二级页与任务弹窗仍回矢量（那里的控件没注册几何）。
    /// 翻页过渡**也放行**：新页控件随 `page_slide_tx()` 平移，透镜在 `glass_controls`
    /// 里同步平移就能对上；面板高度变化与展开/折叠共用 morph 折射增强。
    /// 之前过渡期回退矢量版，浅材质下白边要靠 `glass_chrome` 保，而且没有折射，
    /// 质感差一档 —— 翻一次页「玻璃变贴纸再变回玻璃」，观感跳。
    pub(crate) fn ctl_glass_ready(&self)->bool{
        if self.subpage.is_some() {return false;}
        self.ctl_glass_ready_for_controls()
    }
    /// 岛内设置页（subpage）原来整段禁掉 GPU 控件，导致专注设置的时间 ± 按钮
    /// 只有矢量淡底、没有真折射。主体仍有玻璃，所以这里单独放行控件透镜。
    pub(crate) fn ctl_glass_ready_for_controls(&self)->bool{
        if !self.effective_skin().is_gpu_glass() {return false;}
        // 只有 D3D11 HLSL 玻璃 pass 会画控件透镜；玻璃透镜与已启用的 WGSL 材质
        // 只跑材质单 pass，不画控件——ctl_on_gpu 为真会让控件底下的玻璃片整个消失。
        if !self.hlsl_glass_pass() {return false;}
        // 拓扑变化后的稳定期内纹理是旧屏内容，控件一并回退矢量版本。
        if crate::wgc::settling() {return false;}
        if !self.open || self.reveal<0.6 {return false;}
        if self.task_dialog.is_some() {return false;}
        // 通知页 / 审批页 / 通知详情页接管面板时，底层页面的翻页、设置和其它控件
        // 透镜不能透出来（否则关掉详情后会残留一层翻页/设置的液态玻璃）。
        if self.notifications_open || self.approval_open
            || self.plugin_notice_detail_open() || self.notice_details {return false;}
        // 展开动画一揭开内容（reveal>=0.6）就放行 GPU 透镜，整段展开都有真玻璃；
        // 不再等 progress>=0.985，否则展开期只能画矢量淡底，接管帧质感会跳。
        true
    }
    /// 岛内控件玻璃：页内局部矩形 + 圆角 + 放大/折射倍数，**按绘制顺序**给
    /// （靠后的压在前面的上面，`pick_ctl` 命中即覆盖）。
    ///
    /// 小控件也走真折射（每块控件一个矩形 + 自己的参数）：30~40 点的圆片同样是一块透镜，
    /// 只是折射位移要按短边收（见 `Ctl::refract`），否则整片采到几十像素外的壁纸。
    ///
    /// 翻页过渡：页内容控件（媒体圆片、进度条圆钮、专注/休息分段）随新页内容
    /// 平移 `page_slide_tx()`，透镜跟图标逐像素对齐。齿轮和翻页箭头是全局 chrome
    /// （body()/nav() 直接画，不参与滑移），保持原位。
    pub(crate) fn glass_controls(&self,origin:Pos2)->Vec<crate::gpu_glass::Ctl>{
        self.controls_inner(origin,false)
    }
    /// 外观材质 Frame 用的控件数据：不要求 GPU 玻璃底座，也不依赖 `ctl_gpu`；
    /// 只在外观材质声明 `material.controls` 时由 paint_gpu_glass 调用。
    pub(crate) fn material_controls(&self,origin:Pos2)->Vec<crate::gpu_glass::Ctl>{
        self.controls_inner(origin,true)
    }
    fn controls_inner(&self,origin:Pos2,for_material:bool)->Vec<crate::gpu_glass::Ctl>{
        if !for_material && !self.ctl_glass_ready_for_controls() {return Vec::new();}
        let e=self.page_e();
        let in_tx=self.page_from!=self.page && e<PAGE_TURN_DURATION;
        let old_a=if in_tx { self.page_outgoing_opacity(e) } else {0.0};
        let new_a=if in_tx {1.0-old_a} else {1.0};
        // 日程编辑器整页替换 panel_body（不走 in_tx 的内容滑移），透镜保持原位；
        // 只在真正的翻页过渡里跟随 page_slide_tx()。
        let tx=if self.calendar.draft.is_none() {self.page_slide_tx()}else{0.0};
        let mut out=Vec::new();
        let push=|out:&mut Vec<crate::gpu_glass::Ctl>,ctl:Ctl,rect:Rect,radius:f32,alpha:f32,shift:f32|{
            if alpha<=0.001 {return;}
            let s=self.ctl_scale(ctl);
            // 材质 Frame 的 ctl_rect / ctl_shape.radius 是**未缩放的静态几何**，
            // 缩放系数单独放在 ctl_spring.z（着色器 pick_control 里自己乘一次：
            // half_size = rect.zw * 0.5 * spring.z、radius = ctrl.x * spring.z）。
            // 上游 material/controls.rs 也是这个契约。以前这里把 ctl_scale 预先乘进
            // rect/radius 又同时塞进 ctl_spring.z，等于缩放了两次（入场 0.94²、
            // 按压 1.055²），而宿主普通皮肤按钮只按 1-0.05·press 缩小 →
            // foreground:skin 材质下所有控件底板都比宿主按钮大/小一圈，出现两层。
            // HLSL 玻璃透镜（for_material=false）仍由宿主预先乘 ctl_scale，
            // 保证透镜与前景图标共用同一根弹簧。
            let geom_scale=if for_material {1.0}else{s};
            let short=rect.width().min(rect.height());
            let mag=if ctl==Ctl::Seek {1.0+0.9*self.seek_drag.pos.clamp(0.0,1.0)}else{ctl.mag()};
            let rect=if shift!=0.0 && !matches!(ctl,Ctl::Gear|Ctl::NavL|Ctl::NavR|Ctl::CalAdd) {
                rect.translate(egui::vec2(shift,0.0))
            }else{rect};
            // 材质样式: 分栏容器高斯模糊磨砂(1，不压暗)、指示器提亮(2)，其余普通(0)。
            let style=match ctl {
                Ctl::ShelfTabBar=>1, Ctl::ShelfTab=>2,
                Ctl::WaterDrink=>3, Ctl::SitStand=>4,
                _=>0,
            };
            let idx=ctl.idx();
            let press=if ctl==Ctl::Seek {self.seek_drag.pos.clamp(0.0,1.0)} else {self.ctl_press[idx].pos.clamp(0.0,1.0)};
            // 上游 Seek 拖动放大镜：drag_scale = 1+0.9·drag 乘在静态登记几何上，
            // 而普通皮肤前景登记的是半径 4.5 的小圆点。材质层同理把拖动倍率交给
            // ctl_spring.z，静止时仍是 9×9 小圆点，拖动时才放大，不预烘进 ctl_rect。
            let spring_scale=if for_material && ctl==Ctl::Seek {1.0+0.9*press}else{s};
            let hover=self.ctl_hover[idx].pos.clamp(0.0,1.0);
            out.push(crate::gpu_glass::Ctl {
                rect:Rect::from_center_size(rect.center(),rect.size()*geom_scale).translate(origin.to_vec2()),
                radius:radius*geom_scale,
                mag,
                // 短边相对原歌词卡（78px）缩放：27px 圆片 → 0.39，20px 胶囊 → 0.30。
                refract:(short/70.0).clamp(0.30,1.0),
                style,
                alpha,
                role:ctl.role(),
                hover,
                press,
                scale:spring_scale,
            });
        };
        let material_visible=for_material && self.open && self.reveal>=0.6;
        for ctl in Ctl::ALL {
            // 齿轮/翻页箭头是全局 chrome，不随页内容滑移；只发布一次并保持不透明。
            let global=matches!(ctl,Ctl::Gear|Ctl::NavL|Ctl::NavR);
            if global {
                let include=if for_material {material_visible} else {self.ctl_gpu[ctl.idx()]};
                if include {
                    if let Some((rect,radius))=self.ctl_geom(ctl) {
                        push(&mut out,ctl,rect,radius,1.0,0.0);
                    }
                }
                continue;
            }
            if for_material {
                if !material_visible {continue;}
                // 翻页旧页与新页控件都发布，透明度跟随各自淡入淡出。
                if in_tx && old_a>0.001 {
                    if let Some((rect,radius))=self.ctl_geom_for(ctl,self.page_from) {
                        push(&mut out,ctl,rect,radius,old_a,self.page_from_offset);
                    }
                }
                if let Some((rect,radius))=self.ctl_geom(ctl) {
                    let alpha=if in_tx {new_a}else{1.0};
                    push(&mut out,ctl,rect,radius,alpha,tx);
                }
                continue;
            }
            // 翻页旧页分支有意不看 ctl_gpu：旧页控件在新页几何里是 None（会被置 false）。
            if in_tx && old_a>0.001 {
                if let Some((rect,radius))=self.ctl_geom_for(ctl,self.page_from) {
                    push(&mut out,ctl,rect,radius,old_a,self.page_from_offset);
                }
            }
            if !self.ctl_gpu[ctl.idx()] {continue;}
            if let Some((rect,radius))=self.ctl_geom(ctl) {
                let alpha=if in_tx {new_a}else{1.0};
                push(&mut out,ctl,rect,radius,alpha,tx);
            }
        }
        // 融球水滴由 shader 的 meta/meta2 uniform 直接画，不在这里重复注入。
        out
    }
    /// 是不是正在「液态玻璃配置」弹窗里调参。
    /// 参数已搬进独立弹窗，鼠标停在弹窗上时岛仔的悬停状态机收不到事件，
    /// 默认会收成一颗胶囊 —— 滑杆拖了半天，折射/色散/白边的变化根本看不见。
    /// 所以弹窗开着时由 `morph` 单独接管形态：按弹窗里的「预览形态」固定成
    /// 展开态（默认）或收起态，方便对比两种形态下的玻璃效果；关掉弹窗即恢复
    /// 普通悬停。配置块在「外观」页（`SETTINGS_TAB_APPEARANCE`），离开该页或
    /// 关掉设置窗就不算调参。
    pub(crate) fn liquid_tuning(&self)->bool{
        self.settings_open && self.settings_tab==crate::extras::SETTINGS_TAB_APPEARANCE && self.glassy() && self.hlsl_glass_pass() && !self.hover_lock && self.liquid_cfg_open
    }
    /// 液态玻璃试验皮肤：有 wgpu 设备时挂自定义 GPU pass 画物理折射，
    /// glow 后端（默认）下退回一层深色玻璃，保证功能不受影响。
    pub(super) fn paint_gpu_glass(&self,_painter:&egui::Painter,rect:Rect,flare:f32,flare_h:f32,radius:f32,origin:Pos2){
        // Liquid glass optics are drawn by the HLSL layer in the D3D11 render loop,
        // BEFORE egui (see d3d11::runtime). Publish the real island geometry so the
        // shader refracts exactly this rect; keep this body nearly transparent so the
        // refracted desktop shows through, only the rim keeps the silhouette.
        let pointer=self.cursor_win.unwrap_or_else(||rect.center());
        // 刘海/胶囊由设置决定；shader 的 notch.z 控制走 notch_sdf 还是圆角矩形 SDF。
        // flare/flare_h 已在 paint_body 里按展开进度插值，迁移时漏传导致一直只有胶囊。
        let is_notch=self.settings.island_shape!=model::IslandShape::Pill;
        crate::gpu_glass::set_shape(flare,flare_h,is_notch);
        // 玻璃透镜固定走暗色光学（material=0），不随液态深浅主题变化。
        let material=if self.effective_skin().spec().shader==crate::skin_spec::ShaderKind::Lens {0.0} else {self.liquid_k};
        crate::gpu_glass::set_body(rect,radius,(pointer.x,pointer.y),material);
        // WGSL 材质 Frame 语义：shape.y=展开进度、shape.zw 仅指针在窗口内时有效。
        crate::gpu_glass::set_expansion(self.progress().clamp(0.0, 1.0));
        crate::gpu_glass::set_pointer_active(self.cursor_win.is_some());
        // 岛内控件玻璃透镜：把本帧控件几何发布给 D3D11 渲染循环（crect/cprm）。
        // glass_controls 已含展开入场弹簧 ctl_scale —— 白边会随展开连续变细，
        // 而不是像旧迁移版那样透镜整层缺失、只剩 egui 边框突然消失。
        if self.notifications_open || self.approval_open
            || self.plugin_notice_detail_open() || self.notice_details {
            crate::gpu_glass::set_controls(&[]);
        } else {
            if self.ctl_glass_ready_for_controls() {
                crate::gpu_glass::set_controls(&self.glass_controls(origin));
            } else if self.material_controls_requested() {
                crate::gpu_glass::set_controls(&self.material_controls(origin));
            } else {
                crate::gpu_glass::set_controls(&[]);
            }
        }
        // 融球水滴搜索：把弹簧几何写进 shader uniform。中心/半宽高是面板局部逻辑点，
        // 加上 content_origin 换成窗口内逻辑点（runtime 再 ×ppp）。锚点=面板上沿 y=8。
        // 只在剪贴板页、水滴成形/缩回途中打开开关。
        let mb_on = self.page == 3 && self.shelf_tab == 1
            && (self.liquid_search_state == 2 || self.liquid_search_state == 3)
            && self.ls_bx.pos > 3.0 && self.ls_by.pos > 3.0;
        crate::gpu_glass_stub::set_metaball(
            self.ls_cx.pos + origin.x, self.ls_cy.pos + origin.y,
            self.ls_bx.pos, self.ls_by.pos,
            self.ls_k.pos, 8.0 + origin.y, mb_on,
        );
        // 液态玻璃的本体完全由 HLSL pass 绘制（折射 + 色散 + 白边 rim + 投影）。
        // 迁移时这里曾多画一笔 alpha=20 的 rect_filled 圆角矩形兜底底色：
        // 它和 shader 的 notch_sdf 刘海是两种形状，叠在一起会在刘海外露出一圈
        // 「浅胶囊」轮廓。shader 已画完整玻璃，这笔纯属残留，已去除。
    }
    /// 悬浮云主体：轮廓交给 `RectShape` 的精确圆角，流动颜色做成一张固定尺寸的小纹理。
    ///
    /// 固定 160×80，避免展开动画里尺寸每帧变化导致纹理反复重新分配；
    /// 光晕尺度是 152×100 逻辑点，双线性插值完全够用，看不出采样痕迹。
    pub(super) fn paint_fluid_pill(&mut self,painter:&egui::Painter,rect:Rect,radius:f32){
        const TEX_W:usize=160;
        const TEX_H:usize=80;
        let w=rect.width().max(1.0);
        let h=rect.height().max(1.0);
        let expand=self.progress().clamp(0.0,1.0);
        let (tint,glow,glow_a,seek_xy,seek_a)=self.fluid.render_state();
        let state=(w,h,expand,tint,glow,glow_a,seek_xy,seek_a);
        let options=egui::TextureOptions::LINEAR;
        // 静止态（尺寸/进度/取色/光晕/追光都没变）直接复用纹理，跳过每帧
        // 12800 次 compose（含 powf/exp）与 50KB 分配 + 上传；动画期间仍逐帧重算。
        if self.fluid_tex_state.as_ref()!=Some(&state) || self.fluid_tex.is_none() {
            let mut image=egui::ColorImage::new([TEX_W,TEX_H], vec![Color32::TRANSPARENT; TEX_W * TEX_H]);
            let tint_here=tint;
            for row in 0..TEX_H {
                let py=h*(row as f32+0.5)/TEX_H as f32;
                for col in 0..TEX_W {
                    let px=w*(col as f32+0.5)/TEX_W as f32;
                    image.pixels_mut()[row*TEX_W+col]=self.fluid.compose_with(px,py,w,h,expand,tint_here,glow,glow_a,seek_xy,seek_a);
                }
            }
            let handle=self.fluid_tex.get_or_insert_with(||{
                painter.ctx().load_texture("daozai-fluid",image.clone(),options)
            });
            handle.set(image,options);
            self.fluid_tex_state=Some(state);
        }
        let handle=self.fluid_tex.as_ref().expect("fluid texture initialized above");
        let radius=radius.min(rect.height().min(rect.width())*0.5);
        let uv=Rect::from_min_max(Pos2::ZERO,Pos2::new(1.0,1.0));
        painter.add(egui::epaint::RectShape::filled(rect,radius,Color32::WHITE).with_texture(handle.id(),uv));
    }
    /// 拿起时沿岛体轮廓的一圈柔光：外圈宽而淡，内圈细而亮。
    pub(super) fn paint_lift_halo(&self,painter:&egui::Painter,rect:Rect,flare:f32,flare_h:f32,radius:f32,amount:f32) {
        if rect.width()<10.0 || rect.height()<10.0 {return;}
        let pill=self.settings.island_shape==model::IslandShape::Pill;
        let dock=self.dock();
        for (grow,width,alpha) in [(2.0f32,4.0f32,22.0f32),(0.5,1.2,90.0)] {
            let stroke=egui::Stroke::new(width,Color32::from_white_alpha((alpha*amount) as u8));
            let edge=rect.expand(grow);
            if pill {
                let r=radius.min(rect.height().min(rect.width())*0.5)+grow;
                painter.rect_stroke(edge,r,stroke,egui::StrokeKind::Middle);
            } else if dock.is_side() {
                painter.add(egui::Shape::line(shape::outline_docked(edge,dock,flare,flare_h,radius+grow),stroke));
            } else {
                painter.add(egui::Shape::line(shape::outline(edge,flare,flare_h,radius+grow),stroke));
            }
        }
    }
    /// 拖动接近居中时由岛体轮廓和一根中轴细线提示，不用文字：
    /// 越靠近居中，轮廓浮出越清晰的淡白描边，屏幕中轴细线与岛体中心刻度逐渐重合；
    /// 吸住瞬间描边和细线一起转为绿色、一道亮光从中心沿轮廓向两端扫开，停在中间期间绿边缓慢呼吸。
    /// 返回需要留在窗口区域内的范围。
    pub(super) fn paint_center_rim(&self,painter:&egui::Painter,body:Rect,panel:Rect,flare:f32,flare_h:f32,radius:f32,screen:Option<Rect>)->Option<Rect> {
        let sweep=((self.t-self.center_lock_at)/CENTER_SWEEP) as f32;
        let sweeping=(0.0..1.0).contains(&sweep);
        let vis=self.center_guide;
        if (vis<0.004 && !sweeping) || body.width()<10.0 || body.height()<10.0 {return None;}
        let dock=self.dock();
        let side=dock.is_side();
        let along=if side {Vec2::Y}else{Vec2::X};
        let pill=self.settings.island_shape==model::IslandShape::Pill;
        let outline=|grow:f32| if pill {round_rect_points(body.expand(grow),radius+grow)}
            else if side {shape::outline_docked(body.expand(grow),dock,flare,flare_h,radius+grow)}
            else {shape::outline(body.expand(grow),flare,flare_h,radius+grow)};
        // 颜色即状态：接近时中性白，吸住后过渡为绿色。
        let tint=|mix:f32,alpha:f32| {
            let c=|w:f32,a:f32|(lerp(w,a,mix)) as u8;
            Color32::from_rgba_unmultiplied(c(255.0,CENTER_TINT.0),c(255.0,CENTER_TINT.1),c(255.0,CENTER_TINT.2),(alpha.clamp(0.0,1.0)*255.0) as u8)
        };
        let lock=self.center_lock_a;
        let points=outline(0.5);
        if vis>0.004 {
            // 停在中间时绿边以 1.6 秒为周期缓慢呼吸，持续表明「就在中间」。
            let breathe=0.5+0.5*((self.t*std::f64::consts::TAU/1.6).sin() as f32);
            let strength=vis*lerp(0.32,lerp(0.78,1.0,breathe),lock);
            if lock>0.01 {painter.add(egui::Shape::line(outline(2.0),egui::Stroke::new(5.0_f32,tint(1.0,0.22*strength*lock))));}
            painter.add(egui::Shape::line(points.clone(),egui::Stroke::new(lerp(1.0,1.6,lock),tint(lock,0.95*strength))));
        }
        let mut bounds=body.expand(8.0);
        // 中轴细线：屏幕中轴一条向外渐隐的细线，岛体中心一截短刻度，两者重合即居中；吸住后细线同样转绿。
        // 细线画在桌面上，底色未知：彩芯加淡黑描边，深浅壁纸都看得清。
        if let Some(screen)=screen.filter(|_|vis>0.004) {
            let travel=if side {screen.height()/2.0-crate::side_dock::SIDE_HALF_EXTENT}else{screen.width()/2.0-crate::display_layout::ISLAND_HALF_EXTENT}.max(0.0);
            // 屏幕中轴相对岛体中心的位置（与窗口跟随同源，不会差一帧）。
            let off=self.placement_offset()*travel;
            let (out,edge)=match dock {
                model::Dock::Bottom=>(-Vec2::Y,panel.center_top()),
                model::Dock::Top=>(Vec2::Y,Pos2::new(panel.center().x,panel.bottom())),
                model::Dock::Left=>(Vec2::X,Pos2::new(panel.right(),panel.center().y)),
                model::Dock::Right=>(-Vec2::X,Pos2::new(panel.left(),panel.center().y)),
            };
            let start=edge+out*6.0;
            let axis=start-along*off;
            let length=lerp(24.0,32.0,lock);
            let line=|from:Pos2,len:f32,strength:f32,width:f32,mix:f32| {
                const N:usize=12;
                for i in 0..N {
                    let (a,b)=(i as f32/N as f32,(i+1) as f32/N as f32);
                    let fade=(1.0-(a+b)*0.5).powf(1.3)*strength;
                    if fade<0.004 {continue;}
                    let (p,q)=(from+out*len*a,from+out*len*b);
                    painter.line_segment([p,q],egui::Stroke::new(width+2.0,Color32::from_black_alpha((40.0*fade) as u8)));
                    if mix>0.01 {painter.line_segment([p,q],egui::Stroke::new(width+3.0,tint(1.0,0.10*fade*mix)));}
                    painter.line_segment([p,q],egui::Stroke::new(width,tint(mix,0.80*fade)));
                }
            };
            // 细线只做辅助：比描边更短更淡，吸住后也只转成偏浅的绿。
            line(axis,length,vis*lerp(0.40,0.70,lock),lerp(1.0,1.3,lock),lock*0.7);
            if off.abs()>0.5 {line(start,8.0,vis*0.65*(1.0-lock),1.0,0.0);}
            bounds=bounds.union(Rect::from_two_pos(start,axis+out*length).expand(6.0));
        }
        // 扫光：吸住瞬间从岛体中心沿轮廓向两端对称扫开，扫到两端时淡尽。
        if sweeping {
            let half=if side {body.height()}else{body.width()}*0.5;
            let front=anim::ease_out_cubic(sweep)*(half+12.0);
            let fade=(1.0-sweep).powf(1.2);
            let mid=body.center();
            for pair in points.windows(2) {
                let m=pair[0]+(pair[1]-pair[0])*0.5;
                let d=(m-mid).dot(along).abs();
                let g=(-((d-front)/18.0).powi(2)).exp()*fade;
                if g<0.01 {continue;}
                painter.line_segment([pair[0],pair[1]],egui::Stroke::new(6.0_f32,tint(1.0,0.30*g)));
                painter.line_segment([pair[0],pair[1]],egui::Stroke::new(1.8_f32,tint(0.45,0.95*g)));
            }
        }
        Some(bounds)
    }
    /// 悬停状态机：意图缓冲 → 弹簧展开 → 离开延迟 → 临界阻尼收起；全程可打断。
    /// 按当前配置的动效启动展开；「瞬时」直接到位，不跑形变。
    pub(super) fn tune_open(&mut self,target_w:f32,target_h:f32){
        if let Some(t)=self.settings.open_anim.tuning() {
            self.w.tune(t.open_w.0,t.open_w.1);
            self.h.tune(t.open_h.0,t.open_h.1);
            self.w.target=target_w;self.h.target=target_h;
        } else {
            self.w.snap(target_w);self.h.snap(target_h);
        }
    }
    /// 按当前配置的动效收起；「瞬时」直接到位。
    pub(super) fn tune_close(&mut self,bw:f32,bh:f32){
        if let Some(t)=self.settings.open_anim.tuning() {
            self.w.tune(t.close.0,t.close.1);
            self.h.tune(t.close.0,t.close.1);
            self.w.target=bw;self.h.target=bh;
        } else {
            self.w.snap(bw);self.h.snap(bh);
        }
    }
    pub(super) fn morph(&mut self, want: bool, close_now: bool, t: f64, dt: f32) {
        let (bw, bh) = self.base_size();
        let tuning=self.settings.open_anim.tuning();
        let instant=tuning.is_none();
        // 非展开态每帧都会重新 tune，所以这里也要用配置里的收起参数，
        // 否则 `tune_close` 设置的参数只在切换那一帧有效。
        let close=tuning.map(|t|t.close).unwrap_or(CLOSE);
        if self.position_drag.is_some() {
            // 拿起后面板快速收成常驻形态；放大效果由 `drag_scale` 叠加在外形上。
            self.open=false;
            self.hover_lock=true;
            self.hover_since=None;
            self.leave_since=None;
            self.forced_open_until=0.0;
            self.music_volume_open=false;
            self.w.tune(close.0, close.1);
            self.h.tune(close.0, close.1);
            self.w.target=bw;
            self.h.target=bh;
        } else if self.liquid_tuning() {
            // 调液态玻璃参数时按「预览形态」固定收起/展开（见 `liquid_tuning`）。
            // 不走 hover_since/leave_since 缓冲 —— 那是给鼠标划过的，这里没有鼠标，
            // 一切换形态就该按当前动效直接到位，看清该形态下的玻璃效果。
            self.hover_since=None;
            self.leave_since=None;
            if self.liquid_preview_collapsed {
                // 收起态预览：收回胶囊常驻形态（与正常收起一致，清掉媒体浮层/编辑态）。
                if self.open {
                    self.open=false;
                    self.music_volume_open=false;
                    self.tune_close(bw,bh);
                    self.cancel_edit();
                    self.confirm_clear=None;
                } else {
                    self.w.tune(close.0,close.1);
                    self.h.tune(close.0,close.1);
                    self.w.target=bw;
                    self.h.target=bh;
                }
            } else if !self.open {
                // 展开态预览（默认）：强制展开。
                self.open=true;
                let target_h=self.expanded_height();
                self.tune_open(PW,target_h);
                if !instant {
                    // 和拖入一致：给一点初速度，形变/折射增强能在 30 ms 内出现，
                    // 正好让人看到「展开时边缘被拉了一下」。
                    self.w.vel=self.w.vel.max(600.0);
                    self.h.vel=self.h.vel.max(260.0);
                }
            }
        } else if want {
           self.leave_since = None;
            let since = *self.hover_since.get_or_insert(t);
            let delay=hover_delay_secs(self.settings.hover_delay_ms,self.effective_minimal());
            let swell=self.settings.hover_delay_ms>=SWELL_MIN_MS && !instant;
            if !self.open && (self.drag_hot || t - since >= delay) {
                self.open = true;
                let target_h=self.expanded_height();
                self.tune_open(PW,target_h);
                if !instant && self.drag_hot {
                    // 拖入不等缓冲，直接给一点初速度，30 ms 内就能看到形变
                    self.w.vel = self.w.vel.max(600.0);
                    self.h.vel = self.h.vel.max(260.0);
                }
            } else if !self.open {
                if swell {
                    self.w.tune(SWELL_K.0, SWELL_K.1);
                    self.h.tune(SWELL_K.0, SWELL_K.1);
                    // 悬停时轻微胀大：厚度方向胀得多一点（侧边停靠时厚度是宽度）。
                    let (sw,sh)=if self.side(){(SWELL.1,SWELL.0)}else{SWELL};
                    self.w.target = bw * sw;
                    self.h.target = bh * sh;
                } else {
                    // 短等待（或瞬时动效）：保持静止，到点直接用同一条弹簧展开，
                    // 不会出现「鼓一半被拉走」的接力感。
                    self.w.tune(close.0, close.1);
                    self.h.tune(close.0, close.1);
                    self.w.target = bw;
                    self.h.target = bh;
                }
            }
        } else {
            self.hover_since = None;
            if self.open {
                let since = *self.leave_since.get_or_insert(t);
                if close_now || t - since >= LEAVE_DELAY {
                    self.open = false;
                    self.music_volume_open=false;
                    self.leave_since = None;
                    self.tune_close(bw,bh);
                    self.cancel_edit();
                    self.confirm_clear = None;
                }
            } else {
                self.w.tune(close.0, close.1);
                self.h.tune(close.0, close.1);
                self.w.target = bw;
                self.h.target = bh;
            }
        }
        let _ = close_now;
        self.page_height.target=self.expanded_height();
        if self.open {self.h.target=self.page_height.target;}
        self.page_height.step(dt);
        let (prev_w,prev_h)=(self.w.pos,self.h.pos);
        self.w.step(dt);
        self.h.step(dt);
        // 上游 5b3d375：常驻条比展开面板还宽时（如综合监测），宽高各走弹簧会出现
        // 又宽又高的空黑框。宽度改为跟随高度进度一次过渡，收起时反过来。
        if !self.side() && self.position_drag.is_none() && bw > PW + 1.0 {
            let full = self.expanded_height();
            let start = bh * SWELL.1;
            let from = if self.open {bw * SWELL.0} else {bw};
            if self.open || self.h.pos > start + 0.5 {
                let k = ((self.h.pos - start) / (full - start).max(1.0)).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - k) * (1.0 - k);
                let width = lerp(from, PW, ease);
                // 展开时切到更高的页面，不能把已经收窄的宽度重新拉向常驻条。
                self.w.pos = if self.open { width.min(prev_w.max(PW)) } else { width };
                self.w.vel = 0.0;
                self.w.target = if self.open {PW} else {bw};
            }
        }
        // 仅在从外侧越过目标时收住，扩展提示条时不强制跳到目标宽度。
        if !self.open {
            if prev_w>=bw && self.w.pos<bw {self.w.snap(bw);}
            if prev_h>=bh && self.h.pos<bh {self.h.snap(bh);}
        }
        for d in &mut self.dots {
            d.step(dt);
        }
        // [daozai-custom] status_dots 之前只设 target 从不 step，插件页的当前点
        // pos 永远停在 4，切过去不会像内置页那样拉长。
        for d in &mut self.status_dots {
            d.step(dt);
        }
    }
    pub(super) fn shared_header(&mut self, base: &Card, cx: f32, p: f32, reveal: f32, env: &Env, resident_day: Option<&ResidentDay>) {
        let local_cx = cx - base.origin.x;
        let fit=self.resident_fit();
        let fitted=base.scaled(local_cx,15.0,lerp(fit,1.0,p));
        let base=&fitted;
        let lyric=self.island_lyric().map(|(index,_)|index);
        let lyric_alpha=if self.island_lyrics_active() {1.0-smoothstep(0.0,0.35,p)}else{0.0};
        // 提前算好，歌词接管胶囊时也要用它把手机电量留在左侧。
        let resident_battery=self.battery_visible();
        if let Some(galley)=self.island_lyric_layout.clone().filter(|_|lyric_alpha>0.003) {
            let c=base.faded(lyric_alpha);
            let content_width=self.lyric_bar_width()-self.lyric_focus_space();
            let width=self.w.pos.max(content_width);
            let left=local_cx-width/2.0;
            let center_y=BAR_H/2.0;
            // 有手机电量时把封面右移，给最左侧的常驻电量环让出位置。
            let art_left=left+if resident_battery {36.0}else{12.0};
            if let Some((texture,_,_))=&self.music_artwork {
                let [width,height]=texture.resolution();
                let uv_size=if width>height {egui::vec2(height as f32/width as f32,1.0)}else{egui::vec2(1.0,width as f32/height as f32)};
                let uv=Rect::from_center_size(Pos2::new(0.5,0.5),uv_size);
                c.painter.add(egui::epaint::RectShape::filled(c.rect(art_left,center_y-10.0,20.0,20.0),5.0*c.s,Color32::WHITE).with_texture(texture.id(),uv));
            } else {
                c.fill(art_left,center_y-10.0,20.0,20.0,5.0,theme::CARD);
                paint::note(&c,art_left+10.0,center_y,13.0,theme::WHITE);
            }
            let index=lyric.unwrap_or(0);
            let id=egui::Id::unique("island-lyric-line");
            if !self.ly.island_animation_started {
                c.ui.ctx().animate_value_with_time(id,index as f32,0.0);
                self.ly.island_animation_started=true;
            }
            let shown=c.ui.ctx().animate_value_with_time(id,index as f32,0.18);
            let fade=1.0-(index as f32-shown).abs().min(1.0);
            // 歌词通道以岛体中心（吸附时的屏幕中线）为基准居中：
            // galley 左对齐绘制，手动把中心补偿到 local_cx；左侧固定通道是硬边界，
            // 文字再长也不许盖住封面/宠物。测试构建沿用官方坐标。
            let text_w=galley.size().x/c.s;
            let lyric_left=match self.lyric_lane() {
                Some((_,text_left))=>{
                    // 歌词对齐「左侧图标右缘 → 播放条左缘」这段可用区的中点，
                    // 让左右空隙视觉相等。只对齐岛体中心(width/2)会因左侧图标占位
                    // 而让右边空出一大段。播放条中心在 content_width-21、宽约 15.6，
                    // 左缘取 content_width-29 留一点余量。
                    let gap_right=content_width-29.0;
                    let mid=(text_left+gap_right)/2.0;
                    // 右边界用播放条左缘（而非 LANE_RIGHT_PAD），否则中点被夹回去。
                    lyric_centered_left(mid,text_left,gap_right,text_w)
                },
                None=>content_width-LYRIC_BAR_W/2.0,
            };
            // 长歌词横向滚动：句首停留后匀速推进，到尾部停住，换句复位。
            let scroll_offset=self.island_lyric_scroll.map_or(0.0,|scroll|{
                let elapsed=(self.t-self.island_lyric_scroll_start).max(0.0) as f32;
                lyric_scroll_offset(elapsed,scroll.speed,scroll.overflow)/c.s
            });
            let position=c.pos(left+lyric_left-scroll_offset,center_y-galley.size().y/2.0+(1.0-fade)*3.0);
            // 兜底裁剪：超长或异常 galley 一律不许画进左侧固定通道。
            let lyric_c=match self.lyric_lane() {
                Some((_,text_left))=>c.clipped(left+text_left,0.0,(content_width-LANE_RIGHT_PAD-text_left).max(90.0),BAR_H),
                None=>c.clone(),
            };
            let ink=if lyric.is_some(){theme::WHITE}else{theme::GRAY};
            #[cfg(feature="sdk-js")]
            let styled=lyric.zip(self.ly.lyrics.as_ref()).zip(self.plugins.lyrics_surface(true))
                .map(|((i,lyrics),surface)|(i,lyrics,surface))
                .filter(|_| self.settings.island_lyric_style && !self.island_lyric_style_map.is_empty())
                .map(|(i,lyrics,surface)|{
                    crate::lyrics_style::draw(&lyric_c,position,galley.clone(),&self.island_lyric_style_map,
                        &lyrics.lines[i],self.lyric_position(),lyrics.line_end(i,self.player.now.duration as f32),
                        surface,ink,self.player.now.playing,true);
                }).is_some();
            #[cfg(not(feature="sdk-js"))]
            let styled=false;
            if !styled { lyric_c.painter.galley(position,galley,ink); }
            paint::playback_bars(&c,left+content_width-21.0,center_y,self.t,self.player.now.playing,theme::WHITE);
            if self.pomo.running {
                let alpha=smoothstep(0.88,1.0,(width-content_width)/self.lyric_focus_space());
                crate::focus_bar::draw(&c.faded(alpha),left+width-14.0-crate::focus_bar::LYRIC_WIDTH/2.0,center_y,self.t,&self.pomo,self.phase_secs(self.pomo.phase),true);
            }
        }
        if lyric_alpha>=0.997 {
            // 电量常驻：歌词完全接管胶囊时，仍在最左侧保留电量环（本机在左、手机在右）。
            if resident_battery {
                let content_width=self.lyric_bar_width()-self.lyric_focus_space();
                let width=self.w.pos.max(content_width);
                let left=local_cx-width/2.0;
                // 手机电量已迁至「无线设备」页，常驻栏只画本机电量。
                if let Some((pct,chg))=self.battery_rings().0 {
                    paint::battery(&base.faded(1.0),left+20.0,BAR_H/2.0,pct,chg,1.0);
                }
            }
            return;
        }
        let header=base.faded(1.0-lyric_alpha);
        let base=&header;
        let m = anim::ease_in_out(smoothstep(0.0, 0.85, p));
        let clock = self.settings.clock_text(&env.clock);
        let show_battery=resident_battery;
        let pc_ring=self.battery_rings().0;

        // 顶栏终点布局：[电池][日期][时钟] 作为一组整体居中
        let date_w = base.text_w(&env.date, size::DATE, W::Regular);
        let clock_w = paint::clock_width(base,&clock,size::CLOCK);
        let battery_space=if show_battery {24.0}else{0.0};
        let group = battery_space + date_w + 8.0 + clock_w;
        // 顶栏为图钉/右侧操作让位：直接过渡实际位移，避免等边界追上后再挤动文字。
        let (left,right,narrow)=match self.page {
            SHELF_PAGE=>(124.0,308.0-self.header_music_shift(),true),
            CALENDAR_PAGE=>(155.0,352.0-self.header_music_shift(),true),
            WEATHER_PAGE|QUOTA_PAGE=>(85.0,300.0-self.header_music_shift(),true),
            _=>(0.0,PW,false),
        };
        let ctx=base.ui.ctx();
        let target_fit=((right-left)/group).min(1.0);
        let target_x=(local_cx-group*target_fit/2.0+if show_battery {6.0}else{0.0}).min(right-group*target_fit).max(left);
        // 只有图钉让位的窄页需要平滑过渡；普通页保持即时布局，避免电量开关后
        // 单帧内动画未收敛、看起来像没有释放占位。
        let fit=if narrow {ctx.animate_value_with_time(egui::Id::unique("header-clock-fit"),target_fit,0.18)}else{target_fit};
        let gx=if narrow {ctx.animate_value_with_time(egui::Id::unique("header-clock-x"),target_x,0.18)}else{target_x};
        let hb = (gx + 8.5*fit, 18.6);
        let hd = gx + battery_space*fit;
        let hc = hd + (date_w + 8.0)*fit;
        // 药丸起点布局
        let has_music=self.player.now.is_island_media();
        let layout=self.resident.current();
        let pb=(local_cx+layout.x[bar::BATTERY].unwrap_or(0.0),15.0);
        let pcx=layout.x[bar::CLOCK].map_or(hc,|x|{
            let width=if resident_day.is_some(){layout.widths[bar::CLOCK]}else{
                paint::clock_width(base,&clock,size::PILL_CLOCK)
            };
            local_cx+x-width/2.0
        });

        if self.effective_minimal() && self.notification_bell().is_none() && p < 0.02 { return; }
        // 电池：位置/大小连续插值
        let bk = lerp(1.0, 0.8*fit, m);
        let bpos = (lerp(pb.0, hb.0, m), lerp(pb.1, hb.1, m));
        if show_battery {
            let alpha=lerp(layout.clearance(bar::BATTERY),1.0,m);
            if let Some((pct,chg))=pc_ring {paint::battery(&base.faded(alpha),bpos.0,bpos.1,pct,chg,bk);}
        }

        // 时钟：两个字号沿同一路径交叉淡化，避免逐帧换字号
        let cpos = (lerp(pcx, hc, m), lerp(21.0, 23.0, m));
        let clock_clearance=if resident_day.is_some(){layout.date_group_clearance()}else{layout.clearance(bar::CLOCK)};
        let a_pill = (1.0 - smoothstep(0.25, 0.6, m)) * clock_clearance;
        let a_head = smoothstep(0.35, 0.75, m);
        if self.settings.show_clock && a_pill > 0.0 {
            paint::clock(&base.faded(a_pill),cpos.0,cpos.1,&clock,size::PILL_CLOCK);
        }
        if a_head > 0.0 {
            paint::clock(&base.faded(a_head),cpos.0,cpos.1-0.5,&clock,size::CLOCK*fit);
        }
        // 日期随内容淡入，从药丸方向轻轻滑出
        if reveal > 0.0 {
            base.faded(reveal).text(hd + (1.0 - reveal) * 10.0, 22.5, &env.date, size::DATE*fit, W::Regular, Color32::from_rgb(210, 210, 214), H::Left);
        }
        if self.open && reveal>0.95 && p>0.98 && !self.is_editing() && !self.drag_hot {
            if let Some(screen)=env.screen {
                // 中间的日期时间区不占用两侧的新增、刷新和设置按钮。
                let left=hd.max(150.0).max(left);let right=(hc+clock_w*fit).min(303.0).min(right);
                if right>left {
                    // Windows 没有「抓手」光标，Grab 会变成四向箭头；保持普通箭头，改用岛体内的把手提示。
                    let response=base.hit_drag(left,4.0,right-left,26.0,"island-position").on_hover_text(crate::t!("app.drag_to_move"));
                    let (_,press)=base.hover_t(&response);
                    // 停留才显现：划过（< 0.3 s）什么都不出现；先露出把手，再慢慢浮起底色；按下立即到位，移开快速淡出。
                    let dwell=(if response.hovered() {self.t-*self.grip_hover_since.get_or_insert(self.t)}else{self.grip_hover_since=None;0.0}) as f32;
                    if response.hovered() && dwell<1.2 {base.ui.ctx().request_repaint();}
                    let ctx=base.ui.ctx();
                    let grip_in=ctx.animate_value_with_time(response.id.with("grip"),smoothstep(0.30,0.65,dwell),0.12);
                    let fill_in=ctx.animate_value_with_time(response.id.with("grip-fill"),smoothstep(0.50,1.00,dwell),0.12);
                    let (grip_in,fill_in)=(grip_in.max(press),fill_in.max(press));
                    if grip_in>0.003 {
                        let pad=6.0;
                        let (x,w)=(left-pad,right-left+pad*2.0);
                        if fill_in>0.003 {base.fill(x,5.0,w,26.0,13.0,Color32::from_white_alpha((fill_in*7.0+press*12.0) as u8));}
                        let grip=lerp(14.0,22.0,press)*lerp(0.5,1.0,grip_in);
                        base.fill(x+w/2.0-grip/2.0,7.5,grip,2.6,1.3,Color32::from_white_alpha((grip_in*60.0+press*60.0) as u8));
                    }
                    // 开始移动立即拿起；原地按住片刻也会拿起，先给反馈再移动。
                    let held=response.is_pointer_button_down_on() && base.ui.input(|i|i.pointer.primary_down() && i.pointer.press_start_time().is_some_and(|at|i.time-at>=LIFT_HOLD));
                    if response.is_pointer_button_down_on() {base.ui.ctx().request_repaint();}
                    if response.drag_started_by(egui::PointerButton::Primary) || held {
                        if let Some(start)=base.ui.input(|i|i.pointer.press_origin()) {self.start_position_drag(start,screen);}
                    }
                }
            }
        }
        if has_music && (p>0.1 || layout.x[bar::MUSIC].is_some()) {
            let x=lerp(local_cx+layout.x[bar::MUSIC].unwrap_or(0.0),367.0-self.header_music_shift(),m);
            let y=lerp(15.0,18.0,m);
            let video=self.video_page();
            if video {
                // 展开时淡出，让位给视频展开页；收起态才显示标题、来源和进度。
                let a=1.0-smoothstep(0.15,0.55,m);
                if a>0.01 {self.draw_video_pill(&base.faded(a),x,y);}
            } else {
                paint::playback_bars(base,x,y,self.t,self.player.now.playing,theme::WHITE);
            }
            // 收起态不注册命中区；已经停在音乐/视频页时也不需要「返回本页」热区，
            // 否则展开页右上角的标签/留白会被 show_page(0) 接管，强制展开 4 秒后再收起。
            if self.open && reveal>0.6 && self.page!=0 {
                let hit=if video {base.hit(x-VIDEO_HIT_W/2.0,y-14.0,VIDEO_HIT_W,34.0,"header-music")}
                        else {base.hit(x-13.0,y-14.0,26.0,28.0,"header-music")};
                if hit.on_hover_text(if self.settings.visible_pages[0]{
                        if video{"返回网页视频页"}else{"返回音乐播放页"}}else{"打开音乐设置"})
                    .on_hover_cursor(egui::CursorIcon::PointingHand).clicked(){self.show_page(0);}            }
        }
        let compact_alpha=1.0-smoothstep(0.0,0.22,p);
        // [daozai-custom] 对齐上游 v0.6.74：收起态在时钟后画常驻日期组。
        let date_alpha=compact_alpha*clock_clearance;
        if date_alpha>0.004 {
            if let Some(day)=resident_day {
                day.draw_after_clock(&base.faded(date_alpha),pcx,self.settings.show_clock.then_some(clock.as_str()));
            }
        }
        if !self.compact_notices()&&p<0.1 {
            if let (Some(at),Some(x))=(self.notification_bell(),layout.x[bar::BELL]){
                let x=local_cx+x;paint::bell(&base.scaled_static(x,14.0,1.2),x,14.0,theme::WHITE,paint::bell_swing(self.t-at));
                base.circle(x+4.0,9.5,2.0,Color32::from_rgb(255,72,72));
                if self.module_on(MAIL_PAGE)&&base.hit(x-14.0,3.0,28.0,25.0,"bell-mail").clicked(){self.show_page(MAIL_PAGE);}
            }
        }
        if compact_alpha>0.004 {
            let c=base.faded(compact_alpha);let c=if compact_alpha<0.8{c.ghost()}else{c};
            self.draw_quota_bar(&c,local_cx,&layout);
            if let Some(x)=layout.x[bar::PERFORMANCE] { self.performance_bar(&c,local_cx+x); }
            self.draw_wireless_bar(&c,local_cx,&layout);
            if let Some(x)=layout.x[bar::WEATHER] { self.draw_pill_weather(&c,local_cx+x,&layout); }
            #[cfg(feature="sdk-js")]
            {
                let theme = self.pinned_canvas_theme();
                let mut clicked = None;
                for (index, (slot, display)) in layout.pinned_slots().zip(&self.pinned_displays).enumerate() {
                    if let Some(x) = layout.x[slot] {
                        let x = local_cx + x;
                        let width = layout.widths[slot];
                        if c.live && c.rect(x - width / 2.0, 4.0, width, 22.0).intersect(c.painter.clip_rect()).is_positive() {
                            self.visible_plugin_pins.push(index);
                        }
                        let (click, repaint_after, animating) =
                            display.draw(&c, x, 15.0, width, false, theme);
                        self.pinned_frame.include(repaint_after, animating);
                        if let Some(primary) = click {
                            clicked = Some((display.plugin.clone(),primary));
                        }
                    }
                }
                if let Some((id,primary))=clicked { self.click_pinned(c.ui.ctx(),&id,primary); }
            }
        }
        if self.pomo.running && compact_alpha>0.004 {
            crate::focus_bar::draw(&base.faded(compact_alpha),local_cx+layout.x[bar::FOCUS].unwrap(),15.0,self.t,&self.pomo,self.phase_secs(self.pomo.phase),false);
        }
        // 状态总线：最多 3 条。每条都必须有图标——圆环画在中心，胶囊画在内部最前面。
        // 胶囊底色按显示顺序统一用淡色透明红/绿/蓝；状态色只留给进度条与进度环。
        if let Some(slot)=layout.status {
            if let Some(center)=layout.x[slot] {
                let statuses=self.statuses_for_render().to_vec();
                if compact_alpha>0.004 && !statuses.is_empty() {
                    let c=base.faded(compact_alpha);
                    let total=layout.widths[slot];
                    let mut x=local_cx+center-total/2.0;
                    // 形态与宽度都由预算决定：宽度够→胶囊，不够→降级圆环。
                    let (render_widths,render_rings)=Self::status_render_modes(&statuses,total);
                    for (idx,status) in statuses.iter().take(3).enumerate() {
                        let w=render_widths[idx];
                        let tone=crate::extras::status_color(&status.color);
                        // 暂停只改变进度环颜色；中心图标保持原来的色调。
                        let ring_tone=if status.paused {crate::extras::status_color("amber")}else{tone};
                        let progress=status.progress.filter(|v|v.is_finite())
                            .map(|v|v.clamp(0.0,1.0) as f32);
                        let mut icon_tex=if status.icon.is_empty() {None} else {
                            self.status_icons.borrow_mut()
                                .get(c.ui.ctx(),std::path::Path::new(&status.icon))
                                .and_then(|p|p.image)
                        };
                        if icon_tex.is_none() { icon_tex = self.status_app_icon(c.ui.ctx(), &status.app); }
                        let glyph=status.glyph();
                        let tip=if status.detail.is_empty() {status.text.clone()}
                            else {format!("{}\n{}",status.text,status.detail)};
                        if render_rings[idx] {
                            let cx=x+w/2.0;
                            let (cy,r,stroke)=(15.0,7.0,2.0);
                            c.ring(cx,cy,r,stroke,ring_tone);
                            if let Some(p)=progress.filter(|p|*p>0.0) {
                                let start=-std::f32::consts::FRAC_PI_2;
                                c.arc(cx,cy,r,start,start+std::f32::consts::TAU*p,stroke,ring_tone);
                            }
                            // 环中心恒是图标：外部贴图优先，否则用内建矢量图标。
                            if let Some(tex)=icon_tex {
                                let uv=Rect::from_min_max(Pos2::ZERO,Pos2::new(1.0,1.0));
                                c.painter.add(egui::epaint::RectShape::filled(
                                    c.rect(cx-5.0,cy-5.0,10.0,10.0),2.5*c.s,Color32::WHITE).with_texture(tex.id(),uv));
                            } else {
                                crate::paint::status_glyph(&c,glyph,cx,cy,9.0,ring_tone);
                            }
                            // 多任务计数挪到环外右下角，不再占住中心图标。
                            if let Some(n)=status.badge.filter(|n|*n>1) {
                                let (bx,by)=(cx+7.0,cy+7.0);
                                c.circle(bx,by,5.0,Color32::from_rgba_unmultiplied(24,27,33,230));
                                c.centered_text(bx,by,&n.to_string(),7.5,W::Bold,theme::WHITE,H::Center);
                            }
                            let hit=c.hit(x,5.0,w,20.0,("status-ring",status.key()));
                            if status.click=="action:agent-approval" && hit.clicked() { self.open_approval_panel(); }
                            let _=crate::quota_ui::bar_tooltip(hit,tip);
                        } else {
                            // 胶囊整体缩小 1/3：深色衬底保证浅色壁纸上白字可读，上面叠淡色透明底色。
                            let (cy,ch,cr)=(15.0,15.0,7.5);
                            let top=cy-ch/2.0;
                            let shade=if self.glassy() {
                                if self.liquid_k>0.5 {152u8}else{116u8}
                            } else {205u8};
                            c.fill(x,top,w,ch,cr,Color32::from_rgba_unmultiplied(24,27,33,shade));
                            c.fill(x,top,w,ch,cr,Self::status_chip_tint(idx));
                            // 进度不再画底部细条，而是按百分比从左往右慢慢填满整颗胶囊。
                            if let Some(p)=progress.filter(|p|*p>0.0) {
                                let fillc=c.clipped(x,top,(w*p).max(1.0),ch);
                                fillc.fill(x,top,w,ch,cr,tone);
                            }
                            // 图标固定在胶囊内部最前面，后面才是内容；字号与笔画同步收细。
                            if let Some(tex)=icon_tex {
                                let uv=Rect::from_min_max(Pos2::ZERO,Pos2::new(1.0,1.0));
                                c.painter.add(egui::epaint::RectShape::filled(
                                    c.rect(x+4.0,cy-4.5,9.0,9.0),2.5*c.s,Color32::WHITE).with_texture(tex.id(),uv));
                            } else {
                                crate::paint::status_glyph(&c,glyph,x+8.5,cy,9.0,theme::WHITE);
                            }
                            let label=c.fit(&status.text,8.5,W::Regular,(w-18.0).max(14.0));
                            c.centered_text(x+15.0,cy,&label,8.5,W::Regular,theme::WHITE,H::Left);
                            let hit=c.hit(x,top,w,ch,("status-chip",status.key()));
                            if status.click=="action:agent-approval" && hit.clicked() { self.open_approval_panel(); }
                            let _=crate::quota_ui::bar_tooltip(hit,tip);
                        }
                        x+=w+6.0;
                    }
                }
            }        }
    }
    /// 常驻内容：顶部停靠走共享元素过渡（药丸里的电池、时钟飞到顶栏）；
    /// 左右停靠时竖排内容随展开淡出，顶栏随面板内容淡入。
    pub(super) fn resident_header(&mut self, base: &Card, panel: Rect, cx: f32, p: f32, reveal: f32, env: &Env, resident_day: Option<&ResidentDay>) {
        if !self.side() {self.shared_header(base,cx,p,reveal,env,resident_day);return;}
        let bar_alpha=1.0-smoothstep(0.0,0.3,p);
        let minimal=self.effective_minimal()&&self.notification_bell().is_none();
        if bar_alpha>0.004 && !minimal {
            let c=base.shifted(panel.min.x-base.origin.x,panel.min.y-base.origin.y).faded(bar_alpha);
            let c=if bar_alpha<0.8 {c.ghost()} else {c};
            self.side_bar(&c,panel.width(),panel.height(),env,resident_day);
        }
        if reveal>0.004 {self.shared_header(&base.faded(reveal),base.origin.x+PW/2.0,1.0,reveal,env,resident_day);}
    }
    // ---------------------------------------------------------------
    // 面板主体：页标题 + 页面（带切页过渡）+ 翻页箭头 + 页码豆
    // ---------------------------------------------------------------
    /// 从状态胶囊点击 / 新审批请求进入岛内审批面板。
    pub(crate) fn open_approval_panel(&mut self) {
        self.approval_open = true;
        self.expand_page();
        self.forced_open_until = self.t + 30.0;
    }

    /// 岛内审批页。参考 BrimDeck 源码 `MainWindow.Notices.cs`：
    /// 左栏是当前请求的详情与主要按钮，右栏是待处理列表；额外建议收进「更多」。
    fn approval_panel(&mut self, c: &Card) {
        use crate::agent_approval::{Agent, Decision, QuestionAnswer};
        c.fill(0.0, 36.0, PW, (self.expanded_height() - 36.0).max(0.0), 12.0,
            Color32::from_rgba_unmultiplied(24, 27, 33, 205));
        let close = c.hit(374.0, 8.0, 26.0, 26.0, "approval-close");
        c.text(387.0, 22.0, "×", 18.0, W::Bold, theme::WHITE, H::Center);
        if close.clicked() { self.approval_open = false; return; }
        c.text(42.0, 26.0, crate::t!("appr.ai_tool_approval"), size::TITLE, W::Bold, theme::WHITE, H::Left);
        let Some(service) = crate::agent_approval::service() else {
            c.text(42.0, 72.0, crate::t!("appr.approval_service_not_running"), 11.0, W::Regular, theme::GRAY, H::Left);
            return;
        };
        let pending = service.pending();
        let questions = service.pending_questions();
        if pending.is_empty() && questions.is_empty() {
            self.approval_open = false;
            c.text(42.0, 72.0, crate::t!("appr.no_pending_approvals"), 11.0, W::Regular, theme::GRAY, H::Left);
            return;
        }
        let card = Color32::from_rgba_unmultiplied(42, 44, 49, 235);

        if !pending.is_empty() {
            self.approval_selected = self.approval_selected.min(pending.len() - 1);
            let selected = self.approval_selected;
            let req = &pending[selected];
            let agent = match req.agent {
                Agent::ClaudeCode => "Claude Code", Agent::Codex => "Codex", Agent::WorkBuddy => "WorkBuddy",
            };

            // 左栏：当前请求详情。
            c.fill(42.0, 52.0, 208.0, 58.0, 10.0, card);
            c.text(52.0, 64.0, agent, 10.0, W::Semibold, theme::WHITE, H::Left);
            let tool = c.fit(&req.tool_name, 9.5, W::Regular, 90.0);
            c.text(150.0, 64.0, &tool, 9.5, W::Regular, theme::GRAY, H::Left);
            c.text(52.0, 80.0, &req.title, 10.0, W::Semibold, theme::WHITE, H::Left);
            let code = c.fit(&req.code, 9.0, W::Regular, 188.0);
            c.text(52.0, 95.0, &code, 9.0, W::Regular, theme::GRAY, H::Left);

            // 右栏：待处理列表，点一行切换左栏详情。
            c.fill(258.0, 52.0, 120.0, 176.0, 10.0, card);
            c.text(268.0, 62.0, crate::t!("appr.pending"), 9.0, W::Bold, theme::GRAY, H::Left);
            for (i, item) in pending.iter().take(5).enumerate() {
                let ry = 78.0 + i as f32 * 29.0;
                if i == selected {
                    c.fill(264.0, ry - 3.0, 108.0, 26.0, 6.0, Color32::from_white_alpha(28));
                }
                let item_agent = match item.agent {
                    Agent::ClaudeCode => "Claude", Agent::Codex => "Codex", Agent::WorkBuddy => "WorkBuddy",
                };
                c.text(268.0, ry, item_agent, 8.5, W::Semibold,
                    if i == selected { theme::WHITE } else { theme::GRAY }, H::Left);
                let item_summary = c.fit(&item.summary, 8.5, W::Regular, 98.0);
                c.text(268.0, ry + 11.0, &item_summary, 8.5, W::Regular, theme::GRAY, H::Left);
                if c.hit(264.0, ry - 3.0, 108.0, 26.0, &format!("approval-pick-{}-{}", req.id, i)).clicked() {
                    self.approval_selected = i;
                    self.approval_more_open = false;
                }
            }

            // 主按钮行：次要动作在左，主「允许」在右，和 BrimDeck 一致。
            let mut extra: Vec<(String, Decision, bool)> = Vec::new();
            for (i, suggestion) in req.suggestions.iter().enumerate().take(2) {
                extra.push((suggestion.label.clone(), Decision::Always(i), false));
            }
            if req.holds {
                extra.push((crate::t!("appr.handle_in_agent", agent = agent), Decision::Terminal, false));
            }
            // 注意：capsule 要逻辑坐标；不能直接拿 hit.rect（屏幕坐标）再画一遍，否则按钮会整体右移。
            let mut deny = false;
            let mut toggle_more = false;
            let mut allow = false;
            let (r, b) = crate::paint::capsule(c, 42.0, 184.0, 52.0, 22.0,
                &format!("approval-deny-{}", req.id), theme::BTN, theme::BTN_HOVER);
            b.text(68.0, 199.4, crate::t!("appr.deny"), 9.5, W::Semibold, theme::WHITE, H::Center);
            deny |= r.clicked();
            let (r, b) = crate::paint::capsule(c, 102.0, 184.0, 58.0, 22.0,
                &format!("approval-more-{}", req.id), theme::BTN, theme::BTN_HOVER);
            b.text(131.0, 199.4, crate::t!("appr.more"), 9.5, W::Semibold, theme::WHITE, H::Center);
            toggle_more |= r.clicked();
            let (r, b) = crate::paint::capsule(c, 170.0, 184.0, 80.0, 22.0,
                &format!("approval-allow-{}", req.id), theme::WHITE, Color32::from_white_alpha(230));
            b.text(210.0, 199.4, crate::t!("appr.allow"), 9.5, W::Semibold,
                Color32::from_rgb(24, 27, 33), H::Center);
            allow |= r.clicked();

            if self.approval_more_open && !extra.is_empty() {
                if let Some(decision) = self.draw_approval_buttons(c, 42.0, 208.0, &extra, 118.0, &format!("approval-extra-{}", req.id)) {
                    let id = req.id;
                    service.decide(id, decision);
                    self.approval_selected = 0; self.approval_more_open = false;
                    if service.pending().is_empty() && service.pending_questions().is_empty() { self.approval_open = false; }
                    return;
                }
            }
            if deny {
                let id = req.id;
                service.decide(id, Decision::Deny);
                self.approval_selected = 0; self.approval_more_open = false;
                if service.pending().is_empty() && service.pending_questions().is_empty() { self.approval_open = false; }
                return;
            }
            if toggle_more { self.approval_more_open = !self.approval_more_open; }
            if allow {
                let id = req.id;
                service.decide(id, Decision::Allow);
                self.approval_selected = 0; self.approval_more_open = false;
                if service.pending().is_empty() && service.pending_questions().is_empty() { self.approval_open = false; }
            }
            return;
        }

        if let Some(req) = questions.first() {
            if let Some(q) = req.questions.first() {
                c.fill(42.0, 52.0, 336.0, 64.0, 10.0, card);
                c.text(54.0, 65.0, crate::t!("appr.ai_tool_question"), 10.5, W::Semibold, theme::WHITE, H::Left);
                if let Some(header) = &q.header {
                    c.text(54.0, 81.0, header, 10.0, W::Regular, theme::GRAY, H::Left);
                }
                let prompt = c.fit(&q.prompt, 10.0, W::Regular, 310.0);
                c.text(54.0, 97.0, &prompt, 10.0, W::Regular, theme::WHITE, H::Left);
                let mut x = 42.0;
                for (i, opt) in q.options.iter().take(3).enumerate() {
                    let w = (opt.label.chars().count() as f32 * 7.2 + 16.0).clamp(52.0, 150.0);
                    let (r, b) = crate::paint::capsule(c, x, 124.0, w, 22.0,
                        &format!("question-{}-{}", req.id, i),
                        if i == 0 { theme::WHITE } else { theme::BTN },
                        if i == 0 { Color32::from_white_alpha(230) } else { theme::BTN_HOVER });
                    let ink = if i == 0 { Color32::from_rgb(24, 27, 33) } else { theme::WHITE };
                    let fitted = c.fit(&opt.label, 10.0, W::Semibold, w - 10.0);
                    b.text(x + w / 2.0, 139.4, &fitted, 10.0, W::Semibold, ink, H::Center);
                    if r.clicked() {
                        service.answer_question(req.id, vec![QuestionAnswer { id: q.id.clone(), keys: vec![opt.key.clone()], text: String::new() }]);
                        if service.pending().is_empty() && service.pending_questions().is_empty() { self.approval_open = false; }
                    }
                    x += w + 8.0;
                }
                if q.allow_other {
                    let (r, b) = crate::paint::capsule(c, x, 124.0, 58.0, 22.0,
                        &format!("question-other-{}", req.id), theme::BTN, theme::BTN_HOVER);
                    b.text(x + 29.0, 139.4, crate::t!("appr.custom"), 10.0, W::Semibold, theme::WHITE, H::Center);
                    if r.clicked() { self.approval_answer_open = true; }
                }
                if self.approval_answer_open {
                    let pos = c.pos(42.0, 154.0);
                    let mut send = false;
                    egui::Window::new(crate::t!("appr.custom_answer")).collapsible(false).resizable(false).fixed_pos(pos)
                        .show(c.ui.ctx(), |ui| {
                            ui.text_edit_singleline(&mut self.approval_answer_buf);
                            send = ui.button(crate::t!("appr.send")).clicked();
                        });
                    if send && !self.approval_answer_buf.trim().is_empty() {
                        service.answer_question(req.id, vec![QuestionAnswer { id: q.id.clone(), keys: Vec::new(), text: self.approval_answer_buf.trim().to_owned() }]);
                        self.approval_answer_buf.clear(); self.approval_answer_open = false;
                        if service.pending().is_empty() && service.pending_questions().is_empty() { self.approval_open = false; }
                    }
                }
            }
        }
    }

    /// 额外动作按钮：主按钮白底深字，次按钮深灰底白字，在给定宽度内自动换行。
    fn draw_approval_buttons(
        &self, c: &Card, x: f32, max_w: f32, choices: &[(String, crate::agent_approval::Decision, bool)], y: f32, id_prefix: &str,
    ) -> Option<crate::agent_approval::Decision> {
        use crate::agent_approval::Decision;
        let mut clicked: Option<Decision> = None;
        let packed: Vec<(&str, Decision, f32)> = choices.iter().map(|(label, decision, _)| {
            let w = (label.chars().count() as f32 * 7.2 + 16.0).clamp(52.0, max_w);
            (label.as_str(), *decision, w)
        }).collect();
        let mut by = y;
        for (j, (label, decision, w)) in packed.iter().enumerate() {
            let (r, b) = crate::paint::capsule(c, x, by, *w, 22.0, &format!("{}-{}", id_prefix, j),
                theme::BTN, theme::BTN_HOVER);
            let fitted = c.fit(label, 9.5, W::Semibold, *w - 10.0);
            b.text(x + *w / 2.0, by + 15.4, &fitted, 9.5, W::Semibold, theme::WHITE, H::Center);
            if r.clicked() { clicked = Some(*decision); }
            by += 28.0;
        }
        clicked
    }

    /// BrimDeck 风格分类通知页：全部 / 应用 / Agent / 邮箱。
    fn notifications_page(&mut self, c: &Card) {
        let close = c.hit(374.0, 8.0, 26.0, 26.0, "notices-close");
        c.text(387.0, 22.0, "×", 18.0, W::Bold, theme::WHITE, H::Center);
        if close.clicked() { self.notifications_open = false; return; }
        c.text(42.0, 26.0, crate::t!("appr.notifications"), size::TITLE, W::Bold, theme::WHITE, H::Left);
        let tabs = [crate::t!("appr.all"), crate::t!("appr.apps"), "Agent", crate::t!("appr.mail")];
        let mut x = 42.0;
        for (i, label) in tabs.iter().enumerate() {
            let active = self.notifications_tab as usize == i;
            let w = if i == 2 { 62.0 } else { 52.0 };
            let (r, b) = crate::paint::capsule(c, x, 42.0, w, 20.0, &format!("notices-tab-{i}"),
                if active { theme::WHITE } else { theme::BTN },
                if active { Color32::from_white_alpha(230) } else { theme::BTN_HOVER });
            let ink = if active { Color32::from_rgb(24, 27, 33) } else { theme::WHITE };
            b.text(x + w / 2.0, 55.8, label, 9.5, W::Semibold, ink, H::Center);
            if r.clicked() { self.notifications_tab = i as u8; self.notifications_scroll = 0; }
            x += w + 7.0;
        }

        type Row = (u8, String, String, String);
        let mut rows: Vec<Row> = Vec::new();
        let tab = self.notifications_tab;
        if tab == 0 || tab == 1 {
            for (at, title, body) in crate::extras::notice_history().into_iter().rev().take(30) {
                rows.push((1, title, body, at));
            }
        }
        if tab == 0 || tab == 2 {
            // 待处理审批优先出现在通知页最前，点击可重新打开岛内审批页。
            if let Some(service) = crate::agent_approval::service() {
                for req in service.pending() {
                    rows.push((4, crate::t!("appr.awaiting_approval_tool", tool = req.tool_name), req.summary.clone(), String::new()));
                }
                for req in service.pending_questions() {
                    rows.push((4, crate::t!("appr.awaiting_answer").to_owned(), req.questions.first().map(|q| q.prompt.clone()).unwrap_or_default(), String::new()));
                }
            }
            for status in self.statuses_for_render().iter().take(3) {
                rows.push((2, status.text.clone(), status.detail.clone(), String::new()));
            }
        }
        if tab == 0 || tab == 3 {
            for item in self.mail.recent.iter().take(12) {
                rows.push((3, item.subject.clone(), item.from.clone(), item.time.clone()));
            }
        }
        if rows.is_empty() {
            c.text(42.0, 88.0, crate::t!("appr.no_notifications"), 11.0, W::Regular, theme::GRAY, H::Left);
            return;
        }
        let visible = 4usize;
        self.notifications_scroll = self.notifications_scroll.min(rows.len().saturating_sub(visible));
        for (i, (kind, title, body, time)) in rows.iter().skip(self.notifications_scroll).take(visible).enumerate() {
            let y = 72.0 + i as f32 * 42.0;
            c.fill(42.0, y, 336.0, 38.0, 7.0, Color32::from_rgba_unmultiplied(38, 40, 44, 235));
            let (tag, color) = match kind {
                1 => (crate::t!("appr.apps"), theme::BLUE),
                2 => ("Agent", Color32::from_rgb(255, 178, 72)),
                4 => (crate::t!("appr.approval_tag"), Color32::from_rgb(255, 116, 116)),
                _ => (crate::t!("appr.mail"), Color32::from_rgb(120, 210, 160)),
            };
            c.text(50.0, y + 10.0, tag, 8.5, W::Bold, color, H::Left);
            // 标题给时间留出右侧空间，避免长邮件主题压到时间上。
            let title_text = c.fit(title, 9.0, W::Semibold, 205.0);
            c.text(82.0, y + 10.0, &title_text, 9.0, W::Semibold, theme::WHITE, H::Left);
            if !time.is_empty() {
                let time_text = c.fit(time, 8.5, W::Regular, 58.0);
                c.text(348.0, y + 10.0, &time_text, 8.5, W::Regular, theme::GRAY, H::Right);
            }
            let body_text = c.fit(body, 9.0, W::Regular, 290.0);
            c.text(82.0, y + 25.0, &body_text, 9.0, W::Regular, theme::GRAY, H::Left);
            let row_hit = c.hit(42.0, y, 336.0, 38.0, &format!("notice-row-{}-{i}", self.notifications_tab));
            if row_hit.clicked() && *kind == 4 {
                self.notifications_open = false;
                self.approval_open = true;
            }
        }
        if rows.len() > visible {
            let track_y = 72.0; let track_h = 164.0;
            c.fill(382.0, track_y, 4.0, track_h, 2.0, Color32::from_white_alpha(28));
            let max_scroll = rows.len().saturating_sub(visible).max(1);
            let thumb_h = (track_h * visible as f32 / rows.len() as f32).max(18.0);
            let thumb_y = track_y + (track_h - thumb_h) * self.notifications_scroll as f32 / max_scroll as f32;
            c.fill(382.0, thumb_y, 4.0, thumb_h, 2.0, Color32::from_white_alpha(150));
            let from = self.notifications_scroll + 1;
            let to = (self.notifications_scroll + visible).min(rows.len());
            // 放在分类标签栏右侧，避免压住最后一条通知。
            c.text(378.0, 55.0,
                &crate::t!("appr.notices_range", from = from, to = to, total = rows.len()),
                8.0, W::Regular, theme::GRAY, H::Right);
        }
    }

    pub(super) fn panel_body(&mut self, c: &Card, env: &Env, cmds: &mut Vec<Cmd>) {
        if self.approval_open { self.approval_panel(c); return; }
        if self.notifications_open { self.notifications_page(c); return; }
        // 放到 x=278：避开音乐快捷按钮(339/367)、置物架(319/330)、设置齿轮(394)的既有测试点击点。
        let notices=c.hit(264.0,4.0,28.0,28.0,"page-notices").on_hover_text(crate::t!("appr.view_notifications"));
        let (nh,_np)=c.hover_t(&notices);
        c.circle(278.0,18.0,13.0,Color32::from_white_alpha((nh*24.0) as u8));
        paint::bell(&c,278.0,18.0,theme::WHITE,0.0);
        if crate::agent_approval::service().is_some_and(|svc| !svc.pending().is_empty() || !svc.pending_questions().is_empty()) {
            c.circle(374.0, 10.0, 4.0, Color32::from_rgb(255, 90, 90));
        }
        if notices.clicked(){self.notifications_open=true;self.notifications_tab=0;self.notifications_scroll=0;}
        let (gear_rect,gear_r)=crate::core::ctl_layout::static_geom(Ctl::Gear).expect("gear geometry");
        let (gx,gy)=(gear_rect.center().x,gear_rect.center().y);
        let settings=c.hit(gx-14.0,gy-14.0,28.0,28.0,"page-settings").on_hover_text(format!("打开{}设置窗口",self.navigation_page_name(self.page)));
        let (hover,_press)=c.hover_t(&settings);
        // 齿轮：几何来自 ctl_layout；底板（玻璃 GPU 透镜 / 矢量预览圆盘 / 普通 hover 圆底）交给控件套件，
        // 图标与底板一起走弹簧缩放；普通前景（玻璃透镜/foreground=skin 材质）图标随悬停提亮。
        let kit=self.controls();
        let gear_s=kit.scale(Ctl::Gear);
        kit.disc(c, gx, gy, Ctl::Gear, &settings, paint::DiscStyle {
            radius: gear_r, preview: (0.12, 0.72), active: true, gpu_hover: None,
            flat: paint::DiscFlat::HoverRing { r: gear_r, alpha: 24.0 },
        });
        let gear_ink=if kit.is_glass() {theme::WHITE} else {paint::mix(theme::GRAY,theme::WHITE,hover)};
        paint::gear(&c.scaled(gx,gy,0.8*gear_s),gx,gy,gear_ink);
        if settings.clicked(){self.open_page_settings(self.page);}
        if self.subpage==Some(self.page) {
            c.text(15.0,25.0,"‹",19.0,W::Bold,theme::WHITE,H::Left);
            // 健康提醒设置沿用主页的标题 + 喝水/久坐切换，切到哪边就设置哪边。
            if self.page==2 && self.health_time {c.text(31.0,25.0,"提醒时段",size::TITLE,W::Bold,theme::WHITE,H::Left);}
            else if self.page==2 {let sv=self.sit_view_t.pos.clamp(0.0,1.0);self.health_tabs(c,31.0,sv);}
            else {c.text(37.0,25.0,"专注设置",size::TITLE,W::Bold,theme::WHITE,H::Left);}
            // 「提醒时段」二级页的返回先回到健康提醒设置，再退出设置。
            if c.hit(9.0,7.0,28.0,23.0,"subpage-back").clicked(){
                if self.page==2 && self.health_time {self.health_time=false;} else {self.subpage=None;self.settings_editing=false;}
            }
            // 岛内设置页不翻页：残留的左右箭头会盖在设置内容上（用户反馈）。
            self.page_settings(c);return;
        }
        let e = self.page_e();
        let in_tx = e < PAGE_TURN_DURATION && self.page_from != self.page;
        if in_tx {
            // 两页共用一条淡入淡出曲线，避免正文同时过暗。
            let old_a = self.page_outgoing_opacity(e);
            let new_a = 1.0 - old_a;
            if old_a > 0.0 {
                let oc = c.faded(old_a).ghost();
                let old_header = c.faded(self.page_outgoing_title_opacity(e)).ghost();
                self.page_title(self.page_from, &old_header);
                // 旧页控件走矢量玻璃（ctl_on_gpu 对 old_page_render 返回 false），
                // 矢量片没有折射但白边恒定（glass_chrome），随 old_a 一起淡出；
                // GPU 透镜没有透明度通道，留着只会变成一颗不跟随淡出的空玻璃。
                self.old_page_render=true;
                self.render_page(self.page_from, &oc.shifted(self.page_from_offset, 0.0), &old_header, env, &mut Vec::new());
                self.old_page_render=false;
            }
            let header = c.faded(Self::page_header_alpha(e));
            let header = if e < 0.12 { header.ghost() } else { header };
            self.page_title(self.page, &header);
            let nc = c.faded(new_a);
            let nc = if e < 0.12 { nc.ghost() } else { nc };
            let nc = nc.shifted(self.page_slide_offset(e), 0.0);
            self.render_page(self.page, &nc, &header, env, cmds);
        } else {
            self.page_title(self.page, c);
            self.render_page(self.page, c, c, env, cmds);
        }
        self.nav(c);
        if self.page==0 && !self.video_page() && c.live {self.draw_music_volume(c,cmds);}
    }
    pub(super) fn shows_hold_open(&self)->bool {
        self.hold_open || self.page==SHELF_PAGE && self.calendar.draft.is_none() && self.task_dialog.is_none()
    }
    pub(super) fn draw_hold_open(&mut self,c:&Card) {
        let alpha=crate::anim::smoothstep(if self.player.now.is_music(){0.65}else{0.0},1.0,self.hold_slot);
        if alpha<=0.001 {return;}
        let Some(button)=c.edge_control(354.0,5.0,25.0,26.0) else{return;};
        let visible=self.shows_hold_open();
        let button=button.faded(alpha);
        let button=if visible && alpha>0.8 {button}else{button.ghost()};
        let response=button.hit(354.0,5.0,25.0,26.0,"hold-open")
            .on_hover_text(if self.hold_open {crate::t!("app.unpin_open")}else{crate::t!("app.keep_open")})
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() {
            self.hold_open=!self.hold_open;
            self.hover_lock=false;
            self.leave_since=None;
            self.forced_open_until=0.0;
        }
        let (hover,press)=button.hover_t(&response);
        let active=c.ui.ctx().animate_bool_with_time(egui::Id::unique("hold-open-active"),self.hold_open,0.12);
        let bg=crate::paint::mix(Color32::from_white_alpha((hover*30.0) as u8),Color32::from_rgb(35,77,65),active);
        let fg=crate::paint::mix(crate::paint::mix(theme::GRAY,theme::WHITE,hover),Color32::from_rgb(181,244,220),active);
        button.circle(367.0,18.0,10.5,bg);
        crate::paint::hold_pin(&button.scaled(367.0,18.0,1.0-press*0.1),367.0,18.0,active,fg);
    }
}
