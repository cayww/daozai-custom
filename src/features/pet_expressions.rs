//! 岛仔表情：按场景播放，隐藏时暂停，日常动作之间留出安静时间。
//! 每个表情单独一张 144×1440 的序列图（16 帧 × 3 倍密度）；解码结果按表情缓存，
//! 同一张 144×1440 纹理常驻复用、只换内容，避免表情切换时分配/释放纹理差一帧。
use crate::pet::PetState;
use crate::paint::Card;
use crate::skin_paint::Palette;
use eframe::egui::{self, Color32, Rect, TextureHandle};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Expression {
    Wink, Smug, Blush, Delighted, SideGlance, Praised,
    Heart, Giggle, ShyPeek, Scan, Peek, Search,
}

impl Expression {
    pub const ALL:[Self;12]=[Self::Wink,Self::Smug,Self::Blush,Self::Delighted,Self::SideGlance,Self::Praised,
        Self::Heart,Self::Giggle,Self::ShyPeek,Self::Scan,Self::Peek,Self::Search];
    #[cfg(feature="sdk-js")]
    pub(crate) fn key(self)->&'static str {
        ["wink","smug","blush","delighted","side-glance","praised","heart","giggle","shy-peek","scan","peek","search"][self as usize]
    }
    fn times(self)->[f32;16] {
        if self as usize>=9 {[0.35,0.13,0.15,0.18,0.35,0.28,0.16,0.11,0.11,0.16,0.35,0.28,0.16,0.14,0.20,0.35]}
        else {[0.35,0.12,0.12,0.12,0.13,0.13,0.14,0.40,0.18,0.14,0.12,0.12,0.12,0.14,0.14,0.45]}
    }
    pub fn duration(self)->f32 {self.times().iter().sum()}
    /// 由 `assets/pet/expressions.png` 按列拆出，顺序与 `ALL` 一致。
    fn sheet(self)->&'static [u8] {
        const SHEETS:[&[u8];12]=[
            include_bytes!("../../assets/pet/expressions/00-wink.png"),include_bytes!("../../assets/pet/expressions/01-smug.png"),
            include_bytes!("../../assets/pet/expressions/02-blush.png"),include_bytes!("../../assets/pet/expressions/03-delighted.png"),
            include_bytes!("../../assets/pet/expressions/04-side-glance.png"),include_bytes!("../../assets/pet/expressions/05-praised.png"),
            include_bytes!("../../assets/pet/expressions/06-heart.png"),include_bytes!("../../assets/pet/expressions/07-giggle.png"),
            include_bytes!("../../assets/pet/expressions/08-shy-peek.png"),include_bytes!("../../assets/pet/expressions/09-scan.png"),
            include_bytes!("../../assets/pet/expressions/10-peek.png"),include_bytes!("../../assets/pet/expressions/11-search.png"),
        ];
        SHEETS[self as usize]
    }
    fn frame(self,time:f32)->usize {
        let mut end=0.0;
        for (index,seconds) in self.times().into_iter().enumerate() {end+=seconds;if time<end{return index;}}
        15
    }
}

#[cfg(feature="sdk-js")]
pub(crate) type ExpressionSheets = [Option<Vec<u8>>; Expression::ALL.len()];

pub(crate) struct Expressions {
    clip:Option<(Expression,f32)>,
    wait:f32,
    cooldown:f32,
    hovered:bool,
    next:[usize;4],
    /// 当前表情纹理：整个进程只保留一张，换表情/换皮肤时原地 set 内容。
    /// 播完不释放——D3D11 在“释放旧纹理 + 新建纹理”交替时可能差一帧，
    /// 表现为“切到某些表情闪一下”；常驻复用只多占一张 144×1440 纹理。
    sheet:Option<(Expression,Option<Palette>,TextureHandle)>,
    /// 纹理刚创建的那一帧 GPU 侧还没上传完，立刻画会得到空白帧（首次启动闪一下）。
    /// 这一帧先回退到矢量脸，下一帧纹理就绪再画表情。
    texture_pending_frame:bool,
    /// 每种表情的 PNG 只解码一次。音乐表情之外的切换（日常/悬停/反馈/画布 pet 轮换）
    /// 同样会换 expression 并重新解码 144×1440 的序列图；首次加载那一帧会闪一下。
    /// 这里按表情缓存解码结果，纹理仍只在播放时上传一张，避免显存常驻全部表情。
    decoded:Vec<(Expression,egui::ColorImage)>,
    #[cfg(feature="sdk-js")]
    plugin_sheets:Option<std::sync::Arc<ExpressionSheets>>,
}

