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
        use crate::core::ctl_layout;
        // 音乐页与浏览器视频页共用 page_media 的同一套控件几何（视频页的"词"换成"打开"、
        // 有进度条/切歌/播放，但没有音量与岛上歌词），所以控件玻璃都要上 GPU。
        let media=page==0 && self.subpage.is_none();
        let music=media && !self.video_page();
        let has=!self.player.now.title.is_empty();
        let arrow_y=self.nav_arrow_y();
        let glassy=self.glassy();
        // 几何一律来自 `ctl_layout`（页面绘制也读它）；这里只判断控件本帧是否存在。
        // - 日程编辑器/任务弹窗整页替换 panel_body，齿轮与翻页箭头都不画；
        // - 选择器打开时编辑器表单提前 return，Cal* 几何也要消失（否则空透镜压在滚轮上）。
        let chrome_gone=self.calendar.draft.is_some() || self.task_dialog.is_some();
        let editor=self.calendar.draft.as_ref().filter(|d|d.picker.is_none());
        Some(match ctl {
            Ctl::Gear=>{if chrome_gone {return None;} ctl_layout::static_geom(ctl)?}
            Ctl::Lyric=>{if !media||!has {return None;} ctl_layout::media_disc(ctl,glassy)?}
            Ctl::Prev=>{if !media||!has {return None;} ctl_layout::media_disc(ctl,glassy)?}
            Ctl::Play=>{if !media||!has {return None;} ctl_layout::media_disc(ctl,glassy)?}
            Ctl::Next=>{if !media||!has {return None;} ctl_layout::media_disc(ctl,glassy)?}
            Ctl::Volume=>{if !music||!has {return None;} ctl_layout::media_disc(ctl,glassy)?}
            Ctl::IslandLyrics=>{
                if !music||!has||self.side() {return None;}
                ctl_layout::static_geom(ctl)?
            }
            Ctl::NavL=>{if !self.nav_arrows_visible() || chrome_gone || self.subpage.is_some() {return None;} ctl_layout::nav_disc(false,arrow_y,glassy)}
            Ctl::NavR=>{if !self.nav_arrows_visible() || chrome_gone || self.subpage.is_some() {return None;} ctl_layout::nav_disc(true,arrow_y,glassy)}
            // 进度条圆钮：位置随播放进度移动（seek_geom 给出），拖动时放大成放大镜。
            Ctl::Seek=>{
                if !media||!has {return None;}
                let (x,y,_r)=self.seek_geom();
                let sp=self.seek_drag.pos.clamp(0.0,1.0);
                ctl_layout::seek_knob(x,y,glassy,sp)
            }
            Ctl::Focus=>{
                if page!=1 || self.subpage.is_some() {return None;}
                ctl_layout::focus_tab(true)
            }
            Ctl::Rest=>{
                if page!=1 || self.subpage.is_some() {return None;}
                ctl_layout::focus_tab(false)
            }
            // 额度页「添加账号」：只在无账号的引导态出现。
            Ctl::QuotaAdd=>{
                if page!=6 || self.subpage.is_some() || self.quota.config.selected_index().is_some() {return None;}
                ctl_layout::static_geom(ctl)?
            }
            // 日历页「＋ 新增」：编辑器打开时整页被表单替换，按钮随之消失。
            Ctl::CalAdd=>{
                if page!=CALENDAR_PAGE || self.calendar.draft.is_some() {return None;}
                ctl_layout::static_geom(ctl)?
            }
            Ctl::CalAllDay=>{
                if editor.is_none() {return None;}
                ctl_layout::static_geom(ctl)?
            }
            Ctl::CalRem0|Ctl::CalRem1|Ctl::CalRem2|Ctl::CalRem3|Ctl::CalRem4=>{
                let Some(d)=editor else {return None;};
                ctl_layout::cal_reminder(ctl.rem_index(), d.all_day)?
            }
            Ctl::CalDelete=>{
                if editor.is_none_or(|d|d.uid.is_none()) {return None;}
                ctl_layout::static_geom(ctl)?
            }
            Ctl::CalCancel=>{
                if editor.is_none() {return None;}
                ctl_layout::static_geom(ctl)?
            }
            Ctl::CalSave=>{
                if editor.is_none() {return None;}
                ctl_layout::static_geom(ctl)?
            }
            // 邮件页「全部/未读」滑动指示器：随弹簧在两段之间滑动、拉伸、按压果冻。
            Ctl::MailTab=>{
                if page!=5 || self.subpage.is_some() || self.mail.open_uid.is_some()
                    || self.mail.manage.trash_open || self.mail.accounts.is_empty() {return None;}
                let (list_x,tab_w,tab_gap,_,_)=self.mail_filter_layout();
                let s=self.mail_tab.pos.clamp(-0.25,1.25);
                let st=(self.mail_tab.vel.abs()*0.06).min(0.5);
                let sc=1.0+0.3*self.ctl_press[Ctl::MailTab.idx()].pos.clamp(0.0,1.3);
                ctl_layout::mail_tab(list_x,tab_w,tab_gap,s,st,sc)
            }
            // 「全部账号」筛选 chip：收件箱与回收站同一坐标，详情页工具栏不在时消失。
            Ctl::MailAccount=>{
                if page!=5 || self.subpage.is_some() || self.mail.open_uid.is_some()
                    || self.mail.accounts.is_empty() {return None;}
                let (_,_,_,acct_x,acct_w)=self.mail_filter_layout();
                ctl_layout::mail_account(acct_x,acct_w)
            }
            // 邮件页空态「去添加」：只在无账号的引导态出现。
            Ctl::MailSetup=>{
                if page!=5 || self.subpage.is_some() || !self.mail.accounts.is_empty() {return None;}
                ctl_layout::static_geom(ctl)?
            }
            Ctl::FocusReset=>{
                if page!=1 || self.subpage.is_some() {return None;}
                ctl_layout::static_geom(ctl)?
            }
            // 专注设置页两行时间加减按钮（extra_settings 的 category 2）。
            Ctl::FocusMinus0|Ctl::FocusPlus0|Ctl::FocusMinus1|Ctl::FocusPlus1=>{
                if page!=1 || self.subpage!=Some(1) {return None;}
                ctl_layout::static_geom(ctl)?
            }
            // 健康提醒页：设置按钮两模式共用，主按钮按当前模式只发布一个。
            Ctl::HealthSettings=>{
                if page!=2 || self.subpage.is_some() {return None;}
                ctl_layout::static_geom(ctl)?
            }
            Ctl::WaterDrink=>{
                if page!=2 || self.subpage.is_some() || self.sit_mode {return None;}
                ctl_layout::static_geom(ctl)?
            }
            Ctl::SitStand=>{
                if page!=2 || self.subpage.is_some() || !self.sit_mode {return None;}
                ctl_layout::static_geom(ctl)?
            }
            // 待办页顶部「添加」按钮。
            Ctl::TodoAdd=>{
                if page!=4 || self.subpage.is_some() {return None;}
                ctl_layout::static_geom(ctl)?
            }
            // 上游 v0.6.70：置物架/剪贴板分栏是静态选中填充，不做滑动透镜。
            Ctl::ShelfTabBar | Ctl::ShelfTab => return None,
            // 天气页「日出 / 日落」入口卡（第四张 stat_tile）。
            Ctl::WeatherSolar=>{
                if page!=WEATHER_PAGE || self.subpage.is_some() || self.weather.solar_open {return None;}
                ctl_layout::static_geom(ctl)?
            }
            // 日照视图顶部的「返回天气」胶囊。
            Ctl::WeatherBack=>{
                if page!=WEATHER_PAGE || self.subpage.is_some() || !self.weather.solar_open {return None;}
                ctl_layout::static_geom(ctl)?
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
    /// 本帧控件绘制套件快照：把玻璃态、GPU 就绪、控件弹簧与 GPU 归属一次性取出，
    /// 页面只与 `ControlKit` 打交道，不再各自判断 `glassy / ctl_on_gpu / ctl_scale`。
    pub(crate) fn controls(&self)->crate::paint::ControlKit{
        let mut scale=[1.0f32; CTL_N];
        let mut gpu=[false; CTL_N];
        for ctl in Ctl::ALL {scale[ctl.idx()]=self.ctl_scale(ctl);gpu[ctl.idx()]=self.ctl_on_gpu(ctl);}
        crate::paint::ControlKit::new(self.glassy(), self.ctl_glass_ready(), scale, gpu)
    }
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
