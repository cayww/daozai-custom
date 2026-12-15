//! page/content 的 mail 相关方法。
use super::*;

impl App {
    // ---------------------------------------------------------------
    // 邮件：有验证码大卡时分栏，否则显示紧凑单行列表。
    // ---------------------------------------------------------------
    pub(crate) fn visible_mail_code(&self)->Option<&mail::Item> {
        self.mail.code_item().filter(|item|!self.mail.manage.trash_open && self.settings.mail_code && !self.mail_code_hidden(item) && self.mail_account_match(item))
    }
    pub(crate) fn mail_list_bounds(&self)->Rect {
        let left=if self.visible_mail_code().is_some(){182.0}else{36.0};
        Rect::from_min_max(Pos2::new(left,54.0),Pos2::new(380.0,122.0))
    }
    pub(crate) fn page_mail(&mut self, c: &Card, _env: &Env, cmds: &mut Vec<Cmd>) {
        let glassy=self.glassy();
        if self.mail.accounts.is_empty() {
            c.text(42.0, 60.0, crate::t!("pages.no_email_accounts"), 13.0, W::Bold, theme::WHITE, H::Left);
            let hint = c.fit(crate::t!("pages.add_an_account_in_settings_email"), 10.5, W::Regular, 344.0);
            c.text(42.0, 77.0, &hint, 10.5, W::Regular, theme::GRAY, H::Left);
            // GPU 玻璃分支：透镜由着色器画（真折射），这里只留命中区、悬停反馈和文字；
            // 没上 GPU 时退回矢量玻璃片（非液态皮肤本来就没有折射层）。
            let (go, gc) = if glassy && self.ctl_on_gpu(Ctl::MailSetup) {
                let go = c.hit(42.0, 88.0, 84.0, 26.0, "mail-setup");
                let (hover, _) = c.hover_t(&go);
                let gc = c.scaled(84.0, 101.0, self.ctl_scale(Ctl::MailSetup)).unsnapped();
                if hover > 0.01 {
                    let from = paint::chrome_mark(c);
                    gc.fill(42.0, 88.0, 84.0, 26.0, 13.0, Color32::from_white_alpha((12.0 + hover * 16.0) as u8));
                    paint::chrome_since(c, from);
                }
                (go, gc)
            } else if glassy {
                let r=c.hit(42.0,88.0,84.0,26.0,"mail-setup");
                let (hover,_)=c.hover_t(&r);
                let b=c.scaled(84.0,101.0,self.ctl_scale(Ctl::MailSetup)).unsnapped();
                paint::gpu_preview_chip(&b,42.0,88.0,84.0,26.0,13.0,
                    Color32::from_white_alpha((10.0+hover*14.0) as u8));
                (r,b)
            } else {
                capsule(c, 42.0, 88.0, 84.0, 26.0, "mail-setup", theme::BTN, theme::BTN_HOVER)
            };
            // 胶囊横跨 42..126，文字居中就是 84（原来写在 58，整个按钮看着偏左）。
            gc.text(84.0, 105.0, "去添加", size::BODY, W::Regular, theme::WHITE, H::Center);            if go.clicked() {
                self.open_mail_settings();
            }
            return;
        }

        self.mail_manage_tick();
        // 点开某封邮件 → 整块换成正文摘要，左上「返回」回到列表。
        if let Some((account, uid)) = self.mail.open_uid.clone() {
            match self.mail_rows()
                .iter()
                .find(|m| m.uid == uid && m.account.eq_ignore_ascii_case(&account))
                .cloned()
            {
                Some(item) => {
                    self.mail_detail(c, &item, cmds);
                    return;
                }
                None => self.mail.open_uid = None,
            }
        }
        let code=self.visible_mail_code().cloned();
        if let Some(raw)=&code {
            if glassy { paint::glass_chip(c, 36.0,36.0,140.0,86.0,11.0, 0.05); } else { c.fill(36.0,36.0,140.0,86.0,11.0,theme::CARD); }
            let hidden=self.mail_code_hidden(raw);
            let item=self.display_mail(raw);
            let value=item.code.as_deref().unwrap_or("••••••");
            c.text(46.0,51.0,crate::t!("pages.code"),10.5,W::Regular,theme::GRAY,H::Left);
            c.text(166.0,51.0,&c.fit(&item.from,10.5,W::Semibold,78.0),10.5,W::Semibold,theme::WHITE,H::Right);
            let code_size=23.0*(120.0/c.text_w(value,23.0,W::Bold)).min(1.0);
            c.text(46.0,75.0,value,code_size,W::Bold,theme::GREEN,H::Left);
            c.text(46.0,91.0,&c.fit(&item.subject,10.5,W::Regular,120.0),10.5,W::Regular,Color32::from_gray(190),H::Left);
            c.text(46.0,108.0,if hidden{crate::t!("pages.click_to_reveal")}else{crate::t!("pages.click_to_copy")},10.5,W::Regular,theme::DIM,H::Left);
            c.text(166.0,108.0,item.time.rsplit(' ').next().unwrap_or(&item.time),10.0,W::Regular,theme::GRAY,H::Right);
            c.hit(42.0,38.0,128.0,16.0,"mail-code-source").on_hover_text(format!("来自：{}\n{}\n收件邮箱：{}\n{}",item.from,item.subject,item.account,item.time));
            if c.hit(40.0,56.0,132.0,38.0,("mail-code",item.uid)).on_hover_text(format!("复制 {} 的验证码",item.from)).clicked(){if hidden{self.reveal_mail_code(raw);}else{cmds.push(Cmd::CopyOtp(value.to_string()));self.code_copied(value);}}        }
        use crate::mail_manage::{Action,Folder};
        let folder=self.mail.manage.folder();let trash=folder==Folder::Trash;
        #[cfg(feature = "sdk-js")]
        let extension = self.plugins.active_mail_view().map(|(id, layout)| (id.to_owned(), layout));
        #[cfg(not(feature = "sdk-js"))]
        let extension: Option<(String, crate::mail_manage_ui::MailView)> = None;
        let mut selected = None;
        if let Some((id, layout)) = &extension {
            let accounts: Vec<_> = self.mail.accounts.iter().filter(|a| a.enabled).collect();
            let current = self.mail.manage.view_account.as_ref().filter(|(owner, _)| owner == id)
                .and_then(|(_, email)| accounts.iter().position(|a| a.email.eq_ignore_ascii_case(email)))
                .map_or(0, |index| index + 1);
            let mut index = current;
            let y = 123.0;
            for (x, label, delta, hint) in [(176.0, "‹", accounts.len(), crate::t!("pages.previous_account")), (339.0, "›", 1, crate::t!("pages.next_account"))] {
                c.text(x + 8.0, y + 12.0, label, 12.0, W::Bold, theme::BLUE, H::Center);
                if c.hit(x, y, 16.0, 16.0, ("mail-view-account-step", x as i32))
                    .on_hover_text(hint).clicked()
                {
                    index = (current + delta) % (accounts.len() + 1);
                }
            }
            let address = index.checked_sub(1).map(|i| accounts[i].email.clone());
            let label = address.as_deref().map(|email| layout.aliases.get(&email.to_ascii_lowercase())
                .map_or(email, String::as_str)).unwrap_or(crate::t!("pages.all_accounts"));
            c.text(267.0, y + 12.0, &c.fit(label, 9.0, W::Regular, 144.0), 9.0, W::Regular, theme::WHITE, H::Center);
            let tooltip = crate::t!("pages.address_index_total_from",
                address = address.as_deref().unwrap_or(crate::t!("pages.all_accounts")),
                index = index+1, total = accounts.len()+1,
                from = layout.start_date.map_or(String::new(), |date| crate::t!("pages.from_date", date = date)));
            c.hit(193.0, y, 145.0, 16.0, "mail-view-account-current").on_hover_text(tooltip);
            self.mail.manage.view_account = address.as_ref().map(|email| (id.clone(), email.clone()));
            selected = address;
        } else {
            self.mail.manage.view_account = None;
        }
        let start = extension.as_ref().and_then(|(_, layout)| layout.start_date);
        let in_scope = |item: &mail::Item| selected.as_ref().is_none_or(|email| item.account.eq_ignore_ascii_case(email))
            && start.is_none_or(|date| item.received_unix
                .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0))
                .is_some_and(|received| received.with_timezone(&chrono::Local).date_naive() >= date));
        let show_unread = extension.as_ref().is_none_or(|(_, layout)| layout.show_unread);
        let list_bounds=self.mail_list_bounds();let list_x=list_bounds.left();let row_w=list_bounds.width()-12.0;
        let compact=code.is_none();let row_h=if compact{21.5}else{34.0};
        let all_count=self.mail.recent.iter().filter(|m| in_scope(m)&&self.mail_account_match(m)).count();
        let unread=self.mail.recent.iter().filter(|m|in_scope(m)&&self.mail_account_match(m)&&self.mail_seen(m,Folder::Inbox)==Some(false)).count();
        if trash{
            c.text(list_x+6.0,47.0,&format!("{} {}",if self.settings.mail_sync_operations{crate::t!("pages.trash")}else{"本机回收站"},self.mail.manage.trash.iter().filter(|m| in_scope(m)&&self.mail_account_match(m)).count()),10.5,W::Semibold,theme::WHITE,H::Left);
            // 回收站同样遵守账号筛选，这里补上同一个选框。
            let filter_label=match &self.mail.manage.account_filter{
                Some(email)=>Self::mail_account_label(email),
                None=>crate::t!("pages.all_accounts_2").to_string(),
            };
            let (hit_acct,b_acct)=if glassy && self.ctl_on_gpu(Ctl::MailAccount) {
                // 透镜由着色器出（真折射），这里只留命中区、悬停反馈和文字。
                let r=c.hit(182.0,33.0,100.0,19.0,"mail-account-filter");
                let (hover,_)=c.hover_t(&r);
                let b=c.scaled(232.0,42.5,self.ctl_scale(Ctl::MailAccount)).unsnapped();
                if hover>0.01 {
                    let from=paint::chrome_mark(c);
                    b.fill(182.0,33.0,100.0,19.0,9.5,Color32::from_white_alpha((12.0+hover*16.0) as u8));
                    paint::chrome_since(c,from);
                }
                (r,b)
            }else{
                let from=paint::chrome_mark(c);
                if glassy { paint::gpu_preview_chip(c,182.0,33.0,100.0,19.0,6.0,Color32::from_white_alpha(10)); }
                else { c.fill(182.0,33.0,100.0,19.0,6.0,theme::CARD); }
                paint::chrome_since(c,from);
                (c.hit(182.0,33.0,100.0,19.0,"mail-account-filter"),c.scaled_static(232.0,42.5,1.0))
            };
            b_acct.text(232.0,47.0,&c.fit(&filter_label,10.0,W::Semibold,96.0),10.0,W::Semibold,if self.mail.manage.account_filter.is_some(){theme::WHITE}else{theme::GRAY},H::Center);
            if hit_acct.on_hover_text(crate::t!("pages.choose_a_mail_account_to_view")).clicked(){
                self.mail.manage.account_menu=!self.mail.manage.account_menu;
            }
            c.text(375.0,47.0,"返回邮件",10.0,W::Regular,theme::BLUE,H::Right);            if c.hit(322.0,33.0,56.0,19.0,"mail-trash-back").clicked(){self.mail_toggle_trash();return;}
        }else{
            // 布局参数与 GPU 透镜几何共用 App::mail_filter_layout，避免文字与玻璃错位。
            let compact_code = code.is_some();
            let (_, tab_w, tab_gap, acct_x, acct_w) = self.mail_filter_layout();
            for (x,width,label,selected,id) in [
                (list_x,tab_w,crate::t!("pages.all_all_count", all_count = all_count),!self.mail.manage.unread_only,"mail-all"),
                (list_x+tab_w+tab_gap,tab_w,if show_unread {crate::t!("pages.unread_unread", unread = unread)}else{crate::t!("pages.unread").into()},self.mail.manage.unread_only,"mail-unread"),
            ]{
                // Pack-v2 demo 的 tab：选中的底是**一个滑动指示器透镜**（MailTab，
                // 随弹簧滑到当前段，滑动拉伸+按压果冻），不是每段一块静止玻璃。
                // GPU 未接管（非液态皮肤/兜底/回收站）时保留原来的静态选中片。
                let tab_gpu=glassy && self.ctl_on_gpu(Ctl::MailTab);
                if selected && !tab_gpu {
                    if glassy {
                        paint::gpu_preview_chip(c,x,33.0,width,19.0,6.0,Color32::from_white_alpha(28));
                    } else { c.fill(x,33.0,width,19.0,6.0,theme::BTN); }
                }
                c.text(x+width/2.0,47.0,&label,10.0,W::Semibold,if selected{theme::WHITE}else{theme::GRAY},H::Center);
                if c.hit(x,33.0,width,19.0,id).on_hover_text(crate::t!("pages.recent_emails_loaded_on_this_device")).clicked(){self.mail.manage.unread_only=id=="mail-unread";}
            }
            // 账号筛选：模式信息放进悬停提示。验证码态压缩到 48px，跟随 list_x。
            let filter_label=match &self.mail.manage.account_filter{
                Some(email)=>Self::mail_account_label(email),
                None=>if compact_code {crate::t!("pages.account").into()} else {crate::t!("pages.all_accounts_2").into()},
            };
            let (hit_acct,b_acct)=if glassy && self.ctl_on_gpu(Ctl::MailAccount) {
                // 透镜由着色器出（真折射），这里只留命中区、悬停反馈和文字。
                let r=c.hit(acct_x,33.0,acct_w,19.0,"mail-account-filter");
                let (hover,_)=c.hover_t(&r);
                let b=c.scaled(acct_x+acct_w/2.0,42.5,self.ctl_scale(Ctl::MailAccount)).unsnapped();
                if hover>0.01 {
                    let from=paint::chrome_mark(c);
                    b.fill(acct_x,33.0,acct_w,19.0,9.5,Color32::from_white_alpha((12.0+hover*16.0) as u8));
                    paint::chrome_since(c,from);
                }
                (r,b)
            }else{
                let from=paint::chrome_mark(c);
                if glassy { paint::gpu_preview_chip(c,acct_x,33.0,acct_w,19.0,6.0,Color32::from_white_alpha(10)); }
                else { c.fill(acct_x,33.0,acct_w,19.0,6.0,theme::CARD); }
                paint::chrome_since(c,from);
                (c.hit(acct_x,33.0,acct_w,19.0,"mail-account-filter"),c.scaled_static(acct_x+acct_w/2.0,42.5,1.0))
            };
            b_acct.text(acct_x+acct_w/2.0,47.0,&c.fit(&filter_label,10.0,W::Semibold,acct_w-4.0),10.0,W::Semibold,if self.mail.manage.account_filter.is_some(){theme::WHITE}else{theme::GRAY},H::Center);
            if hit_acct.on_hover_text(format!("选择要看的邮箱账号\n当前模式：{}",if self.settings.mail_sync_operations{"同步邮箱"}else{"仅本机"})).clicked(){
                self.mail.manage.account_menu=!self.mail.manage.account_menu;
            }
            if !compact_code { c.text(307.0,46.0,if self.settings.mail_sync_operations{"同步"}else{"仅本机"},8.0,W::Regular,theme::DIM,H::Center); }            let scope_ready = extension.is_none() || (selected.is_some() && start.is_none());
            let accounts_ready=self.mail.accounts.iter().any(|a|a.enabled
                && selected.as_ref().is_none_or(|email| a.email.eq_ignore_ascii_case(email))
                && self.mail_ready(&a.email,Folder::Inbox));
            let data_ready=self.mail_read_all_ready();
            let ready=scope_ready&&accounts_ready&&self.mail.manage.pending.is_empty()&&data_ready;
            let read_all_text = if compact_code {crate::t!("pages.read")} else {crate::t!("pages.mark_all_read")};
            c.text(378.0,47.0,&read_all_text,10.0,W::Regular,if ready{theme::BLUE}else{theme::DIM},H::Right);
            let hint = if extension.is_some() && start.is_some() {"有日期筛选时不支持批量标记，请逐封操作"}
                else if extension.is_some() && selected.is_none() {"请先选择具体邮箱"}
                else if extension.is_some() && self.settings.mail_sync_operations {"将当前邮箱的未读邮件全部标为已读，并同步到邮箱"}
                else if self.settings.mail_sync_operations {"将已连接邮箱的未读邮件全部标为已读"}
                else {"仅将当前范围内岛仔已加载的邮件标为已读，不更改邮箱"};
            let read_all_x = if compact_code { 330.0 } else { 325.0 };
            let read_all_w = 378.0 - read_all_x;
            if c.hit(read_all_x,33.0,read_all_w,19.0,"mail-read-all").on_hover_text(hint).clicked(){
                crate::extras::log_mail(&format!("read-all ready={ready} scope={scope_ready} data={data_ready} pending={} accounts={}",self.mail.manage.pending.len(),self.mail.accounts.len()));
                if ready{self.mail_manage_request(selected.as_deref(),Folder::Inbox,Action::ReadAll);}
                else if scope_ready&&data_ready&&accounts_ready{self.mail.manage.read_all_queued=true;self.mail.manage.message="正在同步邮件，完成后自动标记已读".into();}
                else{self.mail.manage.message="邮件状态还没同步完或筛选范围不支持批量标记".into();}            }
        }
        if !trash{
            let hit=c.hit(359.0,122.0,22.0,17.0,"mail-trash").on_hover_text(crate::t!("pages.trash"));
            crate::mail_manage_ui::trash_icon(c,370.0,130.0,if hit.hovered(){theme::WHITE}else{theme::GRAY});
            if hit.clicked(){self.mail_toggle_trash();return;}
        }
        if !self.mail.manage.message.is_empty(){
            c.text(42.0,134.0,&c.fit(&self.mail.manage.message,8.0,W::Regular,125.0),8.0,W::Regular,theme::GRAY,H::Left);
            if c.hit(40.0,123.0,130.0,16.0,"mail-manage-status").on_hover_text(crate::t!("pages.message_nclick_to_refresh_email_status", message = self.mail.manage.message)).clicked(){self.mail_manage_request(None,folder,Action::Load);}
        }
        let indices:Vec<_>=self.mail_rows().iter().enumerate().filter(|(_,m)|in_scope(m)&&self.mail_account_match(m)&&(trash||!self.mail.manage.unread_only||self.mail_seen(m,folder)==Some(false))).map(|(i,_)|i).collect();
        if indices.is_empty(){
            let message=if !self.mail.manage.pending.is_empty(){crate::t!("pages.syncing_email")}else if trash{crate::t!("pages.trash_is_empty")}else if self.mail.manage.unread_only{crate::t!("pages.no_unread_email")}else{crate::t!("pages.no_email_yet")};
            c.text(list_x+6.0,80.0,message,11.0,W::Regular,theme::GRAY,H::Left);return;
        }
        let mut content=egui::Ui::new(c.ui.ctx().clone(),egui::Id::unique(("mail-list",c.live)),
            egui::UiBuilder::new().max_rect(c.rect(list_bounds.left(),list_bounds.top(),list_bounds.width(),list_bounds.height())).layer_id(c.painter.layer_id()).style(c.ui.style().clone()));
        content.set_clip_rect(c.rect(list_bounds.left(),list_bounds.top(),list_bounds.width(),list_bounds.height()).intersect(c.painter.clip_rect()));
        content.set_opacity(c.painter.opacity());if !c.live{content.disable();}
        content.spacing_mut().item_spacing.y=0.0;content.spacing_mut().scroll.floating=false;content.spacing_mut().scroll.bar_width=4.0*c.s;
        content.visuals_mut().widgets.inactive.bg_fill=Color32::from_gray(80);
        egui::ScrollArea::vertical().id_salt(("mail-list-scroll",trash,self.mail.manage.unread_only,selected.as_deref(),start)).max_height(list_bounds.height()*c.s).auto_shrink([false,false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible).show_rows(&mut content,row_h*c.s,indices.len(),|ui,range|{
            let rows:Vec<_>=range.map(|i|self.mail_rows()[indices[i]].clone()).collect();
            for raw in rows{
                let item=self.display_mail(&raw);let hidden=self.mail_code_hidden(&raw);let seen=self.mail_seen(&raw,folder);
                let(rect,_)=ui.allocate_exact_size(egui::vec2(row_w*c.s,row_h*c.s),egui::Sense::hover());
                let mut row=Card::new(ui,rect.min,ui.clip_rect());row.s=c.s;row.live=c.live;
                let hit=row.hit(0.0,0.0,row_w,row_h-1.0,("mail-row",item.uid,item.account.as_str()));
                // 账号下拉展开时列表行不再画悬停高亮：行高亮是按鼠标位置手绘的，
                // 不经过 egui 的交互判定，遮罩拦不住它，会和菜单抢视觉焦点。
                let hovered=!self.mail.manage.account_menu&&ui.ctx().pointer_hover_pos().is_some_and(|p|rect.contains(p)&&ui.clip_rect().contains(p));
                let ready=self.mail_ready(&item.account,folder);let actions=trash||hovered&&ready;
                if hovered{row.fill(0.0,0.0,row_w,row_h-1.0,5.0,Color32::from_gray(29));}
                if seen==Some(false)&&!trash{row.circle(5.0,if compact{10.5}else{8.0},2.1,theme::BLUE);}
                let ink=if seen==Some(true){theme::GRAY}else{theme::WHITE};
                if compact{
                    row.text(12.0,14.0,&row.fit(&item.from,11.0,W::Semibold,57.0),11.0,W::Semibold,ink,H::Left);
                    let subject_w=(row_w-128.0-if hidden{32.0}else{0.0}).max(10.0);
                    let width=row.text(76.0,14.0,&row.fit(&item.subject,10.5,W::Regular,subject_w),10.5,W::Regular,if seen==Some(true){theme::GRAY}else{Color32::from_gray(210)},H::Left);
                    if hidden{row.fill(80.0+width,5.0,29.0,12.0,3.0,theme::BTN);row.text(94.5+width,14.0,crate::t!("pages.hidden"),8.0,W::Regular,theme::GRAY,H::Center);}
                }else{
                    row.text(12.0,12.0,&row.fit(&item.from,11.0,W::Semibold,row_w-65.0),11.0,W::Semibold,ink,H::Left);
                    row.text(12.0,27.0,&row.fit(&item.subject,10.0,W::Regular,row_w-20.0),10.0,W::Regular,theme::GRAY,H::Left);
                }
                let cy=if compact{10.0}else{8.0};let mut acted=false;
                if actions{
                    if trash{
                        row.text(row_w-5.0,cy+4.0,crate::t!("pages.restore"),10.0,W::Regular,if ready{theme::BLUE}else{theme::DIM},H::Right);
                        if row.hit(row_w-39.0,0.0,36.0,20.0,("mail-restore",item.uid,item.account.as_str())).clicked()&&ready{self.mail_manage_request(Some(&item.account),folder,Action::Move{uid:item.uid});acted=true;}
                    }else{
                        row.ring(row_w-35.0,cy,4.7,1.1,theme::GRAY);paint::check(&row,row_w-35.0,cy,6.0,if seen==Some(true){1.0}else{0.0},1.1,theme::GRAY);
                        if row.hit(row_w-45.0,0.0,20.0,20.0,("mail-seen",item.uid,item.account.as_str())).on_hover_text(if seen==Some(true){crate::t!("mail_reader.mark_unread")}else{crate::t!("mail_reader.mark_read")}).clicked(){self.mail_manage_request(Some(&item.account),folder,Action::Read{uid:item.uid,seen:seen!=Some(true)});acted=true;}
                        let remove=row.hit(row_w-24.0,0.0,21.0,20.0,("mail-delete",item.uid,item.account.as_str())).on_hover_text(if self.settings.mail_sync_operations{crate::t!("pages.move_to_account_trash")}else{crate::t!("pages.move_to_local_trash")});
                        crate::mail_manage_ui::trash_icon(&row,row_w-14.0,cy,if remove.hovered(){theme::RED}else{theme::GRAY});
                        if remove.clicked(){self.mail_manage_request(Some(&item.account),folder,Action::Move{uid:item.uid});acted=true;}
                    }
                }else{row.text(row_w-6.0,cy+4.0,item.time.rsplit(' ').next().unwrap_or(&item.time),10.0,W::Regular,theme::GRAY,H::Right);}
                row.seg((6.0,row_h-0.5),(row_w-6.0,row_h-0.5),0.5,Color32::from_gray(40));
                hit.clone().on_hover_text(crate::t!("pages.from_n_subject_nto_account_n_time", from = item.from, subject = item.subject, account = item.account, time = item.time));
                if hit.clicked()&&!acted{self.mail_open(&raw);}
            }
        });
        // 账号下拉：画在列表之后，点击空白处收起。
        if self.mail.manage.account_menu{
            // 菜单必须锚在账号 chip 上：以前写死 182，有验证码大卡时 chip 已挪到 278，
            // 菜单却还留在「全部」tab 下面。与按钮共用 mail_filter_layout。
            let (_,_,_,acct_x,acct_w)=self.mail_filter_layout();
            let menu_w=acct_w.max(100.0).min(380.0-acct_x-8.0);
            if c.hit(36.0,54.0,344.0,68.0,"mail-account-dismiss").clicked(){self.mail.manage.account_menu=false;}
            let accounts:Vec<String>=self.mail.accounts.iter().map(|a|a.email.clone()).take(6).collect();
            let rows=accounts.len()+1;
            c.fill(acct_x,54.0,menu_w,17.0*rows as f32,8.0,Color32::from_gray(24));
            let current=self.mail.manage.account_filter.clone();
            let mut pick=None;
            for (i,email) in std::iter::once(None).chain(accounts.iter().map(Some)).enumerate(){
                let y=54.0+17.0*i as f32;
                let selected=match (&current,email){(None,None)=>true,(Some(a),Some(b))=>a.eq_ignore_ascii_case(b),_=>false};
                let label=match email{Some(e)=>e.clone(),None=>crate::t!("pages.all_accounts_2").to_string()};
                let item_hit=c.hit(acct_x,y,menu_w,17.0,("mail-account-pick",i));
                if item_hit.hovered(){c.fill(acct_x+2.0,y+1.0,menu_w-4.0,15.0,5.0,Color32::from_gray(52));}
                if item_hit.clicked(){pick=Some(email.cloned());}
                c.text(acct_x+8.0,y+11.5,&c.fit(&label,9.5,W::Regular,menu_w-8.0),9.5,W::Regular,if selected{theme::BLUE}else{theme::WHITE},H::Left);
            }
            if let Some(choice)=pick{
                // 记住上次选的账号，重启后沿用（空 = 全部账号）。
                self.settings.mail_filter=choice.clone().unwrap_or_default();
                self.settings.save();
                self.mail.manage.account_filter=choice;
                self.mail.manage.account_menu=false;
            }
        }
    }
    /// 岛内邮件详情可滚动，也可以进入独立窗口阅读全文。
    pub(crate) fn mail_detail(&mut self, c: &Card, raw: &mail::Item, cmds: &mut Vec<Cmd>) {
        let glassy=self.glassy();
        let hidden=self.mail_code_hidden(raw);
        let display=self.display_mail(raw);let item=&display;
        let body=self.mail_body_lines(item);
        if glassy { paint::glass_chip(c, 36.0, 36.0, 347.0, 188.0, 11.0, 0.05); } else { c.fill(36.0, 36.0, 347.0, 188.0, 11.0, theme::CARD); }
        let back = c.hit(330.0, 42.0, 44.0, 14.0, ("mail-back", item.uid));
        let bh = c.hover_t(&back).0;
        c.text(374.0, 50.0, crate::t!("pages.back"), 10.5, W::Regular, if bh > 0.5 { theme::WHITE } else { theme::GRAY }, H::Right);
        if back.clicked() {
            self.mail.open_uid = None;
            return;
        }
        let folder=self.mail.manage.folder();let ready=self.mail_ready(&item.account,folder);
        let seen=self.mail_seen(raw,folder)==Some(true);
        let status=if folder==crate::mail_manage::Folder::Trash{crate::t!("pages.restore")}else if seen{crate::t!("mail_reader.mark_unread")}else{crate::t!("mail_reader.mark_read")};
        c.text(215.0,50.0,status,9.0,W::Regular,if ready{theme::BLUE}else{theme::DIM},H::Right);
        if c.hit(166.0,39.0,50.0,18.0,("mail-detail-seen",item.uid)).clicked()&&ready{
            let action=if folder==crate::mail_manage::Folder::Trash{crate::mail_manage::Action::Move{uid:item.uid}}else{crate::mail_manage::Action::Read{uid:item.uid,seen:!seen}};
            self.mail_manage_request(Some(&item.account),folder,action);
        }
        if folder==crate::mail_manage::Folder::Inbox{
            c.text(252.0,50.0,crate::t!("pages.delete"),9.0,W::Regular,if ready{theme::RED}else{theme::DIM},H::Right);
            if c.hit(220.0,39.0,35.0,18.0,("mail-detail-delete",item.uid)).on_hover_text(if self.settings.mail_sync_operations{crate::t!("pages.move_to_account_trash")}else{crate::t!("pages.move_to_local_trash")}).clicked()&&ready{self.mail_manage_request(Some(&item.account),folder,crate::mail_manage::Action::Move{uid:item.uid});}
        }
        let from = c.fit(&item.from, 11.5, W::Semibold, 112.0);
        c.text(46.0, 50.0, &from, 11.5, W::Semibold, theme::WHITE, H::Left);
        let read=c.hit(266.0,42.0,60.0,14.0,("mail-read",&item.account,item.uid)).on_hover_text(crate::t!("pages.read_the_full_message_in_a_separate_window"));
        c.text(324.0,50.0,crate::t!("pages.open_email"),10.5,W::Regular,if read.hovered(){theme::BLUE}else{theme::GRAY},H::Right);
        if read.clicked(){self.mail_open_reader(raw);}
        let subject = c.fit(&item.subject, 13.5, W::Semibold, 328.0);
        c.text(46.0, 73.0, &subject, 13.5, W::Semibold, theme::WHITE, H::Left);
        c.hit(46.0,58.0,328.0,20.0,("mail-subject",&item.account,item.uid)).on_hover_text(&item.subject);
        c.text(374.0, 92.0, &item.time, 10.0, W::Regular, Color32::from_gray(170), H::Right);
        let account=crate::t!("pages.to_account", account = item.account);
        c.text(46.0,92.0,&c.fit(&account,10.0,W::Regular,230.0),10.0,W::Regular,Color32::from_gray(175),H::Left);
        c.hit(46.0,80.0,230.0,16.0,("mail-account",&item.account,item.uid)).on_hover_text(&account);

        // 正文和链接共用滚动区域，会议与验证码操作保留在底部。
        let mut content=egui::Ui::new(c.ui.ctx().clone(),egui::Id::unique(("mail-content",&item.account,item.uid,c.live)),
            egui::UiBuilder::new().max_rect(c.rect(46.0,104.0,328.0,90.0)).layer_id(c.painter.layer_id()).style(c.ui.style().clone()));
        content.set_clip_rect(c.rect(46.0,104.0,328.0,90.0).intersect(c.painter.clip_rect()));
        content.set_opacity(c.painter.opacity());
        if !c.live {content.disable();}
        content.spacing_mut().item_spacing.y=6.0*c.s;
        content.style_mut().spacing.scroll.floating=false;
        content.spacing_mut().scroll.bar_width=4.0*c.s;
        egui::ScrollArea::vertical().id_salt(("mail-body",&item.account,item.uid)).max_height(90.0*c.s).auto_shrink([false,false]).show(&mut content,|ui|{
            if !body.is_empty() {
                crate::mail_reader::body_ui(ui,body.as_ref(),11.5*c.s);
            }else if item.links.is_empty(){
                ui.label(egui::RichText::new(crate::t!("pages.this_email_has_no_body")).font(c.font(12.0,W::Regular)).color(theme::DIM));
            }
            for link in &item.links {
                let text=format!("{} ↗",c.fit(&link.label,12.0,W::Regular,295.0));
                if ui.add(egui::Link::new(egui::RichText::new(text).font(c.font(12.0,W::Regular)).color(theme::BLUE))).on_hover_text(&link.url).clicked(){
                    cmds.push(Cmd::OpenUrl(link.url.clone()));
                }
            }
        });

        if !self.mail.manage.message.is_empty(){
            c.text(46.0,229.0,&c.fit(&self.mail.manage.message,8.0,W::Regular,130.0),8.0,W::Regular,theme::GRAY,H::Left);
            c.hit(44.0,219.0,132.0,15.0,"mail-detail-status").on_hover_text(&self.mail.manage.message);
        }
        // 底部一行：会议时间（绿）优先，其次验证码（点一下复制）。
        c.seg((46.0,199.0),(374.0,199.0),0.6,Color32::from_gray(48));
        let y = 214.0;
        if hidden {
            c.text(46.0,y,crate::t!("pages.code_hidden_it_may_still_be_valid"),11.0,W::Regular,theme::GRAY,H::Left);
            c.text(374.0,y,crate::t!("pages.reveal_for_15s"),10.5,W::Regular,theme::BLUE,H::Right);
            if c.hit(290.0,y-14.0,86.0,24.0,("mail-reveal",item.uid)).clicked(){self.reveal_mail_code(raw);}
        } else if let Some(m) = &item.meeting {
            let ignored=self.mail_event_ignored(m);
            c.text(46.0,y,&format!("{} · {}",if ignored{crate::t!("pages.ignored")}else{crate::t!("pages.event")},m.at),10.5,W::Regular,if ignored{theme::DIM}else{theme::GREEN},H::Left);
            let label=if ignored{crate::t!("pages.restore_2")}else{crate::t!("pages.ignore")};
            c.text(374.0,y,label,10.5,W::Regular,theme::GRAY,H::Right);
            if c.hit(316.0,y-14.0,60.0,24.0,("mail-ignore-event",item.uid)).on_hover_text(&m.title).clicked(){self.toggle_mail_event(m);}
        } else if let Some(code) = &item.code {
            let label = crate::t!("pages.code_code", code = code);
            let w = c.text(46.0, y, &label, 13.0, W::Semibold, theme::GREEN, H::Left);
            c.text(46.0 + w + 6.0, y, crate::t!("pages.click_to_copy"), 10.5, W::Regular, theme::DIM, H::Left);
            let hit = c.hit(42.0, y - 14.0, w + 14.0 + c.text_w(crate::t!("pages.click_to_copy"), 10.5, W::Regular), 24.0, ("mail-detail-code", item.uid));
            if hit.clicked() {
                cmds.push(Cmd::CopyOtp(code.clone()));
                self.code_copied(code);
            }
        }
    }
}
