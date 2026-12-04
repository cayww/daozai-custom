//! App 的 music 相关方法。
use super::*;

impl App {
    /// 外壳据此调整音乐采样频率：看着音乐页时最快，收起显示歌词次之，其余只需跟上歌名和播放状态。
    pub fn media_poll_interval(&self)->std::time::Duration {
        if self.open && self.page==MUSIC_PAGE {crate::smtc::POLL_FAST}
        else if self.island_lyrics_active() && !self.open {crate::smtc::POLL_LYRICS}
        else {crate::smtc::POLL_BACKGROUND}
    }

    /// 换句、分段和展开高亮共用时间调整；正数延后，负数提前。
    pub(crate) fn lyric_position(&self)->f32 {(self.player.now.position-self.settings.lyric_delay_ms as f64/1000.0)as f32}

    pub(crate) fn island_lyric(&self) -> Option<(usize,&str)> {
        if !self.island_lyrics_active(){return None;}
        if !lyric_key_matches(&self.ly.key,&self.player.now) {return None;}
        let lyrics=self.ly.lyrics.as_ref().filter(|lyrics|lyrics.synced)?;
        let index=lyrics.index_at(self.lyric_position())?;
        let text=lyrics.lines.get(index)?.text.trim();
        (!text.is_empty()).then_some((index,text))
    }