impl Default for Expressions {
    fn default()->Self {
        Self{clip:None,wait:8.0,cooldown:0.0,hovered:false,next:[0;4],sheet:None,texture_pending_frame:false,decoded:Vec::new(),
            #[cfg(feature="sdk-js")]
            plugin_sheets:None,
        }
    }
}

impl Expressions {
    #[cfg(feature="sdk-js")]
    pub(crate) fn set_sheets(&mut self,sheets:Option<std::sync::Arc<ExpressionSheets>>) {
        let unchanged=match (&self.plugin_sheets,&sheets) {
            (None,None)=>true,
            (Some(a),Some(b))=>std::sync::Arc::ptr_eq(a,b),
            _=>false,
        };
        if !unchanged {self.plugin_sheets=sheets;self.sheet=None;self.decoded.clear();}
    }

    fn sheet_bytes(&self,expression:Expression)->&[u8] {
        #[cfg(feature="sdk-js")]
        if let Some(sheet)=self.plugin_sheets.as_ref().and_then(|sheets|sheets[expression as usize].as_deref()) {
            return sheet;
        }
        expression.sheet()
    }

    pub fn current(&self)->Option<Expression> {self.clip.map(|clip|clip.0)}
    pub fn play(&mut self,expression:Expression) {self.clip=Some((expression,0.0));}
    pub fn play_at(&mut self,expression:Expression,time:f32) {self.clip=Some((expression,time));}
    pub fn clear(&mut self) {self.clip=None;self.wait=8.0;self.cooldown=0.0;self.hovered=false;}
    fn choose(&mut self,bucket:usize,pool:&[Expression])->Expression {
        let expression=pool[self.next[bucket]%pool.len()];self.next[bucket]=self.next[bucket].wrapping_add(1);expression
    }
    pub fn react(&mut self,state:PetState)->f32 {
        use Expression::*;
        let expression=match state {
            PetState::Happy=>self.choose(2,&[Praised,Smug,Delighted,Giggle]),
            PetState::Satisfied=>self.choose(3,&[Heart,Delighted]),
            _=>return 2.6,
        };
        self.play(expression);expression.duration()
    }
    /// 音乐模式专用：表情时间完全由外部 music_age 通过 play_at 驱动，
    /// 这里只更新冷却/悬停，绝不推进 clip 或释放 sheet。
    /// 否则每帧 step 把 time+=dt 越过 duration 就 clear+sheet=None，紧接着
    /// play_at 又设回来，下一帧 draw 重新解码并 texture.set —— 音乐表情切换时
    /// 反复「首次加载」，表现为哼音符首次出现闪乱。
    pub fn step_music(&mut self, dt: f32, visible: bool) {
        if !visible { return; }
        self.cooldown = (self.cooldown - dt).max(0.0);
    }

