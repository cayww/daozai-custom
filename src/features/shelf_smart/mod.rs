//! 置物架的剪贴板文字处理：本机待办提取 + 自备 API 的翻译 / 润色。
//!
//! 精简移植自上游 `shelf_smart.rs`：保留剪贴板文字的「译成中文 / 英文润色 /
//! 核对待办」流程与 API 配置卡片；文件 OCR / PDF 摘句依赖的 WinRT OCR 栈不在
//! 定制版里，未包含。

mod api;
use api::Action;
pub(crate) use api::ShelfApi;

use crate::app::{App, Cmd, TODO_PAGE};
use crate::paint::{capsule, Card, H};
use crate::theme::{self, W};
use eframe::egui;
use std::sync::{mpsc, Arc, Weak};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) enum SmartShelf {
    #[default]
    Idle,
    Working {
        result: mpsc::Receiver<SmartShelf>,
        _active: Arc<()>,
        start: Instant,
        tab: usize,
        action: Option<Action>,
    },
    Confirm {
        action: Action,
        text: String,
    },
    Output {
        action: Action,
        text: String,
        offsets: Vec<usize>,
    },
    Review {
        text: String,
        title: String,
        due: Option<String>,
    },
    Error(usize, &'static str),
}

impl SmartShelf {
    fn start(
        ctx: &egui::Context,
        tab: usize,
        action: Option<Action>,
        job: impl FnOnce(&Weak<()>) -> Self + Send + 'static,
    ) -> Self {
        let (sender, result) = mpsc::channel();
        let active = Arc::new(());
        let weak = Arc::downgrade(&active);
        let ctx = ctx.clone();
        let spawn = std::thread::Builder::new().name("shelf-smart".into()).spawn(move || {
            // 取消后网络请求可能仍在等响应，不能阻塞本机处理。
            static LOCAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
            static API: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let busy = if action.is_some() { &API } else { &LOCAL };
            let output = if let Ok(_guard) = busy.try_lock() {
                job(&weak)
            } else {
                Self::Error(tab, crate::tr!("上一项正在收尾，请稍后再试", "Another item is finishing. Try again shortly."))
            };
            if sender.send(output).is_ok() {
                ctx.request_repaint();
            }
        });
        if spawn.is_err() {
            return Self::Error(tab, crate::tr!("无法启动处理，请稍后重试", "Could not start. Try again later."));
        }
        Self::Working { result, _active: active, start: Instant::now(), tab, action }
    }
}

impl App {
    pub(crate) fn smart_shelf_text(&mut self, text: String, ctx: &egui::Context) {
        self.smart_shelf = SmartShelf::start(ctx, 1, None, move |_| {
            let title = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
            let title: String = title.chars().take(60).collect();
            SmartShelf::Review { text, title, due: None }
        });
    }

    /// 把识别/剪贴板文字带进待办编辑器核对（标题直接作为新待办内容）。
    pub(crate) fn review_shelf_task(&mut self, text: String, due: Option<String>) {
        let mut item = crate::model::TodoItem::new(text);
        if let Some(due) = due.filter(|d| !d.trim().is_empty()) {
            item.due = Some(due);
        }
        self.todos.items.insert(0, item);
        self.todos.save();
        self.todo_first = 0;
        self.show_page(TODO_PAGE);
        self.open_task_dialog(0);
    }

    /// 剪贴板页顶部的处理面板。返回 true 表示接管了本页绘制。
    pub(crate) fn smart_shelf_page(&mut self, c: &Card, cmds: &mut Vec<Cmd>) -> bool {
        use SmartShelf::*;
        let tab = match &self.smart_shelf {
            Idle => return false,
            Working { tab, .. } | Error(tab, _) => *tab,
            Review { .. } | Confirm { .. } | Output { .. } => 1,
        };
        if tab != self.shelf_tab || (tab == 1 && !self.clipboard_active()) {
            self.smart_shelf = Idle;
            return false;
        }
        if let Working { result, start, action, .. } = &self.smart_shelf {
            match result.try_recv() {
                Ok(output) => self.smart_shelf = output,
                Err(mpsc::TryRecvError::Empty) if start.elapsed() < Duration::from_secs(30) => {
                    c.ui.ctx().request_repaint_after(Duration::from_secs(30).saturating_sub(start.elapsed()));
                }
                Err(_) if action.is_some() => {
                    self.smart_shelf = Error(tab, crate::tr!("API 请求超时或中断，请稍后重试", "API request timed out or stopped."));
                }
                Err(_) => {
                    self.smart_shelf = Error(tab, crate::tr!("处理超时或中断，请稍后重试", "Stopped. Try again."));
                }
            }
        }
        c.fill(42.0, 31.0, 335.0, 93.0, 12.0, theme::CARD);
        let line = |y: f32, s: &str, accent: bool| {
            let (ink, weight) = if accent { (theme::CYAN, W::Semibold) } else { (theme::WHITE, W::Regular) };
            let value = c.fit(s, 11.0, weight, 311.0);
            c.text(54.0, y, &value, 11.0, weight, ink, H::Left);
            if value != s {
                c.hit(54.0, y - 11.0, 311.0, 14.0, ("smart-detail", y as i32)).on_hover_text(s);
            }
        };
        let button = |x: f32, w: f32, label: &str, primary: bool| {
            let (r, b) = capsule(
                c, x, 99.0, w, 20.0, label,
                if primary { theme::BLUE_DEEP } else { theme::BTN },
                if primary { theme::LINK } else { theme::BTN_HOVER },
            );
            b.centered_text(x + w * 0.5, 109.0, label, 10.5, W::Semibold, theme::WHITE, H::Center);
            r.clicked()
        };
        let close = if matches!(self.smart_shelf, Working { .. }) {
            crate::tr!("取消", "Cancel")
        } else {
            crate::tr!("返回", "Back")
        };
        if button(53.0, 53.0, close, false) {
            if let Confirm { text, .. } = std::mem::take(&mut self.smart_shelf) {
                self.smart_shelf_text(text, c.ui.ctx());
            }
            return true;
        }
        let setup = |app: &mut App| {
            app.shelf_api.scroll = true;
            app.settings_tab = crate::app::PAGE_SETTINGS_TABS[crate::app::SHELF_PAGE];
            app.open_settings();
        };
        let todo_enabled = self.module_on(TODO_PAGE);
        match &mut self.smart_shelf {
            Idle => return false,
            Working { action: Some(action), .. } => {
                line(60.0, action.label(), true);
                line(81.0, crate::tr!("等待 API 返回结果… 取消后停止等待", "Waiting for the API… Cancel to stop waiting."), false);
            }
            Working { .. } => {
                line(60.0, crate::tr!("正在处理…", "Working…"), true);
            }
            Error(_, msg) => {
                line(71.0, msg, false);
                if self.shelf_tab == 1 && button(262.0, 103.0, crate::tr!("API 设置", "API settings"), true) {
                    setup(self);
                }
            }
            Confirm { action, text } => {
                let label = action.label();
                let n = text.chars().count();
                line(48.0, &crate::tr!("{label} · {n} 字 · 使用你的 API，可能计费", "{label} · {n} chars · Your API may charge";), true);
                if let Some(target) = &self.shelf_api.saved {
                    line(68.0, &crate::tr!("发送至 {}", "Send to {}"; target.endpoint), false);
                    line(87.0, &crate::tr!("模型 · {}", "Model · {}"; target.model), false);
                    if button(279.0, 86.0, crate::tr!("发送", "Send"), true) {
                        let (target, action, text) = (target.clone(), *action, std::mem::take(text));
                        self.smart_shelf = SmartShelf::start(c.ui.ctx(), 1, Some(action), move |active| {
                            api::run(target, action, text, active)
                        });
                        return true;
                    }
                } else {
                    line(68.0, crate::tr!("请先设置服务地址、模型和 API 密钥", "Set up your API endpoint, model and key."), false);
                    line(87.0, crate::tr!("设置完成后，回到这里确认发送", "Return here to review and send."), false);
                }
                let configured = self.shelf_api.saved.is_some();
                if button(if configured { 175.0 } else { 267.0 }, 98.0, crate::tr!("API 设置", "API settings"), !configured) {
                    setup(self);
                }
            }
            Output { action, text, offsets } => {
                // 只排版当前页附近的字，翻页按 UTF-8 字节偏移定位。
                let pos = *offsets.last().unwrap();
                let snippet = text[pos..].chars().take(512).collect::<String>();
                let galley = c.painter.layout(snippet, c.font(11.0, W::Regular), theme::WHITE, 311.0 * c.s);
                let mut count = 0;
                for (i, row) in galley.rows.iter().take(3).enumerate() {
                    line(62.0 + i as f32 * 15.0, &row.text(), false);
                    count += row.char_count_including_newline().0;
                }
                let next = text[pos..].char_indices().nth(count).map(|(offset, _)| pos + offset);
                let page = offsets.len();
                line(46.0, &crate::tr!("{} · 第 {page} 页", "{} · Page {page}"; action.label()), true);
                if page > 1 && button(190.0, 35.0, "‹", false) {
                    offsets.pop();
                }
                if let Some(next) = next {
                    if button(230.0, 35.0, "›", false) {
                        offsets.push(next);
                    }
                }
                if button(271.0, 94.0, crate::tr!("复制全文", "Copy text"), true) {
                    cmds.push(Cmd::Copy(text.clone()));
                }
            }
            Review { text, title, due } => {
                line(48.0, crate::tr!("文字处理", "Text tools"), true);
                let snippet: String = text.chars().take(140).collect();
                line(68.0, &crate::clipboard::preview(&snippet), false);
                line(87.0, crate::tr!("待办在本机提取，翻译与润色需确认后发送到你的 API", "Tasks stay local. Confirm before sending to your API."), false);
                let translate = button(130.0, 71.0, crate::tr!("译成中文", "Translate"), false);
                if translate || button(207.0, 66.0, crate::tr!("英文润色", "Polish"), false) {
                    self.shelf_api.load();
                    self.smart_shelf = Confirm {
                        action: if translate { Action::Translate } else { Action::Polish },
                        text: std::mem::take(text),
                    };
                    return true;
                }
                if button(279.0, 86.0, crate::tr!("核对待办", "Review task"), true) {
                    if todo_enabled {
                        let (title, due) = (title.clone(), due.clone());
                        self.review_shelf_task(title, due);
                        self.smart_shelf = Idle;
                    } else {
                        self.say(crate::tr!("请先在页面管理开启待办", "Enable Tasks in Pages first."));
                    }
                }
            }
        }
        true
    }
}