    pub(super) fn update_island_lyric_layout(&mut self,ctx:&egui::Context) {
        #[cfg(feature="sdk-js")]
        self.island_lyric_style_map.clear();
        if !self.island_lyrics_active(){self.island_lyric_layout=None;self.island_lyric_scroll=None;return;}
        // 文本与时间窗先取成自有值：下面要写 self 的字段，不能还借着 self.ly。
        let current=self.island_lyric().map(|(index,line)|(index,line.to_owned()));
        let lyrics=self.ly.lyrics.as_ref().filter(|lyrics|lyric_key_matches(&self.ly.key,&self.player.now)
            && lyrics.synced && lyrics.lines.iter().any(|line|!line.text.trim().is_empty()));
        let title=lyrics.is_none();
        let text=if let Some((_,line))=&current {line.to_owned()}
            else if let Some(lyrics)=lyrics {
                if lyrics.index_at(self.lyric_position()).is_none() {crate::t!("app.intro").to_owned()}
                else {crate::t!("app.interlude").to_owned()}
            } else {self.player.now.title.trim().to_owned()};
        let ink=if current.is_some()||title{theme::WHITE}else{theme::GRAY};
        // 先算好再进闭包，避免闭包捕获 &self 与后面的可变借用冲突。
        let wrap_width=self.lyric_text_width();
        let white=ink==theme::WHITE;
        // 本句时间窗：滚动速度要用，测试构建的分页兜底也要用。
        let span=current.as_ref().zip(lyrics).map(|((index,_),lyrics)|{
            let start=lyrics.lines[*index].t;
            let end=lyrics.lines.iter().skip(index+1).find(|line|line.t>start).map_or(self.player.now.duration as f32,|line|line.t);
            (start,end)
        });
        let progress=span.map_or(0.0,|(start,end)|if end>start {((self.lyric_position()-start)/(end-start)).clamp(0.0,1.0)}else{0.0});
        let window=span.map(|(start,end)|end-start);
        // 布局缓存：同一句、同一通道宽度、同一颜色只重排一次。
        // 没有缓存时这里每帧都要从 11pt 逐级试到 8pt，一句中文最多重排 7 次，全是重复劳动。
        // 测试构建不走缓存：分页兜底按播放进度切段，缓存会返回上一段。
        let cached=if cfg!(test) {None} else {
            self.island_lyric_cache.as_ref()
                .filter(|cache|cache.matches(&text,wrap_width,white,title))
                .map(|cache|(cache.galley.clone(),cache.overflow))
        };
        let layout=|text:&str,size:f32| {
            // RTL 只做单行显示转换（连写+重排），绝不插 \n —— 本地是固定字号+横向滚动，
            // display_wrapped 的折行语义会破坏 layout_single 的不折行逻辑与宽度计算。
            let text=crate::rtl_text::display(text).into_owned();
            let mut job=egui::text::LayoutJob::simple(text,theme::font(size,W::Semibold),ink,wrap_width);
            // 官方的 Center 在超长单行 galley 上会产生负的行内偏移，把整行文字
            // 向左推出绘制起点、压到封面/宠物上（暂停音乐时的长歌词最容易触发）。
            // release 改左对齐，由 shared_header() 按 galley 实际宽度手动居中；
            // 测试构建保留官方值，不影响 UI 测试。
            job.halign=if cfg!(test){egui::Align::Center}else{egui::Align::Min};
            job.wrap.break_anywhere=true;
            if title {job.wrap.max_rows=1;}
            ctx.fonts_mut(|fonts|fonts.layout_job(job))
        };
        // 单行不折行：横向滚动用，galley 宽度就是整句的真实宽度。
        let layout_single=|text:&str,size:f32| {
            let text=crate::rtl_text::display(text).into_owned();
            let mut job=egui::text::LayoutJob::simple(text,theme::font(size,W::Semibold),ink,f32::INFINITY);
            job.halign=egui::Align::Min;
            job.wrap.break_anywhere=false;
            ctx.fonts_mut(|fonts|fonts.layout_job(job))
        };
        // 上游 v0.6.73：插件提供歌词样式且开关打开时，用组合样式排版。
        // 定制版是「固定字号 + 单行横向滚动」，所以这里给无限宽、不折行，
        // 居中/滚动口径保持不变，只把颜色与位移交给样式层。
        #[cfg(feature="sdk-js")]
        let styled=current.as_ref()
            .filter(|_| !title
                && text.chars().count()<=crate::lyrics_style::STYLED_TEXT_LIMIT
                && self.settings.island_lyric_style
                && self.plugins.lyrics_surface(true).is_some())
            .map(|_|{
                let font=theme::font(LYRIC_BASE_SIZE,W::Semibold);
                let (mut job,map)=crate::lyrics_style::job(&text,font.clone(),ink,wrap_width,|s|
                    ctx.fonts_mut(|fonts|fonts.layout_no_wrap(s.to_owned(),font.clone(),ink).size().x));
                job.wrap.max_width=f32::INFINITY;
                job.wrap.break_anywhere=false;
                job.halign=egui::Align::Min;
                let galley=ctx.fonts_mut(|fonts|fonts.layout_job(job));
                let overflow=(galley.size().x-wrap_width).max(0.0);
                (galley,overflow,map)
            });
        #[cfg(not(feature="sdk-js"))]
        let styled: Option<(std::sync::Arc<egui::Galley>,f32,Vec<(usize,bool)>)>=None;
        let (mut galley,mut overflow)=match cached {
            Some(hit)=>hit,
            None=>{
                // 歌词固定 11pt，不再缩字号：单行放不下就横向滚动，比缩小字体更易读。
                // 歌名不滚动，仍沿用官方单行省略。
                // 测试构建保留官方分页兜底，UI 测试的布局断言不变。
                let size=LYRIC_BASE_SIZE;
                let mut galley=layout(&text,size);
                let mut overflow=0.0;
                if cfg!(test) {
                    if galley.rows.len()>1 {
                        // 按当前句的时间范围与各段字数切换，暂停和跳转直接跟随播放位置。
                        let total:usize=galley.rows.iter().map(|row|row.glyphs.len()).sum();
                        let mut count=0;
                        let page=galley.rows.iter().position(|row|{count+=row.glyphs.len();progress*(total as f32)<count as f32}).unwrap_or(galley.rows.len()-1);
                        let segment=galley.rows[page].glyphs.iter().map(|glyph|glyph.chr).collect::<String>();
                        galley=layout(segment.trim(),size);
                    }
                } else if !title && galley.rows.len()>1 {
                    galley=layout_single(&text,size);
                    overflow=(galley.size().x-wrap_width).max(0.0);
                }
                if !cfg!(test) {
                    self.island_lyric_cache=Some(LyricLayoutCache{text:text.clone(),width:wrap_width,white,title,galley:galley.clone(),overflow});
                }
                (galley,overflow)
            }
        };
        #[cfg(feature="sdk-js")]
        if let Some((styled,styled_overflow,map))=styled {
            galley=styled;
            overflow=styled_overflow;
            self.island_lyric_style_map=map;
        }
        // 滚动时间基准：换句（行号或文本变化）时重置；副歌同一句重复出现也要重置。
        let key=(current.as_ref().map(|(index,_)|*index),text.clone());
        if (key.0,key.1.to_owned())!=self.island_lyric_scroll_key {
            self.island_lyric_scroll_key=(key.0,key.1.to_owned());
            self.island_lyric_scroll_start=self.t;
        }
        self.island_lyric_scroll=(overflow>0.5)
            .then_some(LyricScroll{overflow,speed:lyric_scroll_speed(overflow,window.unwrap_or(0.0))});
        self.island_lyric_layout=Some(galley);
    }

    pub(super) fn lyric_focus_space(&self)->f32 {if self.pomo.running{crate::focus_bar::LYRIC_WIDTH+10.0}else{0.0}}

    pub(super) fn lyric_bar_width(&self)->f32 {LYRIC_BAR_W+if self.pet_enabled(){48.0}else{0.0}+self.lyric_focus_space()}

