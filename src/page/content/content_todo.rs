//! page/content 的 todo 相关方法。
use super::*;

impl App {
    // ================= 待办 =================
    pub(crate) fn page_todo(&mut self, c: &Card, env: &Env, _cmds: &mut Vec<Cmd>) {
        let glassy=self.glassy();
        // 今天未完成优先，已完成沉底；不在今天的重复待办变暗显示、不能勾选。
        let (done, total) = self.todos.progress(&env.today);
        let order = self.todos.display_order(&env.today);
        let count = order.len();
        let pop = self.todo_pop.pos.abs().min(0.4);
        let hc = c.scaled_text(60.0, 50.0, 1.0 + pop * 0.25, 1.0);
        let w = hc.text(42.0, 61.0, &format!("{done}"), size::HERO, W::Bold, if done > 0 && done == total { theme::GREEN } else { theme::WHITE }, H::Left);
        hc.text(42.0 + w, 61.0, &format!("/{total}"), size::HERO, W::Bold, theme::WHITE, H::Left);
        c.text(42.0, 78.0, crate::t!("pages.done"), size::SMALL, W::Regular, theme::GRAY, H::Left);

        if self.settings.calendar_read_tasks {
            let synced = self.synced_tasks().count();
            if synced > 0 {
                c.text(41.0, 128.0, &crate::t!("pages.caldav_tasks_read_only", n = synced),
                    size::SMALL, W::Regular, theme::GRAY, H::Left);
            }
        }
        let can_edit = !self.todos.items.is_empty() && !self.adding && self.editing.is_none();
        let add_ctl = Ctl::TodoAdd;
        let (add, ac) = if glassy {
            let add = c.hit(41.0, 96.0, 74.0, 26.0, "t-add");
            let (hv, _) = c.hover_t(&add);
            let add_s = self.ctl_scale(add_ctl);
            let ac = c.scaled_text(78.0, 109.0, add_s, add_s);
            if !self.ctl_on_gpu(add_ctl) {
                paint::gpu_preview_chip(&ac, 41.0, 96.0, 74.0, 26.0, 13.0,
                    Color32::from_white_alpha((12.0 + 16.0 * hv) as u8));
            }
            (add, ac)
        } else {
            capsule(c, 41.0, 96.0, 74.0, 26.0, "t-add", theme::BTN, theme::BTN_HOVER)
        };
        paint::plus(&ac, 56.0, 109.0, 6.2, theme::WHITE, Color32::BLACK);
        ac.text(67.0, 112.5, crate::t!("pages.add"), size::BODY, W::Regular, theme::WHITE, H::Left);
        let edit_ctl = Ctl::TodoEdit;
        let (edit, edc) = if glassy && can_edit {
            let edit = c.hit(121.0, 96.0, 68.0, 26.0, "t-edit");
            let (hv, _) = c.hover_t(&edit);
            let edit_s = self.ctl_scale(edit_ctl);
            let edc = c.scaled_text(155.0, 109.0, edit_s, edit_s);
            if !self.ctl_on_gpu(edit_ctl) {
                paint::gpu_preview_chip(&edc, 121.0, 96.0, 68.0, 26.0, 13.0,
                    Color32::from_white_alpha((12.0 + 16.0 * hv) as u8));
            }
            (edit, edc)
        } else {
            let ec = if can_edit { c.clone() } else { c.faded(0.45) };
            capsule(&ec, 121.0, 96.0, 68.0, 26.0, "t-edit", theme::BTN, if can_edit { theme::BTN_HOVER } else { theme::BTN })
        };
        if self.todo_choosing{paint::close(&edc,135.0,109.0,3.5,theme::WHITE);}else{paint::pencil(&edc,135.0,109.0,11.0,theme::WHITE);}
        edc.text(145.0, 112.5, if self.todo_choosing{crate::t!("avoidance.cancel")}else{crate::t!("pages.edit")}, size::BODY, W::Regular, theme::WHITE, H::Left);

        if glassy { paint::glass_chip(c, 196.0, 31.0, 181.0, 93.0, 12.0, 0.05); } else { c.fill(196.0, 31.0, 181.0, 93.0, 12.0, theme::CARD); }
        let editing = self.adding || self.editing.is_some();
        if count == 0 && !editing {
            paint::checklist(c, 286.5, 64.0, 32.0, Color32::from_gray(150), Color32::from_rgb(52, 54, 58));
            c.text(286.5, 99.0, crate::t!("pages.no_tasks_today"), size::SMALL, W::Regular, theme::GRAY, H::Center);
        } else {
            if count == 0 { self.todo_first = 0; self.todo_scroll_max = 0; }
            if editing {
                // 输入行（文本框本身由 app::input_field 放置）
                let y = 46.0;
                c.fill(203.0, y - 10.0, 167.0, 20.0, 7.0, Color32::from_rgb(34, 34, 38));
                c.stroke(203.0, y - 10.0, 167.0, 20.0, 7.0, 1.0, paint::alpha(theme::BLUE, 0.7));
                if self.editing.is_some() {
                    paint::pencil(c, 212.0, y, 9.0, theme::BLUE);
                } else {
                    paint::plus(c, 212.0, y, 5.0, theme::BLUE, Color32::BLACK);
                }
            }
            let ctx = c.ui.ctx().clone();
            let cap = if editing { 2 } else { 3 };
            // 双行待办：先量末页候选行高，反推滚动终点与首行 y。
            let mut shown_order = order.clone();
            if let Some(edited) = self.editing { shown_order.retain(|&i| i != edited); }
            let mut top = if editing { 57.0 } else { 35.0 };
            let tail_start = shown_order.len().saturating_sub(cap);
            let tail: Vec<_> = shown_order[tail_start..].iter().map(|&i| TodoRowText::new(c, &self.todos.items[i])).collect();
            let overflow = tail_start > 0 || top + tail.iter().map(TodoRowText::height).sum::<f32>() > 123.0;
            let bottom = if overflow || self.todo_choosing { 110.0 } else { 123.0 };
            let mut remaining = bottom - top;
            let fits = tail.iter().rev().take_while(|row| { remaining -= row.height(); remaining >= 0.0 }).count();
            self.todo_scroll_max = shown_order.len().saturating_sub(fits);
            self.todo_first = self.todo_first.min(self.todo_scroll_max);
            for (index, &i) in shown_order.iter().enumerate().skip(self.todo_first).take(cap) {
                let measured;
                let layout = if index >= tail_start { &tail[index - tail_start] }
                    else { measured = TodoRowText::new(c, &self.todos.items[i]); &measured };
                let height = layout.height();
                if top + height > bottom { break; }
                let item = self.todos.items[i].clone();
                let today_item = item.scheduled_on(&env.today);
                let y = top + 11.0;
                let r = c.hit(202.0, top + 1.0, 169.0, height - 2.0, ("todo", i, item.text.as_str()));
                let (h, _) = c.hover_t(&r);
                if h > 0.01 {
                    c.fill(202.0, top + 1.0, 169.0, height - 2.0, 7.0, Color32::from_white_alpha((12.0 * h) as u8));
                }
                top += height;
                let checked = item.done_for(&env.today);
                let ct = ctx.animate_bool_with_time(egui::Id::unique(("todo-check", item.text.as_str())), checked, 0.28);
                let rc = if today_item { c.clone() } else { c.faded(0.45) };
                if self.todo_choosing{paint::pencil(c,212.0,y,10.0,theme::BLUE);}else{
                    rc.ring(212.0, y, 5.2, 1.3, paint::alpha(Color32::from_gray(120), 1.0 - ct));
                    if ct > 0.0 {
                        c.circle(212.0, y, 6.0 * anim::ease_out_cubic(ct.min(1.0) / 0.6).min(1.0), theme::GREEN);
                        paint::check(c, 212.0, y, 6.0, smoothstep(0.3, 1.0, ct), 1.4, Color32::BLACK);
                    }
                }
                let repeat_hint = if item.is_repeating() { format!("\n{}{}", crate::model::repeat_label(item.repeat), if today_item { "" } else { crate::t!("pages.not_due_today") }) } else { String::new() };
                r.clone().on_hover_text(format!("{}{}{}",item.text,repeat_hint,item.reminder_text().map(|d|crate::t!("pages.nreminder_d", d = d)).unwrap_or_default()));
                let tcol = mix(Color32::from_gray(235), Color32::from_gray(110), ct);
                for (line, text) in layout.lines.iter().enumerate() {
                    let line_y = y + line as f32 * 12.0;
                    let tw = rc.text(223.0, line_y + 3.8, text, size::BODY, W::Regular, tcol, H::Left);
                    if line == 0 && !layout.tag.is_empty() {
                        rc.text(223.0 + tw + 5.0, y + 3.2, &layout.tag, size::TINY, W::Regular, if today_item { theme::BLUE } else { theme::GRAY }, H::Left);
                    }
                    if ct > 0.0 {
                        c.fill(223.0, line_y + 0.2, tw * smoothstep(0.2, 1.0, ct), 1.0, 0.5, Color32::from_gray(110));
                    }
                }
                if self.todo_choosing{
                    c.text(366.0,y+3.8,crate::t!("pages.edit_2"),size::TINY,W::Regular,theme::BLUE,H::Right);
                    if r.clicked(){self.todo_choosing=false;self.editing=Some(i);self.adding=false;self.buf=item.text.clone();self.todo_input_focused=false;break;}
                    continue;
                }
                let delete=c.hit(353.0,y-9.0,17.0,18.0,("todo-delete",i)).on_hover_text(crate::t!("pages.delete_task")).clicked();
                paint::close(c,361.5,y,2.4,theme::GRAY);
                let reminder=c.hit(333.0,y-9.0,18.0,18.0,("todo-reminder",i)).on_hover_text(item.reminder_text().map(|due|crate::t!("pages.reminder_due_click_to_edit", due = due)).unwrap_or_else(||crate::t!("pages.set_a_reminder_and_weekly_repeat_optional").into()));
                let reminder_clicked=reminder.clicked();
                let ink=if item.due.is_some()||reminder.hovered(){theme::BLUE}else{theme::GRAY};
                c.ring(342.0,y,4.7,1.1,ink);
                c.path(&[(342.0,y-2.5),(342.0,y),(344.3,y+1.0)],1.1,ink);
                if reminder_clicked {self.open_task_reminder(i);}
                let mut edit_this=false;
                r.context_menu(|ui|{
                    if ui.button(crate::t!("page_content.edit_and_remind")).clicked(){edit_this=true;}
                    if ui.button(crate::t!("page_content.cancel_reminder")).clicked(){self.todos.items[i].due=None;self.todos.save();}                });
                if edit_this {self.open_task_dialog(i);}
                if delete {
                    self.todos.items.remove(i);
                    if let Some(index)=self.editing.as_mut(){if i<*index{*index-=1;}}
                    self.todos.save();break;
                }
                if r.clicked() && !edit_this && !reminder_clicked && !today_item {
                    self.say(crate::t!("pages.not_due_today_repeat", repeat = crate::model::repeat_label(item.repeat)));
                } else if r.clicked() && !r.double_clicked() && !edit_this && !reminder_clicked {
                    let now = self.todos.items[i].done_for(&env.today);
                    self.todos.items[i].toggle(&env.today);
                    self.todos.save();
                    if !now {
                        self.todo_pop.vel += 5.0;
                        self.pet.react(crate::extras::PetState::Happy);
                    }
                }
            }
            if self.todo_choosing{
                c.text(370.0,120.0,if self.todo_scroll_max>0{crate::t!("pages.click_to_edit_scroll_to_see_more")}else{crate::t!("pages.click_a_task_to_edit_it")},size::TINY,W::Regular,theme::GRAY,H::Right);
            }else if overflow {
                c.text(370.0, 120.0, &crate::t!("pages.count_total_scroll_for_more", count = count), size::TINY, W::Regular, theme::DIM, H::Right);
            }
        }

        if add.clicked() {
            self.todo_choosing=false;
            self.todo_first=0;
            self.adding = true;
            self.editing = None;
            self.buf.clear();
            self.todo_input_focused=false;
        }
        if edit.clicked() && can_edit {
            if count==1 {
                let i=order[0];
                self.editing = Some(i);
                self.adding = false;
                self.buf = self.todos.items[i].text.clone();
                self.todo_input_focused=false;
            }else{self.todo_choosing=!self.todo_choosing;if self.todo_choosing{self.pending.push(Cmd::Focus);}}
        }
    }
}
