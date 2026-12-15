//! App 的 ctl 相关方法。
use super::*;

impl App {
    /// 进度条底槽的 (x, 宽, y)（面板局部坐标），和 pages.rs `page_media` 同一套公式。
    pub(crate) fn seek_bar_geom(&self)->(f32,f32,f32){
        let with_lyrics=!self.player.now.title.is_empty() && self.show_lyrics && !self.video_page();
        if with_lyrics {(44.0,176.0,82.0)}else{(96.0,221.0,92.6)}
    }
    /// 进度条圆钮的圆心与半径（面板局部坐标），和 pages.rs `page_media` 同一套公式。
    /// GPU 玻璃圆钮与矢量圆钮共用它，保证逐像素对齐。
    pub(crate) fn seek_geom(&self)->(f32,f32,f32){
        let (bx,bw,by)=self.seek_bar_geom();
        let np=&self.player.now;
        // 拖动中的实时值优先 —— 否则拖动时填充条跟手跑、GPU 圆钮停在旧位置。
        let pending=self.music_seek_drag.or_else(||self.music_seek_ui.as_ref().filter(|(_,t)|*t==np.title).map(|(t,_)|*t));
        let restart=self.music_restart_at.filter(|at|self.t<at+1.5).map(|at|(self.t-at).max(0.0));
        let position=pending.unwrap_or_else(||match restart {
            Some(fresh) if np.position>fresh+1.0 => fresh,
            _ => np.position,
        });
        let frac=if np.duration>0.0 {(position/np.duration).clamp(0.0,1.0) as f32}else{0.0};
        (bx+bw*frac, by, 5.5)
    }
    /// 控件在面板局部坐标里的几何：(矩形, 圆角)。不显示的控件返回 `None`。
    /// `page` 参数用于翻页过渡计算旧页控件；常规绘制传 `self.page`。
    ///
    /// 坐标必须和 pages.rs / `nav()` / `panel_body()` 里画的那一份**逐像素一致**，
    /// 否则玻璃会错开自己的图标。
    pub(crate) fn ctl_geom(&self,ctl:Ctl)->Option<(Rect,f32)>{
        self.ctl_geom_for(ctl,self.page)
    }
    pub(super) fn ctl_geom_for(&self,ctl:Ctl,page:usize)->Option<(Rect,f32)>{
        // 音乐页与浏览器视频页共用 page_media 的同一套控件几何（视频页的"词"换成"打开"、
        // 有进度条/切歌/播放，但没有音量与岛上歌词），所以控件玻璃都要上 GPU ——
        // 以前这里写死 `!video_page()`，导致视频进度条只剩矢量白点、没有液态折射。
        let media=page==0 && self.subpage.is_none();
        let music=media && !self.video_page();
        let has=!self.player.now.title.is_empty();
        let disc=|x:f32,y:f32,r:f32|(Rect::from_center_size(Pos2::new(x,y),Vec2::splat(r*2.0)),r);
        let arrow_y=self.nav_arrow_y();
        // 前景样式会影响宿主实际画出来的控件形状，材质拿到的 ctl_rect/radius 必须
        // 与宿主这一帧画的那一份一致（上游 controls.rs 从实际绘制登记，同理）：
        // - 媒体圆钮：玻璃风格半径 11.5，普通皮肤前景半径 12.5（且只在 hover 画圈）；
        // - 翻页箭头：玻璃风格半径 12，普通皮肤前景是半径 9 的实心圆；
        // - 进度条圆钮：玻璃风格是 28×20 胶囊，普通皮肤前景是半径 4.5 的小圆点。
        // 不一致时材质会在宿主按钮外多画一层更大/形状不同的控件底板（两层观感）。
        let media_r = if self.glassy() { MEDIA_CTL_R } else { 12.5 };
        let nav_r = if self.glassy() { 12.0 } else { 9.0 };
        // 日程编辑器/任务弹窗整页替换 panel_body，齿轮与翻页箭头都不画 ——
        // 几何也要跟着消失，否则 GPU 会画出一颗没有图标的空透镜。
        let chrome_gone=self.calendar.draft.is_some() || self.task_dialog.is_some();
        // 日程编辑器整页替换 panel_body：日期/时间选择器打开时表单提前 return 不画，
        // 若这里仍发布 Cal* 几何，HLSL 只剩一圈白边，落在日历网格/时间滚轮上成空心胶囊。
        let editor=self.calendar.draft.as_ref().filter(|d|d.picker.is_none());
        Some(match ctl {
            Ctl::Gear=>{if chrome_gone {return None;} disc(394.0,18.0,13.0)}
            Ctl::Lyric=>{if !media||!has {return None;} disc(74.0,118.0,media_r)}
            Ctl::Prev=>{if !media||!has {return None;} disc(162.0,118.0,media_r)}
            Ctl::Play=>{if !media||!has {return None;} disc(210.5,118.0,media_r)}
            Ctl::Next=>{if !media||!has {return None;} disc(258.0,118.0,media_r)}
            Ctl::Volume=>{if !music||!has {return None;} disc(367.0,118.0,media_r)}
            Ctl::IslandLyrics=>{
                if !music||!has||self.side() {return None;}
                (Rect::from_min_size(Pos2::new(279.0,108.0),Vec2::new(68.0,20.0)),10.0)
            }
            Ctl::NavL=>{if !self.nav_arrows_visible() || chrome_gone || self.subpage.is_some() {return None;} disc(21.0,arrow_y,nav_r)}
            Ctl::NavR=>{if !self.nav_arrows_visible() || chrome_gone || self.subpage.is_some() {return None;} disc(398.0,arrow_y,nav_r)}
            // 进度条圆钮：位置随播放进度移动，和 pages.rs 共用 seek_geom() 保证对齐。
            // 形状按 LiquidGlass-Pack-v2 的滑块圆钮标准：未拖是横向小胶囊（50×36 的
            // 比例 → 本坐标 28×20）、不着重放大（mag=1，就是一块浅玻璃）；拖动时整体
            // ×(1+0.9·sp)≈1.9 变成放大镜（mag 同步 1→1.9），压在进度条上自然透出
            // 「左半已播色、右半未播色」的折射，不用额外的着色通道。
            Ctl::Seek=>{
                if !media||!has {return None;}
                let (x,y,_r)=self.seek_geom();
                if !self.glassy() {
                    // 普通皮肤前景的进度条圆钮是半径 4.5 的小圆点（拖动也不放大），
                    // 几何与它逐像素对齐；否则材质会按 28×20 胶囊画一层大玻璃片。
                    return Some((Rect::from_center_size(Pos2::new(x,y),Vec2::splat(9.0)),4.5));
                }
                let sp=self.seek_drag.pos.clamp(0.0,1.0);
                let k=1.0+0.9*sp;
                (Rect::from_center_size(Pos2::new(x,y),Vec2::new(28.0*k,20.0*k)),10.0*k)
            }
            // 专注页「专注 / 休息」分段按钮：中心点的 x 由调用时传入的布局决定，
            // 这里给出固定锚点（和 pages.rs page_focus 的分段按钮一致）。
            Ctl::Focus=>{
                if page!=1 || self.subpage.is_some() {return None;}
                focus_tab_geom(true)
            }
            Ctl::Rest=>{
                if page!=1 || self.subpage.is_some() {return None;}
                focus_tab_geom(false)
            }
            // 额度页「添加账号」：只在无账号的引导态出现（quota_ui 同一条件）。
            Ctl::QuotaAdd=>{
                if page!=6 || self.subpage.is_some() || self.quota.config.selected_index().is_some() {return None;}
                (Rect::from_min_size(Pos2::new(43.0,92.0),Vec2::new(94.0,24.0)),12.0)
            }
            // 日历页「＋ 新增」：编辑器打开时整页被表单替换，按钮随之消失。
            Ctl::CalAdd=>{
                if page!=CALENDAR_PAGE || self.calendar.draft.is_some() {return None;}
                (Rect::from_min_size(Pos2::new(101.0,9.0),Vec2::new(46.0,18.0)),9.0)
            }
            // 日程编辑器（calendar_editor.rs 同一套坐标）。编辑器替换了 panel_body，
            // 齿轮/箭头本就不画，所以这里没有 chrome 控件，槽位很宽裕。
            Ctl::CalAllDay=>{
                if editor.is_none() {return None;}
                (Rect::from_min_size(Pos2::new(294.0,72.0),Vec2::new(76.0,21.0)),10.5)
            }
            Ctl::CalRem0|Ctl::CalRem1|Ctl::CalRem2|Ctl::CalRem3|Ctl::CalRem4=>{
                let Some(d)=editor else {return None;};
                let i=ctl.rem_index();
                // 分段数量与宽度随「全天」变：全天 2 个 126 宽，否则 5 个 54 宽。
                let (count,width)=if d.all_day {(2usize,126.0)}else{(5usize,54.0)};
                if i>=count {return None;}
                let x=86.0+i as f32*(width+3.0);
                (Rect::from_min_size(Pos2::new(x,136.0),Vec2::new(width,21.0)),10.5)
            }
            Ctl::CalDelete=>{
                if editor.is_none_or(|d|d.uid.is_none()) {return None;}
                (Rect::from_min_size(Pos2::new(43.0,188.0),Vec2::new(82.0,22.0)),11.0)
            }
            Ctl::CalCancel=>{
                if editor.is_none() {return None;}
                (Rect::from_min_size(Pos2::new(224.0,188.0),Vec2::new(64.0,22.0)),11.0)
            }
            Ctl::CalSave=>{
                if editor.is_none() {return None;}
                (Rect::from_min_size(Pos2::new(298.0,188.0),Vec2::new(72.0,22.0)),11.0)
            }
            // 邮件页「全部/未读」滑动指示器（Pack-v2 demo 的 tab）：单个透镜随弹簧
            // 在两段之间滑动，滑动时横向拉伸、纵向略压（st），按压果冻（sc）。
            // 段中心：list_x+26 与 list_x+82 —— 透镜中心必须逐像素对齐文字。
            Ctl::MailTab=>{
                if page!=5 || self.subpage.is_some() || self.mail.open_uid.is_some()
                    || self.mail.manage.trash_open || self.mail.accounts.is_empty() {return None;}
                let (list_x,tab_w,tab_gap,_,_)=self.mail_filter_layout();
                let s=self.mail_tab.pos.clamp(-0.25,1.25);
                let st=(self.mail_tab.vel.abs()*0.06).min(0.5);
                let sc=1.0+0.3*self.ctl_press[Ctl::MailTab.idx()].pos.clamp(0.0,1.3);
                let w=tab_w*(1.0+st)*sc;
                let h=(19.0*(1.0-st*0.35)*sc).min(19.0);
                // 透镜中心 = 当前段中心，逐像素对齐 pages.rs 的文字（滑动位置随 s）。
                // 圆角跟宿主选中的静态底片一致（半径 6），否则材质画成 9.5 胶囊会叠出两层不同形状。
                (Rect::from_center_size(Pos2::new(list_x+tab_w/2.0+(tab_w+tab_gap)*s,42.5),Vec2::new(w,h)),(h*0.5).min(6.0))
            }
            // 「全部账号」筛选 chip：收件箱与回收站同一坐标（pages.rs 两个分支共用）。
            // 邮件详情页整页换正文，工具栏不在，几何随之消失。
            Ctl::MailAccount=>{
                if page!=5 || self.subpage.is_some() || self.mail.open_uid.is_some()
                    || self.mail.accounts.is_empty() {return None;}
                let (_,_,_,acct_x,acct_w)=self.mail_filter_layout();
                // 宿主账号筛选底片是圆角 6 的圆角块（不是胶囊），材质底板沿用同一圆角。
                (Rect::from_min_size(Pos2::new(acct_x,33.0),Vec2::new(acct_w,19.0)),6.0)
            }
            // 邮件页空态「去添加」：只在无账号的引导态出现（pages.rs page_mail 同一条件）。
            Ctl::MailSetup=>{
                if page!=5 || self.subpage.is_some() || !self.mail.accounts.is_empty() {return None;}
                (Rect::from_min_size(Pos2::new(42.0,88.0),Vec2::new(84.0,26.0)),13.0)
            }
            // 专注页刷新时间圆钮（pages.rs page_focus 的 f-reset）。
            Ctl::FocusReset=>{
                if page!=1 || self.subpage.is_some() {return None;}
                disc(329.0,50.0,11.0)
            }
            // 专注设置页两行时间加减按钮（extras.rs page_settings category 2）。
            Ctl::FocusMinus0=>{if page!=1 || self.subpage!=Some(1) {return None;} (Rect::from_min_size(Pos2::new(131.0,53.0),Vec2::new(27.0,19.0)),9.5)}
            Ctl::FocusPlus0=>{if page!=1 || self.subpage!=Some(1) {return None;} (Rect::from_min_size(Pos2::new(255.0,53.0),Vec2::new(27.0,19.0)),9.5)}
            Ctl::FocusMinus1=>{if page!=1 || self.subpage!=Some(1) {return None;} (Rect::from_min_size(Pos2::new(131.0,76.0),Vec2::new(27.0,19.0)),9.5)}
            Ctl::FocusPlus1=>{if page!=1 || self.subpage!=Some(1) {return None;} (Rect::from_min_size(Pos2::new(255.0,76.0),Vec2::new(27.0,19.0)),9.5)}
            // 健康提醒页：设置按钮两Mode共用，主按钮按当前模式只发布一个。
            Ctl::HealthSettings=>{
                if page!=2 || self.subpage.is_some() {return None;}
                (Rect::from_min_size(Pos2::new(111.0,98.0),Vec2::new(66.0,25.0)),12.5)
            }
            Ctl::WaterDrink=>{
                if page!=2 || self.subpage.is_some() || self.sit_mode {return None;}
                (Rect::from_min_size(Pos2::new(43.0,98.0),Vec2::new(62.0,25.0)),12.5)
            }
            Ctl::SitStand=>{
                if page!=2 || self.subpage.is_some() || !self.sit_mode {return None;}
                (Rect::from_min_size(Pos2::new(43.0,98.0),Vec2::new(62.0,25.0)),12.5)
            }
            // 待办页顶部「添加」按钮：与 page_todo 的 material_capsule 同坐标
            // （326,34,45,18，胶囊半径 9）。旧的「加一个/改一下」两个按钮已随
            // 整卡内联新建移除，这里不能再按旧坐标发布透镜，否则会在已完成统计
            // 文字下方多出一块空玻璃。
            Ctl::TodoAdd=>{
                if page!=4 || self.subpage.is_some() {return None;}
                (Rect::from_min_size(Pos2::new(326.0,34.0),Vec2::new(45.0,18.0)),9.0)
            }
            // 上游 v0.6.70：置物架/剪贴板分栏是静态选中填充，不做滑动透镜。
            Ctl::ShelfTabBar | Ctl::ShelfTab => return None,
            // 天气页「日出 / 日落」入口卡：第四张 stat_tile，300,77 起 84×34 圆角 9
            // （与 weather_ui::paint_forecast 的 tx[1] 同源）。展开日照视图后预报页
            // 整块淡出，透镜也跟着撤掉，否则会有一块空玻璃压在日照视图上。
            Ctl::WeatherSolar=>{
                if page!=WEATHER_PAGE || self.subpage.is_some() || self.weather.solar_open {return None;}
                (Rect::from_min_size(Pos2::new(300.0,77.0),Vec2::new(84.0,34.0)),9.0)
            }
            // 日照视图顶部的「返回天气」胶囊（weather_ui::paint_sun_times 同一套坐标）。
            // 只在日照视图展开时存在，收起后不留空透镜。
            Ctl::WeatherBack=>{
                if page!=WEATHER_PAGE || self.subpage.is_some() || !self.weather.solar_open {return None;}
                (Rect::from_min_size(Pos2::new(34.0,37.0),Vec2::new(76.0,19.0)),9.5)
            }
        })
    }
    /// 翻页箭头只在可见页 ≥ 2 时画（见 `nav()`）。
    pub(super) fn nav_shown(&self)->bool{
        self.settings.page_order.iter().zip(self.settings.visible_pages.iter()).filter(|(_,on)|**on).count()>=2
    }
    /// 指针是不是正按在这块矩形上。用真实指针位置算，而不是 egui 的 response ——
    /// GPU pass 在页面绘制**之前**跑，那时候 response 还不存在。
    pub(super) fn pointer_down_on(&self,rect:Rect,env:&Env)->bool{
        self.ctl_down && env.cursor.is_some_and(|p|rect.contains(p))
    }
    /// 控件的绘制缩放：入场 + 按压。
    ///
    /// 文字弹簧死区已放宽到 2%（`TEXT_SCALE_DEADZONE`）：按压 5.5% 的缩放明显超出
    /// 死区，按钮文字（专注/休息等）会跟着一起弹；只有 <2% 的回弹尾振被冻结，
    /// 避免松手后文字逐帧重采样发虚。
    pub(crate) fn ctl_scale(&self,ctl:Ctl)->f32{
        let i=ctl.idx();
        let sk=self.settings.liquid_spring.clamp(0.2,3.0);
        let appear=0.94+0.06*self.ctl_appear[i].pos.clamp(0.0,1.15);
        // 按压幅度上限 5.5%：超过文字死区（文字跟随），又不会把按钮撑得过大。
        let press=(CTL_PRESS_SCALE*sk*self.ctl_press[i].pos.clamp(0.0,1.3)).min(0.055);
        if ctl==Ctl::Seek {return appear*(1.0+press*0.5);}
        appear*(1.0+press)
    }
    pub(crate) fn ctl_on_gpu(&self,ctl:Ctl)->bool{!self.old_page_render && self.ctl_gpu[ctl.idx()]}
    /// 翻页箭头的锚点：`nav()` 的点击区与 `ctl_geom()` 的 GPU 透镜必须逐像素一致，
    /// 否则切页/换停靠后图标与可点区域错开。统一从这里取，不各自算一份。
    pub(crate) fn nav_arrow_y(&self)->f32 {
        let anchor_y=if self.page==6||self.page==8 {88.0} else {68.0};
        match self.dock() {
            model::Dock::Top=>anchor_y,
            model::Dock::Bottom=>self.h.pos-PH+anchor_y,
            model::Dock::Left|model::Dock::Right=>anchor_y+(self.h.pos-PH)/2.0,        }
    }
}
