//! page/content 的 todo 相关方法（对齐上游待办页：内联新建/编辑、滚动、CalDAV 只读条目）。
use super::*;
use crate::paint::{self, capsule, mix};
use crate::theme::{self, size, W};
use crate::anim::{self, smoothstep};
use eframe::egui::Color32;

pub(crate) const TODO_LIST_RECT: Rect = Rect::from_min_max(Pos2::new(122.0, 31.0), Pos2::new(377.0, 124.0));
const TODO_TITLE_X: f32 = 150.0;
const TODO_TITLE_WIDTH: f32 = 179.0;

struct TodoRowText {
    lines: Vec<String>,
    tag: String,
}

impl TodoRowText {
    fn new(c: &Card, title: &str, tag: &str) -> Self {
        let tag = c.fit(tag, size::TINY, W::Regular, 56.0);
        let tag_width = if tag.is_empty() { 0.0 } else { c.text_w(&tag, size::TINY, W::Regular) + 6.0 };
        let mut lines = c.wrap(title, size::BODY, W::Regular, TODO_TITLE_WIDTH - tag_width, 2);
        if lines.len() == 2 {
            lines.truncate(1);
            let first = &mut lines[0];
            let rest = &title[first.len()..];
            if rest.starts_with(['，','。','、','；','：','！','？','）','》','】','”','’']) && first.chars().nth(1).is_some() {
                first.pop();
            } else if first.ends_with(|c: char| c.is_ascii_alphanumeric()) && rest.starts_with(|c: char| c.is_ascii_alphanumeric()) {
                if let Some(space) = first.rfind(' ') { first.truncate(space + 1); }
            }
            // 标签只占第一行，续行使用完整宽度；显式换行保留在两行之间。
            let rest = &title[first.len()..];
            let second = c.wrap(rest.strip_prefix('\n').unwrap_or(rest), size::BODY, W::Regular, TODO_TITLE_WIDTH, 2);
            if let Some(line) = second.first() {
                lines.push(if second.len() == 1 { line.clone() } else { c.fit(&format!("{line}…"), size::BODY, W::Regular, TODO_TITLE_WIDTH) });
            }
        }
        Self { lines, tag }
    }

    fn height(&self) -> f32 {
        if self.lines.len() > 1 { 30.0 } else { 19.0 }
    }

    fn draw(&self, c: &Card, x: f32, y: f32, tag_color: Color32, checked: f32) {
        let ink = mix(Color32::from_gray(235), Color32::from_gray(110), checked);
        for (line, text) in self.lines.iter().enumerate() {
            let line_y = y + line as f32 * 12.0;
            let width = c.text(x, line_y + 3.8, text, size::BODY, W::Regular, ink, H::Left);
            if line == 0 && !self.tag.is_empty() {
                c.text(x + width + 5.0, y + 3.2, &self.tag, size::TINY, W::Regular, tag_color, H::Left);
            }
            if checked > 0.0 {
                c.fill(x, line_y + 0.2, width * smoothstep(0.2, 1.0, checked), 1.0, 0.5, Color32::from_gray(110));
            }
        }
    }

    fn draw_synced(&self, c: &Card, task: &crate::calendar::tasks::Task, check_x: f32, text_x: f32, y: f32) {
        let ink = if task.completed { theme::GREEN } else { theme::GRAY };
        c.ring(check_x, y, 5.2, 1.3, ink);
        if task.completed {
            paint::check(c, check_x, y, 5.0, 1.0, 1.3, ink);
        }
        self.draw(c, text_x, y, theme::GRAY, if task.completed { 1.0 } else { 0.0 });
    }
}

impl App {
    fn todo_row_layout(&self, c: &Card, index: usize) -> TodoRowText {
        if let Some(item) = self.todos.items.get(index) {
            TodoRowText::new(c, &item.text, &crate::model::repeat_tag(item.repeat))
        } else {
            let task = self.synced_tasks().nth(index - self.todos.items.len()).unwrap();
            TodoRowText::new(c, &task.title, crate::tr!("只读", "Read only"))
        }
    }

