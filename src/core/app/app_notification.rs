//! App 的 notification 相关方法。
use super::*;

impl App {
    /// 设置窗口是独立窗口，主岛的提示它看不到：给它取一份当前提示与已显示时长。
    #[cfg_attr(not(test), allow(dead_code))] // 仅设置窗口/测试读取；production 构建未接线时保留
    pub(crate) fn toast_now(&self)->Option<(String,f32)>{
        let (message,at)=self.toast.as_ref()?;
        let elapsed=(self.t-at) as f32;
        (elapsed<=TOAST_SECS).then(||(message.clone(),elapsed))
    }

    pub(crate) fn compact_notices(&self)->bool {self.island_lyrics_active()&&!self.open&&!self.notice.as_ref().is_some_and(|a|a.meeting.is_some()||self.settings.notification_preview&&matches!(a.source,crate::extras::AlertSource::External(_)))}

    pub(super) fn notice_size(&self,a:&Alert)->(f32,f32) {
        if matches!(a.source, crate::extras::AlertSource::MailCode(..)) { return (270.0,60.0); }
        let (width,height)=if a.meeting.is_some(){(360.0,136.0)}else if a.source==crate::extras::AlertSource::Internal && a.title=="蓝牙设备"{(HUD_W,48.0)}else if a.is_hud(){(HUD_W,38.0)}else{(334.0,44.0)};
        (width,height)
    }

    /// 通知铃铛是否仍在停留，以及开始响的时刻（邮件提醒与新通知取较晚者）。
    pub(crate) fn notification_bell(&self)->Option<f64>{
        let mail=self.mail.bell_at.filter(|at|self.module_on(MAIL_PAGE)&&self.t<at+6.0);
        if self.t<self.bell.until {
            Some(mail.map_or(self.bell.at,|at|self.bell.at.max(at)))
        }else{mail}
    }

    /// 通知快照同步： hud_notice 按 title+at 变更才 clone，淡入淡出与紧凑宽度一起推进。
    pub(super) fn sync_notice_snapshot(&mut self, dt: f32) {
        // hud_notice 是实际绘制用的快照。按 title+at 比较同步：
        // 同类 HUD 切换（中文→英文、大写→小写）title 不变但每次 alert 都刷新
        // at=self.t，旧逻辑只比 title 导致绘制层永远显示第一次的内容。
        // 所有 notice 更新都是整条 Some(Alert) 替换并刷新 at，没有原地改 body
        // 不动 at 的路径，所以比 at 足够，且避免每帧比较可能很长的通知正文。
        // （draw_notice 需要 &mut self，其入参的 clone 无法省，这里仅变化时才 clone。）
        let content_changed=self.notice.as_ref().map(|a|(&a.title,a.at))
            !=self.hud_notice.as_ref().map(|a|(&a.title,a.at));
        let has_notice=self.notice.is_some();
        if content_changed||!has_notice {self.notice_details=false;}
        if content_changed {if let Some(a)=self.notice.as_ref(){self.hud_notice=Some(a.clone());}}
        self.hud_alpha=crate::core::frame::notice_alpha(self.hud_alpha,has_notice,dt);
        if !has_notice && self.hud_alpha<0.003 {self.hud_notice=None;}
        let compact=self.compact_notices();
        let notice_target=crate::core::frame::notice_width_target(
            compact,
            self.notice.as_ref().is_some_and(|a|a.messenger().is_some()),
            self.notice.is_some(),
            self.notification_bell().is_some(),
        );
        self.notice_width.target=notice_target;
        if compact {self.notice_width.step(dt);}else{self.notice_width.snap(0.0);self.notice_details=false;}
    }

    pub(super) fn notice_rect(&self,panel:Rect)->Option<Rect>{
        if !self.compact_notices(){return None;}
        let width=self.notice_width.pos-8.0;
        (width>0.5).then(||Rect::from_min_size(Pos2::new(panel.right()+8.0,panel.top()),Vec2::new(width,BAR_H)))
    }

    pub(super) fn notice_details_rect(&self,badge:Option<Rect>)->Option<Rect>{
        let a=self.hud_notice.as_ref().filter(|_|self.notice_details&&self.notice.is_some())?;
        let badge=badge?;let (width,height)=self.notice_size(a);
        let mut x=badge.left();
        // 岛体靠近屏幕右缘时，详情卡片向左展开，始终完整留在屏幕内。
        if let Some(screen)=self.screen {x=x.min(screen.right()-width-8.0).max(screen.left()+8.0);}
        Some(Rect::from_min_size(Pos2::new(x,badge.bottom()+6.0),Vec2::new(width,height)))
    }

    pub(super) fn toast_layer(&mut self, c: &Card, base_y:f32)->Option<Rect> {
        let Some((msg, at)) = self.toast.clone() else { return None };
        let e = (self.t - at) as f32;
        if e > TOAST_SECS {
            self.toast = None;
            return None;
        }
        let a = smoothstep(0.0, 0.16, e) * (1.0 - smoothstep(TOAST_SECS-0.4, TOAST_SECS, e));
        let rise = (1.0 - anim::ease_out_cubic(e / 0.3)) * 6.0;
        let msg=c.fit(&msg,size::BODY,W::Regular,310.0);
        let w = c.text_w(&msg, size::BODY, W::Regular) + 26.0;
        let tc = c.faded(a);
        let y = base_y + rise;
        tc.fill(PW / 2.0 - w / 2.0, y, w, 22.0, 11.0, Color32::from_rgb(44, 44, 48));
        tc.text(PW / 2.0, y + 15.0, &msg, size::BODY, W::Regular, theme::WHITE, H::Center);
        Some(tc.rect(PW/2.0-w/2.0,y,w,22.0))
    }
}
