//! App 的 input 相关方法。
use super::*;

impl App {
    /// 取出 frame() 之后由设置页等推迟入队的命令，交给外壳当帧执行。
    pub fn take_deferred_cmds(&mut self)->Vec<Cmd>{std::mem::take(&mut self.pending)}
    /// 未当场消费的命令放回队列，下一帧照常处理。
    pub fn requeue_cmds(&mut self,cmds:Vec<Cmd>){self.pending.extend(cmds);}
    pub fn is_editing(&self) -> bool {
        // 注意：剪贴板搜索框**不算**「正在输入」的保持展开条件。它只是面板上的
        // 一个浮层，用户移出鼠标就该跟岛体一起收起；否则搜索框一直把 want 钉成 true，
        // 岛体永远不收。真正需要防误收的是待办/日历/任务这类模态编辑。
        self.adding || self.editing.is_some() || self.todo_choosing || self.task_dialog.is_some() || self.calendar.draft.is_some() || self.settings_editing
    }
    pub fn foreground_changed(&mut self) {
        if self.todo_ime_frame {return;}
        self.hover_lock=true;
        if self.adding && self.buf.trim().is_empty(){self.cancel_edit();}
    }
    pub(crate) fn cancel_edit(&mut self) {
        self.settings_editing=false;
        self.adding = false;
        self.editing = None;
        self.todo_choosing = false;
        self.task_dialog=None;
        self.calendar.draft=None;
        // 剪贴板搜索浮层随关闭一起收起：清空关键词和焦点，液态水滴回缩。
        self.clip_query.clear();
        self.clip_search_open=false;
        self.clip_search_focus=false;
        self.clip_typing=false;
        if self.liquid_search_state==2 {self.liquid_search_state=3;}
        self.buf.clear();
        self.todo_input_focused=false;
        self.todo_ime_active=false;
        self.todo_ime_frame=false;
    }
    /// Esc 统一处理：音量弹窗、插件表单焦点与编辑态快照恢复。
    pub(super) fn handle_escape(&mut self, ctx: &egui::Context) {
        if self.music_volume_open && ctx.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::Escape)) {
            self.music_volume_open=false;
        }
        #[cfg(feature="sdk-js")]
        if self.plugin_form_focused && true
            && ctx.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::Escape))
        {
            ctx.memory_mut(|memory| {
                if let Some(id)=memory.focused() {memory.surrender_focus(id);}
            });
            self.plugin_form_focused=false;
        }
        #[cfg(feature="sdk-js")]
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.is_editing() {
            // egui 0.35 的 DragValue 会把键入值立即写回；这里用聚焦时快照恢复旧语义。
            if self.settings_editing {
                let snapshot_id = egui::Id::unique("settings-edit-snapshot");
                if let Some((field_id, before)) = ctx.data(|data| {
                    data.get_temp::<(egui::Id, crate::model::Settings)>(snapshot_id)
                }) {
                    ctx.data_mut(|data| data.remove::<(egui::Id, crate::model::Settings)>(snapshot_id));
                    // 清掉 DragValue 缓存的编辑文本，否则下一帧又会把键入值写回来。
                    ctx.data_mut(|data| { data.remove_temp::<String>(field_id); });
                    self.settings = before;
                    self.settings.save();
                }
            }
            self.cancel_edit();
        }
    }
    pub fn on_drop(&mut self, files: Vec<PathBuf>) {
        if !self.settings.visible_pages[3] || files.is_empty() { return; }
        self.drag_hot = false;
        self.drag_saved = None;
        if self.page != 3 {
            self.go(3, 1.0);
        }
        let (mut added,mut duplicate,mut failed) = (0,0,0);
        for p in files {
            if !p.exists() {failed+=1;continue;}
            if self.shelf.items.contains(&p) {
                duplicate+=1;
                continue;
            }
            if self.shelf.add(&p).is_ok() {
                self.shelf_born.insert(p.clone(), self.t);
                added += 1;
            }else{failed+=1;}
        }
        let message=if added==0 && failed==0 {
            if duplicate==1{crate::t!("app.this_file_is_already_on_the_shelf").into()}else{crate::t!("app.these_files_are_already_on_the_shelf").into()}
        }else if added==0 && duplicate==0 {crate::t!("app.file_missing_or_inaccessible").into()}
        else {
            let mut parts=Vec::new();
            if added>0{parts.push(crate::t!("app.files_added_added", added = added));}
            if duplicate>0{parts.push(crate::t!("app.already_on_shelf_duplicate", duplicate = duplicate));}
            if failed>0{parts.push(crate::t!("app.could_not_add_failed", failed = failed));}
            parts.join("，")
        };
        self.say(message);
        if added>0 {
            self.pet.react(PetState::Happy);
            self.shelf_first = self.shelf.items.len().saturating_sub(5);
        }
    }
    /// 待办输入框：真正的 egui 文本框，放在待办卡片顶部那一行。
    pub(super) fn input_field(&mut self, ui: &mut egui::Ui, origin: Pos2, cmds: &mut Vec<Cmd>) {
        let rect = Rect::from_min_size(origin + Vec2::new(222.0, 37.0), Vec2::new(142.0, 18.0));
        let mut buf = std::mem::take(&mut self.buf);
        let te = egui::TextEdit::singleline(&mut buf)
            .id(egui::Id::unique("todo-input"))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .text_color(theme::WHITE)
            .font(theme::font(size::BODY, W::Regular))
            .hint_text(egui::RichText::new(crate::t!("app.add_a_task_and_press_enter")).color(theme::DIM).font(theme::font(size::BODY, W::Regular)))
            .desired_width(rect.width());
        let resp = ui.put(rect, te);
        let first_focus=!self.todo_input_focused;
        self.buf=buf;
        let lost_window=ui.input(|i|i.events.iter().any(|event|matches!(event,egui::Event::WindowFocused(false))));
        if !first_focus && !self.todo_ime_frame && self.adding && self.buf.trim().is_empty() && (resp.clicked_elsewhere() || lost_window) {
            resp.surrender_focus();
            self.cancel_edit();
            return;
        }
        if first_focus {
            self.todo_input_focused=true;
            resp.request_focus();
            cmds.push(Cmd::Focus);
        }
        let submit = ui.input(|i| i.key_pressed(egui::Key::Enter));
        if submit {
            let text = self.buf.trim().to_string();
            let mut added=false;
            if let Some(i) = self.editing {
                if !text.is_empty() && i < self.todos.items.len() {
                    self.todos.items[i].text = text;
                    self.todos.save();
                }
            } else if !text.is_empty() {
                self.todo_first = 0;
                self.todos.items.insert(0, model::TodoItem::new(text));
                self.todos.save();
                self.todo_pop.vel += 6.0;
                added=true;
            }
            self.cancel_edit();
            if added {self.open_task_reminder(0);}
        }
    }
}