    pub(crate) fn page_todo(&mut self, c: &Card, env: &Env, _cmds: &mut Vec<Cmd>) {
        let glassy = self.glassy();
        let bounds = TODO_LIST_RECT;
        if glassy {
            paint::glass_chip(c, bounds.min.x, bounds.min.y, bounds.width(), bounds.height(), 12.0, 0.05);
        } else {
            c.fill(bounds.min.x, bounds.min.y, bounds.width(), bounds.height(), 12.0, theme::CARD);
        }

        let can_add = self.editing.is_none();
        let button = if can_add { c.clone() } else { c.faded(0.45).ghost() };
        // 液态玻璃下走 material_capsule：GPU 控件透镜接管时只保留悬停反馈，
        // 不再叠一层矢量玻璃片（与日历「新增」按钮一致）。
        let (add, face) = if glassy {
            paint::material_capsule(
                &button, 326.0, 34.0, 45.0, 18.0, "t-add", theme::BTN, theme::BTN_HOVER,
                Some((self.ctl_glass_ready(), 0.16, 0.42)),
            )
        } else {
            capsule(&button, 326.0, 34.0, 45.0, 18.0, "t-add", theme::BTN, theme::BTN_HOVER)
        };
        face.centered_text(348.5, 43.0, crate::tr!("添加", "Add"), size::SMALL, W::Regular, theme::WHITE, H::Center);
        let compose = !self.adding && can_add && c.hit(128.0, 34.0, 193.0, 18.0, "todo-compose").clicked();
        if add.clicked() || compose {
            if self.adding {
                self.save_todo_input();
            } else {
                self.adding = true;
                self.buf.clear();
            }
            self.todo_input_focused = false;
        }
        paint::plus(c, 137.0, 43.0, 5.0, theme::GREEN, Color32::BLACK);
        if self.adding {
            c.stroke(145.0, 34.0, 176.0, 18.0, 5.0, 1.0, paint::alpha(theme::BLUE, 0.65));
            if c.live { self.todo_input_rect = Some(c.rect(TODO_TITLE_X, 35.0, 168.0, 17.0)); }
        } else {
            c.centered_text(TODO_TITLE_X, 43.0, crate::tr!("记一条待办…", "Add a task…"), size::BODY, W::Regular, theme::GRAY, H::Left);
        }
        c.fill(129.0, 54.0, 241.0, 1.0, 0.0, Color32::from_white_alpha(20));

        let (done, total) = self.todos.progress(&env.today);
        let local_count = self.todos.items.len();
        let synced_count = self.synced_tasks().count();
        let done_label = done.to_string();
        let total_label = format!("/{total}");
        let width = c.text_w(&done_label, size::HERO, W::Bold) + c.text_w(&total_label, 16.0, W::Regular);
        let pop = self.todo_pop.pos.abs().min(0.4);
        let hc = c.scaled(42.0, 75.0, (1.0 + pop * 0.25).min(73.0 / width));
        let complete = done > 0 && done == total;
        let w = hc.text(42.0, 75.0, &done_label, size::HERO, W::Bold, if complete { theme::GREEN } else { theme::WHITE }, H::Left);
        hc.text(42.0 + w, 75.0, &total_label, 16.0, W::Regular, theme::GRAY, H::Left);
        c.text(43.0, 89.0, if synced_count > 0 { crate::tr!("本机已完成", "Local done") } else { crate::tr!("已完成", "Done") }, size::SMALL, W::Regular, theme::GRAY, H::Left);
        c.fill(43.0, 96.0, 41.0, 3.0, 1.5, Color32::from_white_alpha(44));
        if done > 0 {
            c.fill(43.0, 96.0, 41.0 * done as f32 / total as f32, 3.0, 1.5, theme::GREEN);
        }

        // 今天未完成优先，已完成沉底；不在今天的重复待办变暗显示、不能勾选。
        let mut order = self.todos.display_order(&env.today);
        order.extend(local_count..local_count + synced_count);
        let mut top = 55.0;
        let cap = 3;
        // 只测末页的候选项就能确定滚动终点，小列表直接复用这些排版。
        let tail_start = order.len().saturating_sub(cap);
        let tail: Vec<_> = order[tail_start..].iter().map(|&i| self.todo_row_layout(c, i)).collect();
        let overflow = tail_start > 0 || top + tail.iter().map(TodoRowText::height).sum::<f32>() > 123.0;
        let bottom = if overflow { 115.0 } else { 123.0 };
        let mut remaining = bottom - top;
        let fits = tail.iter().rev().take_while(|row| {
            remaining -= row.height();
            remaining >= 0.0
        }).count();
        self.todo_scroll_max = order.len() - fits;
        self.todo_first = self.todo_first.min(self.todo_scroll_max);
        if order.is_empty() {
            c.centered_text(249.5, 88.0, crate::tr!("今天还没有安排", "No tasks today"), size::SMALL, W::Regular, theme::GRAY, H::Center);
            return;
        }

        let ctx = c.ui.ctx().clone();
        for (index, &i) in order.iter().enumerate().skip(self.todo_first).take(cap) {
            let measured;
            let layout = if index >= tail_start {
                &tail[index - tail_start]
            } else {
                measured = self.todo_row_layout(c, i);
                &measured
            };
            let height = layout.height();
            if top + height > bottom { break; }
            if i >= local_count {
                let task = self.synced_tasks().nth(i - local_count).unwrap();
                layout.draw_synced(c, task, 136.0, TODO_TITLE_X, top + 9.5);
                let due = task.due.as_ref().map(|date| crate::tr!("\n截止：{date}", "\nDue: {date}";)).unwrap_or_default();
                c.hit(127.0, top, 243.0, height, ("todo-synced", i))
                    .on_hover_text(crate::tr!("{title}\nCalDAV · 只读{due}", "{title}\nCalDAV · Read only{due}"; title=task.title));
                top += height;
                continue;
            }
            let item = self.todos.items[i].clone();
            let today_item = item.scheduled_on(&env.today);
            let y = top + 9.5;
            let title = c.hit(TODO_TITLE_X - 4.0, top, TODO_TITLE_WIDTH + 5.0, height, ("todo", i, item.text.as_str()));
            let can_edit = self.editing.is_none() && (!self.adding || self.buf.trim().is_empty());
            if self.editing != Some(i) {
                let hover_title = title.clone().on_hover_cursor(egui::CursorIcon::Text);
                if item.is_repeating() {
                    let repeat = crate::model::repeat_label(item.repeat);
                    let today = if today_item { "" } else { crate::tr!(" · 今天不用做", " · Not due today") };
                    hover_title.on_hover_text(format!("{}\n{repeat}{today}", item.text));
                } else if layout.lines.last().is_some_and(|line| line.ends_with('…')) {
                    hover_title.on_hover_text(&item.text);
                }
            }
            if title.clicked() && self.editing != Some(i) && (!self.adding || self.buf.trim().is_empty()) {
                if self.editing.is_some() {
                    self.save_todo_input();
                }
                self.editing = Some(i);
                self.adding = false;
                self.buf = item.text.clone();
                self.todo_input_focused = false;
            }
            let (hover, _) = c.hover_t(&title);
            if hover > 0.01 {
                c.fill(TODO_TITLE_X - 4.0, top, TODO_TITLE_WIDTH + 5.0, height, 5.0, Color32::from_white_alpha((12.0 * hover) as u8));
            }

            let checked = item.done_for(&env.today);
            let ct = ctx.animate_bool_with_time(egui::Id::unique(("todo-check", i, item.text.as_str())), checked, 0.28);
            let rc = if today_item { c.clone() } else { c.faded(0.45) };
            let check = c.hit(127.0, top, 19.0, height, ("todo-check", i)).on_hover_text(
                if checked { crate::tr!("取消完成", "Mark incomplete") } else { crate::tr!("标为完成", "Mark complete") }
            );
            rc.ring(136.0, y, 5.2, 1.3, paint::alpha(Color32::from_gray(120), 1.0 - ct));
            if ct > 0.0 {
                c.circle(136.0, y, 6.0 * anim::ease_out_cubic(ct.min(1.0) / 0.6).min(1.0), theme::GREEN);
                paint::check(c, 136.0, y, 6.0, smoothstep(0.3, 1.0, ct), 1.4, Color32::BLACK);
            }
            let editing_here = self.editing == Some(i);
            if editing_here {
                c.stroke(TODO_TITLE_X - 4.0, top + 1.0, TODO_TITLE_WIDTH + 5.0, 17.0, 5.0, 1.0, paint::alpha(theme::BLUE, 0.65));
                if c.live {
                    self.todo_input_rect = Some(c.rect(TODO_TITLE_X, top + 1.0, TODO_TITLE_WIDTH, 17.0));
                }
            } else {
                layout.draw(&rc, TODO_TITLE_X, y, if today_item { theme::BLUE } else { theme::GRAY }, ct);
            }

            let reminder_clicked = if editing_here {
                let save = c.hit(333.0, y - 9.0, 18.0, 18.0, ("todo-save", i))
                    .on_hover_text(crate::tr!("保存修改 · 回车", "Save changes · Enter"));
                paint::check(c, 342.0, y, 8.0, 1.0, 1.5, theme::GREEN);
                if save.clicked() {
                    self.save_todo_input();
                    self.todo_input_rect = None;
                }
                false
            } else {
                let reminder = c.hit(333.0, y - 9.0, 18.0, 18.0, ("todo-reminder", i)).on_hover_text(
                    item.reminder_text().map(|due| crate::tr!("提醒：{due} · 点击修改", "Reminder: {due} · Click to edit";)).unwrap_or_else(|| crate::tr!("设置提醒与每周重复（可选）", "Set a reminder and weekly repeat (optional)").into())
                );
                let ink = if item.due.is_some() || reminder.hovered() { theme::BLUE } else { theme::GRAY };
                c.ring(342.0, y, 4.7, 1.1, ink);
                c.path(&[(342.0, y - 2.5), (342.0, y), (344.3, y + 1.0)], 1.1, ink);
                reminder.clicked()
            };
            let delete = c.hit(353.0, y - 9.0, 17.0, 18.0, ("todo-delete", i)).on_hover_text(crate::tr!("删除待办", "Delete task"));
            paint::close(c, 361.5, y, 2.4, theme::GRAY);
            let mut edit_details = false;
            title.context_menu(|ui| {
                if ui.button(crate::tr!("编辑与提醒…", "Edit task and reminder…")).clicked() { edit_details = true; ui.close(); }
                if ui.button(crate::tr!("取消提醒", "Remove reminder")).clicked() { self.todos.items[i].due = None; self.todos.save(); ui.close(); }
            });
            if can_edit && (reminder_clicked || edit_details) {
                self.cancel_edit();
                self.todo_input_rect = None;
                if edit_details { self.open_task_dialog(i); } else { self.open_task_reminder(i); }
                break;
            }
            if delete.clicked() {
                self.todos.items.remove(i);
                if self.editing == Some(i) {
                    self.cancel_edit();
                    self.todo_input_rect = None;
                } else if let Some(index) = self.editing.as_mut() {
                    if i < *index { *index -= 1; }
                }
                self.todos.save();
                break;
            }
            if self.editing.is_none() && check.clicked() && !check.double_clicked() {
                if !today_item {
                    self.say(crate::tr!("{repeat}的待办，今天不用做", "Not due today ({repeat})"; repeat=crate::model::repeat_label(item.repeat)));
                } else {
                    self.todos.items[i].toggle(&env.today);
                    self.todos.save();
                    if !checked {
                        self.todo_pop.vel += 5.0;
                        self.pet.react(crate::extras::PetState::Happy);
                    }
                }
            }
            top += height;
        }
        if overflow {
            c.text(369.0, 122.0, crate::tr!("滚轮查看", "Scroll"), 9.0, W::Regular, theme::DIM, H::Right);
        }
    }
}