    pub fn step(&mut self,state:PetState,dt:f32,visible:bool) {
        use Expression::*;
        if !visible {return;}
        if !matches!(state,PetState::Awake|PetState::Curious|PetState::Happy|PetState::Satisfied) {self.clear();return;}
        self.cooldown=(self.cooldown-dt).max(0.0);
        if let Some((expression,time))=&mut self.clip {
            *time+=dt;
            if *time>=expression.duration() {self.clip=None;self.wait=22.0+(self.next[0]%4) as f32*3.0;}
        }
        let hovered=state==PetState::Curious;
        if hovered && !self.hovered && self.cooldown<=0.0 && self.clip.is_none() {
            let expression=self.choose(1,&[Wink,Blush,SideGlance,ShyPeek]);self.play(expression);self.cooldown=18.0;
        }
        self.hovered=hovered;
        if state==PetState::Awake && self.clip.is_none() && crate::bar_layout::animations_enabled() {
            self.wait-=dt;
            if self.wait<=0.0 {
                let expression=self.choose(0,&[Scan,Delighted,Peek,Smug,Search,Giggle,Praised,ShyPeek]);self.play(expression);
            }
        }
    }
    pub fn draw(&mut self,c:&Card,cx:f32,palette:Option<Palette>)->bool {
        let Some((expression,time))=self.clip else{return false;};
        if self.sheet.as_ref().is_none_or(|(previous,previous_palette,_)|(*previous,*previous_palette)!=(expression,palette)) {
            // 解码结果按表情缓存：画布 pet 的轮换、日常/悬停/反馈表情都和音乐一样
            // 会被外部时钟反复 play_at/clear。此前每种表情切换都要重新解码
            // 144×1440 PNG，首帧闪一下；缓存后只有首次遇到该表情才解码。
            // 纹理始终只保留一张并原地上载，不把 12 张序列图都塞进显存，
            // 也不在每次切换时分配/释放纹理。
            let mut image=if let Some((_,cached))=self.decoded.iter().find(|(cached_expression,_)|*cached_expression==expression) {
                cached.clone()
            } else {
                let decoded=image::load_from_memory_with_format(self.sheet_bytes(expression),image::ImageFormat::Png)
                    .expect("已校验的表情序列图").into_rgba8();
                let image=egui::ColorImage::from_rgba_unmultiplied([decoded.width() as usize,decoded.height() as usize],decoded.as_raw());
                drop(decoded);
                self.decoded.push((expression,image.clone()));
                image
            };
            if let Some(palette)=palette {for pixel in image.pixels_mut() {if pixel.a()>0 {*pixel=crate::skin_paint::map_color(*pixel,&palette);}}}
            if let Some((previous,previous_palette,texture))=&mut self.sheet {*previous=expression;*previous_palette=palette;texture.set(image,egui::TextureOptions::LINEAR);}
            else {
                let texture=c.ui.ctx().load_texture("daozai-expressions",image,egui::TextureOptions::LINEAR);
                crate::skin_paint::mark_colored(texture.id());self.sheet=Some((expression,palette,texture));
                // 首次创建纹理：本帧 GPU 侧还没拿到像素，交给 draw_face 画矢量脸兜底。
                self.texture_pending_frame=true;
            }
        }
        if self.texture_pending_frame {
            // 纹理已提交，本帧不画；下一帧再画表情，避免首次启动的空白帧。
            self.texture_pending_frame=false;
            return false;
        }
        let frame=if crate::bar_layout::animations_enabled(){expression.frame(time)}else{7};
        // 对照上游恢复原始 UV（回退 303a997 的半纹素内缩）：用户报「哼音符表情
        // 首次加载会闪乱」，先按上游写法验证是否由内缩引起。
        let uv=Rect::from_min_max(egui::pos2(0.0,frame as f32/16.0),egui::pos2(1.0,(frame+1) as f32/16.0));
        // 保留 d86f719 的连续矩形（用户确认整体闪烁改善）
        c.painter.image(self.sheet.as_ref().unwrap().2.id(),c.rect_unsnapped(cx-24.0,0.0,48.0,30.0),uv,Color32::WHITE);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expressions_follow_real_scenarios_and_system_animation_setting(){
        let mut expressions=Expressions::default();let mut seen=std::collections::HashSet::new();
        let idle_animations=crate::bar_layout::animations_enabled();
        if idle_animations {
            for _ in 0..8 {
                for _ in 0..400 {
                    expressions.step(PetState::Awake,0.1,true);
                    if expressions.current().is_some(){break;}
                }
                seen.insert(expressions.current().expect("日常表情应在等待时间内触发") as usize);
                for _ in 0..100 {
                    expressions.step(PetState::Awake,0.1,true);
                    if expressions.current().is_none(){break;}
                }
                assert!(expressions.current().is_none(),"日常表情应按时结束");
                for _ in 0..210 {expressions.step(PetState::Awake,0.1,true);assert!(expressions.current().is_none(),"日常动作之间应有安静间隔");}
            }
        }else{
            for _ in 0..400 {
                expressions.step(PetState::Awake,0.1,true);
                assert!(expressions.current().is_none(),"系统关闭动画时应保持安静待机");
            }
        }
        for _ in 0..4 {
            expressions.clear();expressions.step(PetState::Curious,0.1,true);seen.insert(expressions.current().unwrap() as usize);
        }
        for state in [PetState::Happy,PetState::Happy,PetState::Happy,PetState::Happy,PetState::Satisfied,PetState::Satisfied] {
            expressions.react(state);seen.insert(expressions.current().unwrap() as usize);
        }
        let expected=Expression::ALL.into_iter().filter(|expression|idle_animations || !matches!(expression,Expression::Scan|Expression::Peek|Expression::Search))
            .map(|expression|expression as usize).collect::<std::collections::HashSet<_>>();
        assert_eq!(seen,expected,"应覆盖当前系统动画设置下可触发的全部表情");
    }
    #[test]
    fn hidden_feedback_pauses_and_hover_has_a_cooldown(){
        let mut expressions=Expressions::default();expressions.react(PetState::Happy);
        expressions.step(PetState::Happy,30.0,false);assert_eq!(expressions.clip.unwrap().1,0.0);
        expressions.step(PetState::Happy,1.0,true);assert_eq!(expressions.clip.unwrap().1,1.0);
        expressions.clear();expressions.step(PetState::Curious,0.1,true);let first=expressions.current().unwrap();
        for _ in 0..50 {expressions.step(PetState::Curious,0.1,true);}
        expressions.step(PetState::Awake,0.1,true);expressions.step(PetState::Curious,0.1,true);
        assert!(expressions.current().is_none(),"快速反复经过不能一直重播互动");
        for _ in 0..180 {expressions.step(PetState::Curious,0.1,true);}
        expressions.step(PetState::Awake,0.1,true);expressions.step(PetState::Curious,0.1,true);
        assert_ne!(expressions.current().unwrap(),first);
    }
    #[test]
    fn focus_music_sleep_and_warning_keep_priority(){
        let mut expressions=Expressions::default();
        for state in [PetState::Focused,PetState::Music,PetState::Worried,PetState::Waking,PetState::Dozing,PetState::Sleeping] {
            expressions.play(Expression::Wink);expressions.step(state,0.1,true);assert!(expressions.current().is_none());
        }
    }
    #[test]
    fn sheets_keep_alpha_and_the_looking_eyes_really_move(){
        for expression in Expression::ALL {
            let image=image::load_from_memory(expression.sheet()).unwrap().into_rgba8();
            assert_eq!(image.dimensions(),(144,1440),"每张序列图 16 帧、保持 3 倍密度");assert_eq!(image.get_pixel(0,0).0[3],0);
            let mut centers=Vec::new();
            for frame in 0..16 {
                let mut xs=Vec::new();
                for y in 0..90 {for x in 0..144 {if image.get_pixel(x,frame*90+y).0[3]>150 {xs.push(x as f32/3.0);}}}
                assert!(!xs.is_empty());centers.push(xs.iter().sum::<f32>()/xs.len() as f32);
            }
            if expression as usize>=9 {assert!(centers.iter().copied().fold(f32::NEG_INFINITY,f32::max)-centers.iter().copied().fold(f32::INFINITY,f32::min)>8.0);}
            assert_eq!(expression.frame(0.0),0);assert_eq!(expression.frame(expression.duration()),15);
        }
    }
    #[test]
    fn expression_texture_is_reused_and_light_skins_keep_dark_eyes(){
        let ctx=egui::Context::default();let mut expressions=Expressions::default();expressions.play(Expression::Wink);
        let frame=|expressions:&mut Expressions,palette|ctx.run_ui(Default::default(), |ui|{
            egui::CentralPanel::default().show(ui,|ui|{
                let card=Card::new(ui,egui::Pos2::ZERO,ui.max_rect());let _=expressions.draw(&card,24.0,palette);
            });
        });
        // 首次建纹理的那一帧交给矢量脸兜底，纹理已提交；下一帧起才画表情。
        let mut output=frame(&mut expressions,None);
        let id=expressions.sheet.as_ref().unwrap().2.id();
        assert!(output.textures_delta.set.iter().any(|(texture,_)|*texture==id),"首帧应提交纹理但不画表情");
        let delta=&output.textures_delta.set.iter().find(|(texture,_)|**texture==id).unwrap().1[0];
        let egui::ImageData::Color(image)=&delta.image;
        assert_eq!(image.resolution(),[144,1440],"只上传正在播放的表情，不上传整张图集");
        let white=image.pixels().iter().position(|p|p.a()>250&&p.r()>240&&p.g()>240&&p.b()>240).unwrap();
        output.textures_delta.clear();
        let mut repeat=frame(&mut expressions,None);
        assert!(!repeat.textures_delta.set.iter().any(|(texture,_)|*texture==id),"同一表情、同一皮肤不能重复解码或上传");
        repeat.textures_delta.clear();
        for palette in [crate::skin_paint::CREAM,crate::skin_paint::GLASS_LIGHT] {
            let mut output=frame(&mut expressions,Some(palette));assert_eq!(expressions.sheet.as_ref().unwrap().2.id(),id);
            let delta=&output.textures_delta.set.iter().find(|(texture,_)|**texture==id).unwrap().1[0];
            let egui::ImageData::Color(image)=&delta.image;
            assert!(image.pixels()[white].r()<70&&image.pixels()[white].g()<70&&image.pixels()[white].b()<70,"浅色皮肤上的眼睛应为深色");
            output.textures_delta.clear();
        }
        expressions.play(Expression::Search);
        let mut output=frame(&mut expressions,None);assert_eq!(expressions.sheet.as_ref().unwrap().2.id(),id,"换表情原地替换，不新建纹理");
        assert!(output.textures_delta.set.iter().any(|(texture,_)|*texture==id));
        output.textures_delta.clear();
        for _ in 0..100 {expressions.step(PetState::Awake,0.1,true);if expressions.current().is_none(){break;}}
        assert!(expressions.current().is_none(),"表情应按时结束");
        assert_eq!(expressions.sheet.as_ref().unwrap().2.id(),id,"播完保留纹理，下次切换不重新分配");
        let mut output=ctx.run_ui(Default::default(), |_| {});
        assert!(!output.textures_delta.free.contains(&id),"表情结束不能释放复用纹理");
        output.textures_delta.clear();
        expressions.play(Expression::Wink);
        let mut output=frame(&mut expressions,None);
        assert_eq!(expressions.sheet.as_ref().unwrap().2.id(),id,"重新播放旧表情不新建纹理");
        assert!(output.textures_delta.set.iter().any(|(texture,_)|*texture==id));
        output.textures_delta.clear();
    }

    #[test]
    fn switching_expressions_reuses_decoded_sheets(){
        let ctx=egui::Context::default();let mut expressions=Expressions::default();
        let frame=|expressions:&mut Expressions|ctx.run_ui(Default::default(), |ui|{
            egui::CentralPanel::default().show(ui,|ui|{
                let card=Card::new(ui,egui::Pos2::ZERO,ui.max_rect());let _=expressions.draw(&card,24.0,None);
            });
        });
        // 画布 pet 轮换 / 日常表情切换：每种表情只解码一次，来回切换不再重解码或重建纹理。
        for expression in [Expression::Wink,Expression::Smug,Expression::Wink,Expression::Smug] {
            expressions.play(expression);frame(&mut expressions);
        }
        assert_eq!(expressions.decoded.len(),2,"已播放过的表情应留在解码缓存里");
        let id=expressions.sheet.as_ref().unwrap().2.id();
        expressions.clear();
        assert_eq!(expressions.decoded.len(),2,"clip 结束不丢解码缓存");
        expressions.play(Expression::Wink);frame(&mut expressions);
        assert_eq!(expressions.sheet.as_ref().unwrap().2.id(),id,"切换表情始终复用同一张纹理");
        assert_eq!(expressions.decoded.len(),2,"重新播放旧表情不应再解码");
    }

    #[test]
    fn split_sheets_match_the_packed_atlas_pixel_for_pixel(){
        let atlas=image::load_from_memory(include_bytes!("../../assets/pet/expressions.png")).unwrap().into_rgba8();
        for expression in Expression::ALL {
            let sheet=image::load_from_memory(expression.sheet()).unwrap().into_rgba8();
            let column=image::imageops::crop_imm(&atlas,expression as u32*144,0,144,1440).to_image();
            assert!(sheet==column,"{expression:?} 与图集不一致，请重新拆分");
        }
    }
}
