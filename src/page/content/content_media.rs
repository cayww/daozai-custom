//! page/content 的 media 相关方法。
use super::*;

impl App {
    // ================= 音乐 / 网页视频 =================
    /// 音乐展开页。
    pub(crate) fn page_music(&mut self, c: &Card, env: &Env, cmds: &mut Vec<Cmd>) {
        self.page_media(c, env, cmds, false);
    }
    /// 网页视频展开页：同一张卡片骨架，但按视频取舍控件。
    pub(crate) fn page_video(&mut self, c: &Card, env: &Env, cmds: &mut Vec<Cmd>) {
        self.page_media(c, env, cmds, true);
    }
    pub(super) fn page_media(&mut self, c: &Card, _env: &Env, cmds: &mut Vec<Cmd>, video: bool) {
        let np=self.player.now.clone();
        let has=!np.title.is_empty();
        // 视频没有歌词；with_lyrics 会改变封面尺寸和文字列宽，必须一起关掉。
        let with_lyrics=has && self.show_lyrics && !video;
        let glassy=self.glassy();
        let ctx=c.ui.ctx().clone();
        let playing_t=ctx.animate_bool_with_time(egui::Id::unique("np-playing"),np.playing,0.22);
        let art_size=if with_lyrics {44.0}else{62.0};
        let art_y=if with_lyrics {23.0}else{13.0};
        if let Some((texture,_,_))=&self.music_artwork {
            let [w,h]=texture.resolution();
            let (uw,vh)=if w>h {(h as f32/w as f32,1.0)}else{(1.0,w as f32/h as f32)};
            let uv=Rect::from_center_size(Pos2::new(0.5,0.5),egui::vec2(uw,vh));
            c.painter.add(egui::epaint::RectShape::filled(c.rect(44.0,art_y,art_size,art_size),10.0*c.s,Color32::WHITE).with_texture(texture.id(),uv));
        } else if has {
            let (a,b)=cover_colors(&np.title);
            let cc=c.clipped(44.0,art_y,art_size,art_size);
            cc.vgrad(44.0,art_y,art_size,art_size,10.0,a,b);
            paint::note(&cc,44.0+art_size/2.0,art_y+art_size/2.0,art_size*0.39,Color32::from_white_alpha(235));
        } else {
            c.fill(44.0,13.0,62.0,62.0,13.0,Color32::from_rgb(25,25,27));
            paint::note(c,75.0,44.0,26.0,Color32::from_rgb(110,110,114));
        }
        // 封面本身是内容（不能是玻璃，否则会被折射糊掉），但需要一条玻璃边
        // 把它和面板「焊」在一起，不然它就是一块贴纸。
        if glassy && has {
            c.stroke(44.0,art_y,art_size,art_size,10.0,1.2,Color32::from_white_alpha(70));
        }

        if !has {
            c.text(121.0,47.0,crate::t!("pages.no_music_playing"),14.0,W::Bold,theme::WHITE,H::Left);
        } else {
            let text_x=if with_lyrics {99.0}else{121.0};
            let text_width=if with_lyrics {123.0}else{220.0};
            let title_size=if with_lyrics {12.0}else{14.0};
            c.text(text_x,if with_lyrics {41.0}else{53.0},&c.fit(&np.title,title_size,W::Bold,text_width),title_size,W::Bold,theme::WHITE,H::Left);
            // 网页媒体常没有歌手；这时把浏览器来源写在副标题，别留一行空白。
            let subtitle=if video {format!("{} · 网页播放",np.source)}
                else if np.artist.trim().is_empty() && np.is_browser() {np.source.clone()}
                else {np.artist.clone()};
            c.text(text_x,if with_lyrics {57.0}else{67.0},&c.fit(&subtitle,size::BODY,W::Regular,text_width),size::BODY,W::Regular,theme::GRAY,H::Left);
            if with_lyrics {self.draw_music_lyrics(c);}
        }

        let tc=if has {theme::WHITE}else{Color32::from_rgb(78,78,82)};
        let (bx,bw,by)=if with_lyrics {(44.0,176.0,82.0)}else{(96.0,221.0,92.6)};
        let bar=c.hit_drag(bx-4.0,by-7.0,bw+8.0,14.0,"m-seek");
        let seek_position=if has && np.duration>0.0 && (bar.is_pointer_button_down_on() || bar.clicked() || bar.drag_stopped()) {
            bar.interact_pointer_pos().or_else(||ctx.input(|i|i.pointer.interact_pos()))
                .map(|pointer|((c.to_local(pointer).x-bx)/bw).clamp(0.0,1.0) as f64*np.duration)
        }else{None};
        // 松手后播放器的新位置要等下一轮采样才回来（QQ 音乐尤其慢），先用目标值顶着，否则滑块会先弹回旧位置再跳过去。
        let pending_position=self.music_seek_ui.as_ref().filter(|(_,title)|*title==np.title).map(|(target,_)|*target);
        // 切到上一首 / 下一首后先本地归零：新歌位置要等下一轮采样，否则会拿旧歌进度配新歌名停一下。
        let restart=self.music_restart_at.filter(|at|self.t<at+1.5).map(|at|(self.t-at).max(0.0));
        let position=seek_position.or(pending_position).unwrap_or_else(||match restart {
            Some(fresh) if np.position>fresh+1.0=>fresh,
            _=>np.position,
        });
        let frac=if np.duration>0.0 {(position/np.duration).clamp(0.0,1.0) as f32}else{0.0};
        // GPU 圆钮跟手：拖动中的实时目标写进 music_seek_drag（松手帧也带着值，
        // 同时 music_seek_ui 会接管；下一帧按下结束这里归 None，位置无缝交给
        // music_seek_ui 顶着，直到播放器回报新位置）。
        self.music_seek_drag=seek_position;
        let (time_y,time_size,right)=if with_lyrics {(100.0,10.0,220.0)}else{(97.0,15.0,375.0)};
        c.text(44.0,time_y,&mmss(position),time_size,W::Regular,tc,H::Left);
        let remaining=if has && np.duration<=0.0{"--:--".into()}else{format!("-{}",mmss((np.duration-position).max(0.0)))};
        c.text(right,time_y,&remaining,time_size,W::Regular,tc,H::Right);
        let (bh,_)=c.hover_t(&bar);
        let bh=if has {bh}else{0.0};
        let th=lerp(3.5,5.0,bh);
        // 底槽：液态玻璃下是玻璃凹槽（黑 46% + 上暗下亮），不再是一条实心灰。
        // 以前这里坚持中性灰，是因为浅色皮肤换色会把「压暗」翻成「提亮」、整条槽消失；
        // 现在液态皮肤的调色板恒为 GLASS_DARK（描边固定白，不再随背景翻转），
        // 凹槽在深浅两种材质下都成立。
        if glassy && has {
            paint::glass_groove(c,bx,by-th/2.0,bw,th);
        } else {
            c.fill(bx,by-th/2.0,bw,th,th/2.0,if has {Color32::from_gray(90)}else{theme::TRACK});
        }
        if self.effective_skin()==crate::model::Skin::Fluid {
            let head=bx+bw*frac;
            let hot=if bar.is_pointer_button_down_on(){1.0}else if np.playing{0.62}else{0.45};
            if has && frac>0.0 {
                c.fill(bx,by-th/2.0,bw*frac,th,th/2.0,self.fluid.tint_color(0.78));
                paint::chase(c,bx,head,by,th,self.fluid.tint_color(0.30),hot);
            }
            if c.live {
                let pos=c.pos(head,by)-self.fluid_origin;
                self.fluid.set_seek((has && frac>0.0).then_some((pos.x,pos.y)),hot);
            }
        }else{
        if frac>0.0 {c.fill(bx,by-th/2.0,(bw*frac).max(th),th,th/2.0,theme::WHITE);}
        // 液态皮肤且 GPU 接管时，圆钮由 gpu_glass 画成真折射玻璃球（拖动时放大镜），
        // 这里不再画矢量白点，否则会盖在玻璃球中心变成一颗实心白芯。
        let seek_on_gpu=glassy && self.ctl_on_gpu(Ctl::Seek);
        if !seek_on_gpu && bh>0.01 {
            c.faded(bh).circle(bx+bw*frac,by,4.5,theme::WHITE);
        }
        }
        if bar.clicked() || bar.drag_stopped() {
            if let Some(position)=seek_position {
                self.music_seek_ui=Some((position,np.title.clone()));
                self.music_seek_quiet_until=self.t+2.5;
                cmds.push(Cmd::Media(Transport::Seek(position)));
            }
        }

        let y=118.0;
        let ic=if has {theme::WHITE}else{Color32::from_rgb(88,88,92)};
        // 先一次性把弹簧缩放与「是否已由 GPU 画」取出来：闭包里再调 self 会把
        // &self 借到整个函数尾部，后面 self.say() / self.show_lyrics 就改不动了。
        let mut ctl_s=[1.0f32; crate::app::CTL_N];
        let mut ctl_gpu=[false; crate::app::CTL_N];
        for ctl in Ctl::ALL {ctl_s[ctl.idx()]=self.ctl_scale(ctl);ctl_gpu[ctl.idx()]=self.ctl_on_gpu(ctl);}
        let btn=|x:f32,w:f32,id:&str,ctl:Ctl| {
            let response=c.hit(x-w/2.0,y-12.0,w,24.0,id);
            let (hover,_pressed)=c.hover_t(&response);
            // 缩放交给弹簧（入场张开 + 按压回弹），按下不再自己算一个小系数。
            let s=ctl_s[ctl.idx()];
            let gpu=ctl_gpu[ctl.idx()];
            if has && glassy && !gpu {
                // GPU 接管前只给淡底，不画白边；接管后由 shader 画透镜。
                paint::gpu_preview_disc(&c.scaled(x,y,s),x,y,crate::app::MEDIA_CTL_R,0.16+hover*0.74);
            } else if has && hover>0.01 {
                // GPU 玻璃自己不跟悬停变亮，补一层很淡的白，保住「这个能点」的反馈。
                // 液态玻璃(gpu)跟随圆盘半径；else 12.5 是其他皮肤的悬停圈，不动。
                let (r,a)=if gpu {(crate::app::MEDIA_CTL_R,14.0)} else {(12.5,20.0)};
                c.faded(hover).circle(x,y,r,Color32::from_white_alpha(a as u8));
            }
            (response,c.scaled(x,y,s).unsnapped())
        };
        // 视频页不画「词」和音乐应用音量：网页媒体没有歌词，也没有对应的应用内音量通道。
        let lyrics=if video {
            let (button,card)=btn(74.0,26.0,"m-open-tab",Ctl::Lyric);
            card.text(74.0,y+4.0,crate::t!("local_ui.open"),9.5,W::Semibold,ic,H::Center);
            if c.live && has && button.on_hover_text(crate::t!("pages.jump_to_the_playing_browser_window")).clicked(){
                if crate::system::focus_browser_tab(&np.title){self.say(crate::t!("pages.switched_to_the_playing_browser_window"));}
                else{self.say(crate::t!("pages.could_not_switch_to_the_browser_window_click"));}
            }
            None
        }else{
            let (button,card)=btn(74.0,26.0,"m-lyr",Ctl::Lyric);
            card.text(74.0,y+5.0,"词",14.0,W::Semibold,if !has {ic}else if self.show_lyrics {theme::WHITE}else{theme::GRAY},H::Center);
            Some(button)
        };
        let (previous,previous_card)=btn(162.0,30.0,"m-prev",Ctl::Prev);
        // 玻璃圆盘外圈已有描边，内部图标缩小一档（播放 15→12.5、切歌 12→10）避免拥挤。
        paint::skip(&previous_card,162.0,y,-1.0,10.0,ic);
        let (play,play_card)=btn(210.5,30.0,"m-play",Ctl::Play);
        paint::play_pause(&play_card,211.0,y,12.5,playing_t,ic);
        let (next,next_card)=btn(258.0,30.0,"m-next",Ctl::Next);
        paint::skip(&next_card,258.0,y,1.0,10.0,ic);
        let volume=if video {None}else{
            let (button,card)=btn(367.0,26.0,"m-volume",Ctl::Volume);
            let (value,muted)=self.music_volume_ui.unwrap_or((0,false));
            paint::speaker(&card,367.0,y,muted,0.8,if self.music_volume_ui.is_some(){ic}else{theme::GRAY});
            let hint=if self.music_volume_ui.is_some(){format!("音乐应用音量 {value}%{} · 点击展开 · 滚轮调节",if muted{"（已静音）"}else{""})}else{"暂无可调节的音乐音频会话".into()};
            Some((button.on_hover_text(hint),value))
        };
        if let Some((button,value))=volume {
            if c.live && has && self.music_volume_ui.is_some() {
                if button.clicked(){self.music_volume_open=!self.music_volume_open;}
                if button.hovered(){
                    let delta=crate::app::raw_scroll_y(c.ui.ctx());                    if delta.abs()>0.5 {
                        self.change_music_volume(Transport::SetVolume((value as f32+delta/120.0*4.0).round().clamp(0.0,100.0) as u32),cmds);
                    }
                }
            }
        }
        if has {
            if previous.clicked() {self.music_restart_at=Some(self.t);self.music_seek_ui=None;cmds.push(Cmd::Media(Transport::Prev));}
            if play.clicked() {cmds.push(Cmd::Media(Transport::Toggle));}
            if next.clicked() {self.music_restart_at=Some(self.t);self.music_seek_ui=None;cmds.push(Cmd::Media(Transport::Next));}
        }
        if let Some(button)=lyrics {
            if button.on_hover_text(if self.show_lyrics {"隐藏歌词"}else{"显示歌词"}).clicked() {
                if !has {self.say(crate::t!("pages.play_a_song_first"));}
                else {
                    self.show_lyrics=!self.show_lyrics;
                    self.settings.lyrics_enabled=self.show_lyrics;
                    self.settings.save();
                }            }
        }
        // 岛上歌词是横向的，只在顶部停靠时提供，视频页没有歌词可显示。
        if has && !video && !self.side() {
            let on=self.settings.island_lyrics;
            let is_s=self.ctl_scale(Ctl::IslandLyrics);
            let is_gpu=self.ctl_on_gpu(Ctl::IslandLyrics);
            let (button,button_card)=if glassy {
                // 玻璃胶囊：开着的时候整片「点亮」，关着时只是极淡的一圈边。
                // 上了 GPU 真折射之后这里只画文字，玻璃由着色器出。
                let button=c.hit(279.0,108.0,68.0,20.0,"m-island-lyrics");
                let (hover,_)=c.hover_t(&button);
                let card=c.scaled(313.0,118.0,is_s).unsnapped();
                if is_gpu {
                    // 玻璃由着色器出；「开着」的状态以前靠矢量玻璃片的填充深浅表达，
                    // 那层现在归 GPU 了，这里补一层很淡的白把开关状态留住。
                    if on {card.fill(279.0,108.0,68.0,20.0,10.0,Color32::from_white_alpha((24.0+hover*24.0) as u8));}
                } else {
                    let fill=if on {Color32::from_white_alpha((18.0+hover*22.0) as u8)}
                             else {Color32::from_white_alpha((8.0+hover*14.0) as u8)};
                    paint::gpu_preview_chip(&card,279.0,108.0,68.0,20.0,10.0,fill);
                }
                (button,card)
            } else {
                capsule(c,279.0,108.0,68.0,20.0,"m-island-lyrics",if on {Color32::from_gray(39)}else{Color32::from_gray(22)},Color32::from_gray(47))
            };
            button_card.text(313.0,122.0,crate::t!("extras.lyrics_on_the_island"),10.0,W::Semibold,if on {theme::WHITE}else{theme::GRAY},H::Center);
            if button.on_hover_text(if on {"关闭收起时的歌词"}else{"收起时显示当前歌词"}).clicked() {                self.settings.island_lyrics=!self.settings.island_lyrics;
                self.settings.save();
            }
        }
    }
    /// 收起态网页视频：与普通音乐槽同宽的进度环 + 播放三角。
    /// 标题 / 来源 / 时间留给展开后的视频页，不再为它们加宽 MUSIC 槽。
    pub(crate) fn draw_video_pill(&self,c:&Card,cx:f32,cy:f32){
        let np: &crate::smtc::NowPlaying=&self.player.now;
        let r=5.8;
        let stroke=1.6;
        c.ring(cx,cy,r,stroke,VIDEO_RING);
        if np.duration>0.0 {
            let frac=(np.position/np.duration).clamp(0.0,1.0) as f32;
            if frac>0.0 {
                let start=-std::f32::consts::FRAC_PI_2;
                c.arc(cx,cy,r,start,start+std::f32::consts::TAU*frac,stroke,VIDEO_ACCENT);
            }
        }
        paint::play_pause(c,cx,cy,4.8,if np.playing{1.0}else{0.0},VIDEO_ACCENT);
    }
    pub(super) fn change_music_volume(&mut self,command:Transport,cmds:&mut Vec<Cmd>){
        let Some((volume,_))=self.music_volume_ui else{return;};
        let next=match command{Transport::SetVolume(v)=>(v,false),Transport::SetMute(muted)=>(volume,muted),_=>return};
        if self.music_volume_ui==Some(next){return;}
        self.music_volume_ui=Some(next);
        self.music_volume_quiet_until=self.t+0.9;
        cmds.push(Cmd::MusicVolume(command,self.player.now.source.clone()));
    }
    /// 顶栏为「保持展开」图钉让位时，音量浮条移到扬声器左侧。
    pub(crate) fn music_volume_bounds(&self)->Rect {
        MUSIC_VOLUME_RECT.translate(egui::vec2(-43.0,27.0)*self.hold_slot)
    }
    pub(crate) fn draw_music_volume(&mut self,c:&Card,cmds:&mut Vec<Cmd>){
        let ctx=c.ui.ctx();
        let bounds=self.music_volume_bounds();
        let panel=c.rect(bounds.min.x,bounds.min.y,bounds.width(),bounds.height());
        let trigger=c.rect(354.0,106.0,26.0,24.0);
        if self.music_volume_open && ctx.input(|i|i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p|!panel.contains(p) && !trigger.contains(p))){
            self.music_volume_open=false;
        }
        let a=ctx.animate_bool_with_time(egui::Id::unique("music-volume-open"),self.music_volume_open,0.12);
        let Some((volume,muted))=self.music_volume_ui else{return;};
        if a<0.01{return;}
        let popup=c.faded(a);
        let popup=if self.music_volume_open{popup}else{popup.ghost()};
        // 浮条最后绘制并占据整块命中区域，防止点击穿到后面的翻页按钮。
        popup.hit(bounds.min.x,bounds.min.y,bounds.width(),bounds.height(),"m-volume-surface");
        if self.glassy() {
            // 玻璃浮层：它盖住的是歌词，必须真的挡住 —— 换色会按 dark_alpha 把
            // 「深色块」做成半透明（深色玻璃下只剩 50%），所以同一层叠 3 次把
            // 不透明度补到 94%（颜色不变，只累加 alpha），再盖上玻璃片的
            // 顶部内高光与细白边。
            let (bx,by,bw,bh)=(bounds.min.x,bounds.min.y,bounds.width(),bounds.height());
            for _ in 0..4 {popup.fill(bx,by,bw,bh,12.0,Color32::from_gray(26));}
            paint::glass_chip(&popup,bx,by,bw,bh,12.0,0.0);
        } else {
            popup.fill(bounds.min.x,bounds.min.y,bounds.width(),bounds.height(),12.0,Color32::from_gray(36));
            popup.stroke(bounds.min.x,bounds.min.y,bounds.width(),bounds.height(),12.0,1.0,Color32::from_gray(60));
        }
        let track=popup.hit_drag(351.0,27.0,32.0,54.0,"m-volume-track");
        let mut command=None;
        if popup.live && (track.clicked() || track.dragged() || track.is_pointer_button_down_on()) {
            if let Some(pointer)=track.interact_pointer_pos(){
                command=Some(Transport::SetVolume(((75.0-popup.to_local(pointer).y)/43.0*100.0).round().clamp(0.0,100.0) as u32));
            }
        }else if popup.live && panel.contains(ctx.pointer_hover_pos().unwrap_or(Pos2::ZERO)) {
            let delta=crate::app::raw_scroll_y(ctx);
            if delta.abs()>0.5{command=Some(Transport::SetVolume((volume as f32+delta/120.0*4.0).round().clamp(0.0,100.0) as u32));}
        }
        let mute=popup.hit(353.0,82.0,28.0,20.0,"m-volume-mute").on_hover_text(if muted{crate::t!("pages.unmute_music")}else{crate::t!("pages.mute_music_and_keep_the_volume_level")});
        let (hover,press)=popup.hover_t(&mute);
        if popup.live && mute.clicked(){command=Some(Transport::SetMute(!muted));}
        if let Some(command)=command {self.change_music_volume(command,cmds);}
        let (volume,muted)=self.music_volume_ui.unwrap_or((volume,muted));
        let ink=if muted{theme::GRAY}else{theme::WHITE};
        popup.centered_text(367.0,20.0,&format!("{volume}%"),10.5,W::Semibold,ink,H::Center);
        // 竖槽：玻璃凹槽的「上暗下亮」在竖直方向不成立，这里只用一层压暗的半透明底。
        popup.fill(364.5,32.0,5.0,43.0,2.5,if self.glassy() {Color32::from_black_alpha(66)}else{Color32::from_gray(68)});
        let head=75.0-43.0*volume as f32/100.0;
        if volume>0 {popup.fill(364.5,head,5.0,(75.0-head).max(2.5),2.5,ink);}
        popup.circle(367.0,head,if track.dragged(){5.5}else{4.5},ink);
        if self.glassy() {
            paint::glass_chip(&popup,353.0,82.0,28.0,20.0,6.0,0.12+hover*0.6);
        } else {
            popup.fill(353.0,82.0,28.0,20.0,6.0,paint::mix(theme::BTN,theme::BTN_HOVER,if muted{1.0}else{hover}));
        }
        let label=if muted{crate::t!("pages.unmute")}else{crate::t!("pages.mute")};
        let label_size=9.5*(24.0/popup.text_w(label,9.5,W::Semibold)).min(1.0);
        popup.scaled(367.0,92.0,1.0-0.06*press).centered_text(367.0,92.0,label,label_size,W::Semibold,theme::WHITE,H::Center);
    }
    pub(super) fn draw_music_lyrics(&mut self,c:&Card) {
        let col=c.clipped(243.0,28.0,136.0,74.0);
        // 歌词区不再铺玻璃卡（用户要求去掉那一整块），左侧竖线重新成为唯一的边界，
        // 所以液态玻璃下也要画了 —— 以前它和玻璃卡的左边缘会形成两道边。
        c.seg((233.0,32.0),(233.0,98.0),1.0,Color32::from_gray(35));
        if let Some(lyrics)=&self.ly.lyrics {
            #[cfg(feature="sdk-js")]
            let (active_ink,inactive_ink)=self.plugins.appearance_lyrics();
            #[cfg(not(feature="sdk-js"))]
            let (active_ink,inactive_ink)=(None,None);
            let current=if lyrics.synced {lyrics.index_at(self.lyric_position())}else{Some(0)};
            let target=current.unwrap_or(0);
            let id=egui::Id::unique("music-lyrics-scroll");
            if !self.ly.scroll_animation_started {
                c.ui.ctx().animate_value_with_time(id,target as f32,0.0);
                self.ly.scroll_animation_started=true;
            }
            let position=c.ui.ctx().animate_value_with_time(id,target as f32,0.3);
            let first=(position.floor() as usize).saturating_sub(2);
            for (index,line) in lyrics.lines.iter().enumerate().skip(first).take(6) {
                let distance=index as f32-position;
                if distance.abs()>2.2 {continue;}
                let active=current==Some(index);
                let ink=if active {active_ink.unwrap_or(theme::WHITE)}else{inactive_ink.unwrap_or(theme::GRAY)};
                let row=col.faded((1.0-distance.abs()*0.35).clamp(0.0,1.0));
                let font=row.font(if active {12.0}else{10.0},if active {W::Semibold}else{W::Regular});
                // 上游 v0.6.73：插件提供歌词样式时，展开页当前句走组合样式渲染。
                // 定制版 Card 的坐标是局部单位、由 paint_galley 统一缩放，
                // 而样式层直接走 painter（不缩放），所以字号与宽度先乘上 c.s。
                #[cfg(feature="sdk-js")]
                if let Some(surface)=self.plugins.lyrics_surface(false)
                    .filter(|_| active && self.settings.expanded_lyric_style && line.text.len()<=crate::lyrics_style::STYLED_TEXT_LIMIT) {
                    let scale=row.s;
                    let font=row.font(if active {12.0}else{10.0}*scale,if active {W::Semibold}else{W::Regular});
                    let width=132.0*scale;
                    let (mut job,map)=crate::lyrics_style::job(&line.text,font.clone(),ink,width,
                        |s|row.painter.layout_no_wrap(s.to_owned(),font.clone(),ink).size().x);
                    job.wrap.max_rows=3;
                    job.wrap.break_anywhere=true;
                    let galley=row.painter.layout_job(job);
                    let y=64.0+distance*29.0-galley.size().y/(2.0*scale);
                    crate::lyrics_style::draw(&row,row.pos(246.0,y),galley,&map,line,
                        self.lyric_position(),lyrics.line_end(index,self.player.now.duration as f32),surface,ink,
                        self.player.now.playing,lyrics.synced);
                    continue;
                }
                // 音乐页歌词自动折行：先按阅读顺序分行再逐行 RTL 转换，避免先显示句尾。
                let text=crate::rtl_text::display_wrapped(&line.text,132.0,
                    |s|row.painter.layout_no_wrap(s.to_owned(),font.clone(),ink).size().x).into_owned();
                let mut job=egui::text::LayoutJob::simple(text,font,ink,132.0);
                job.wrap.max_rows=if active {3}else{1};
                job.wrap.break_anywhere=true;
                let galley=row.painter.layout_job(job);
                let y=64.0+distance*29.0-galley.size().y/2.0;
                row.paint_galley(egui::pos2(246.0,y),galley,ink);
            }
            if !lyrics.synced {col.text(246.0,39.0,crate::t!("pages.unsynced_lyrics"),8.0,W::Regular,theme::GRAY,H::Left);}
        } else {
            let status=if self.ly.loading {"正在查找歌词…"}else if let Some(error)=&self.ly.error {error.label()}else{"暂无歌词"};
            let galley=col.painter.layout(status.into(),col.font(10.0,W::Regular),theme::GRAY,130.0);
            col.paint_galley(egui::pos2(246.0,61.0-galley.size().y/2.0),galley,theme::GRAY);            if self.ly.error.is_some() {
                col.text(246.0,87.0,crate::t!("pages.click_to_retry"),9.0,W::Regular,theme::GRAY,H::Left);
                if c.hit(243.0,28.0,136.0,74.0,"lyrics-retry").on_hover_text(crate::t!("pages.look_up_lyrics_again")).clicked(){self.ly.key.clear();self.ly.manual_retry=true;}
            }
        }
    }
}