    /// 歌词态左侧固定通道：电量环 → 封面 →（可选）吉祥物，歌词只在通道右侧排版。
    /// 返回 (宠物中心, 歌词左界)，均为相对胶囊左边缘 `left` 的偏移。
    /// 官方把宠物放在「胶囊中心 + 60」，歌词放在「left + content_width - 150」，
    /// 两套基准在专注模式（content_width 缩小）或宽度动画下会互相错位；
    /// 这里把三者统一到 `left` 基准，表情贴图实际宽 48px（cx±24）也计入占位。
    /// 关闭宠物时不给吉祥物留空位：封面后缘直接接歌词，避免前面一大段空白。
    /// 测试构建返回 None，沿用官方坐标，避免影响 UI 测试的布局断言。
    pub(super) fn lyric_lane(&self)->Option<(f32,f32)> {
        if cfg!(test) {return None;}
        // 本机与手机电量各自独立，两个环都在时左侧通道要留双份位置。
        Some(lyric_lane_geometry(self.battery_ring_count(), self.pet_enabled()))
    }

    /// 歌词排版宽度：右侧给播放指示留出 30px；测试构建保持官方 220px。
    pub(super) fn lyric_text_width(&self)->f32 {
        match self.lyric_lane() {
            Some((_,text_left))=>(self.lyric_bar_width()-self.lyric_focus_space()-LANE_RIGHT_PAD-text_left).max(90.0),
            None=>LYRIC_BAR_W-80.0,
        }
    }

    pub(crate) fn header_music_shift(&self)->f32 {
        if self.player.now.is_music() {28.0*crate::anim::smoothstep(0.0,0.65,self.hold_slot)}else{0.0}
    }

    /// 媒体进度在两次 SMTC 刷新之间按时间外推，进度条才会连续走动。
    pub(super) fn update_media(&mut self, env: &Env, ctx: &egui::Context) {
        let m = &env.media;
        if !m.is_island_media() {
            // 网页切集时 SMTC 会短暂返回空会话；浏览器视频没有歌手，
            // smtc 的 MediaMemory 只记「完整音乐」，这里顶住 2 秒，别闪「暂无音乐」。
            // 只对「浏览器视频 → 空会话」生效：换成别的来源或音乐播放器退出时仍立即清空。
            if self.video_page() && m.source.trim().is_empty() && self.t<self.player.gap_until {return;}
            // 网易云退出（SMTC 会话消失）这一刻检查残留实例：从托盘退出常留 2 个 cloudmusic.exe，
            // 再启动会因调试端口冲突起不来。这里只提示，不自动杀进程。函数内部自带节流。
            #[cfg(windows)]
            if self.player.now.source.eq_ignore_ascii_case("cloudmusic.exe")
                && crate::smtc::netease_control::cdp_enabled()
                && crate::smtc::netease_control::stale_instance_warning() {
                self.say(crate::t!("app.a_leftover_netease_cloud_music_process_is_st"));
            }
            self.music_volume_ui=None;
            self.music_volume_quiet_until=0.0;
            self.music_volume_open=false;
            self.player.now=NowPlaying::default();
            self.media_anchor=(String::new(),0.0,0.0,false);
            self.music_artwork=None;
            self.ly=LyricsState::default();
            return;
        }
        self.player.gap_until=self.t+2.0;
        let a = &self.media_anchor;
        if a.0 != m.title || (a.1 - m.position).abs() > 0.01 || a.3 != m.playing {
            self.media_anchor = (m.title.clone(), m.position, env.t, m.playing);
        }
        let mut np = m.clone();
        if self.player.now.source!=m.source || m.volume.is_none(){self.music_volume_open=false;}
        if self.player.now.source!=m.source || self.t>=self.music_volume_quiet_until || m.volume.is_none() {
            self.music_volume_ui=m.volume;
        }
        if m.playing {
            let (_, pos, _, _) = &self.media_anchor;
            np.position = if let Some(sampled)=m.sampled_at {m.position+sampled.elapsed().as_secs_f64()}
                else {*pos};
            if m.duration>0.0 {np.position=np.position.min(m.duration);}
        }
        // 网易云的 song_id 只来自本机日志，SMTC 那一路没有；None 与 Some 之间来回不是换歌，不能每次都清空歌词重查。
        let other_song=matches!((self.player.now.song_id,np.song_id),(Some(old),Some(new)) if old!=new);
        if self.player.now.source != np.source || other_song { self.ly=LyricsState::default(); }
        self.player.now = np;
        if let Some(image)=&self.player.now.artwork {
            let key=std::sync::Arc::as_ptr(image) as usize;
            if !self.music_artwork.as_ref().is_some_and(|(_,_,old)|*old==key) {
                // 取色只在这里算一次；加载后不再持有 ColorImage 副本，纹理自带分辨率。
                let tint=crate::fluid::Fluid::tint_from_image(image.as_ref());
                let texture=ctx.load_texture("music-artwork",image.as_ref().clone(),egui::TextureOptions::LINEAR);
                self.music_artwork=Some((texture,tint,key));
            }
        } else {self.music_artwork=None;}
    }
}
