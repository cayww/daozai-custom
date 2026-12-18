//! page/content 的 shelf 相关方法。
use super::*;

impl App {
    // ================= 置物架 =================
    /// 标题旁的「文件 | 剪贴板」分栏，返回分栏右边缘。
    /// 页面标题处的「置物架 | 剪贴板」分栏，返回分栏右边缘。
    pub(super) fn shelf_tabs(&mut self, c: &Card, x: f32) -> f32 {
        let labels = [crate::t!("pages.shelf"), crate::t!("pages.clipboard")];
        let font = 12.0;
        let widths: Vec<f32> = labels.iter().map(|l| c.text_w(l, font, W::Bold) + 14.0).collect();
        let total = widths.iter().sum::<f32>() + 4.0;
        // 上游 v0.6.70：静态分栏底色，选中项直接换灰填充，不做滑动透镜。
        self.controls().panel(c, x, 9.5, total, 21.0, 10.5, 0.12, theme::BTN);
        let mut left = x + 2.0;
        for (i, (label, w)) in labels.iter().zip(&widths).enumerate() {
            let selected = self.shelf_tab == i;
            let r = c.hit(left, 9.5, *w, 21.0, ("shelf-tab", i));
            let r = if i == 1 { r.on_hover_text(crate::t!("pages.switch_to_clipboard")) } else { r };
            let (h, _) = c.hover_t(&r);
            if selected {
                c.fill(left, 11.5, *w, 17.0, 8.5, Color32::from_gray(88));
            } else if h > 0.01 {
                c.fill(left, 11.5, *w, 17.0, 8.5, Color32::from_white_alpha((18.0 * h) as u8));
            }
            c.text(left + w / 2.0, 24.3, label, font, W::Bold, if selected { theme::WHITE } else { theme::GRAY }, H::Center);
            if r.clicked() && !selected {
                self.shelf_tab = i;
                self.confirm_clear = None;
                self.clip_confirm_clear = None;
            }
            left += w;
        }
        x + total
    }
    pub(crate) fn page_shelf(&mut self, c: &Card, header: &Card, env: &Env, cmds: &mut Vec<Cmd>) {
        let kit=self.controls();
        let n = self.shelf.items.len();
        let drag = self.drag_a;
        // 拖文件进来时回到「文件」分栏。
        if drag > 0.002 { self.shelf_tab = 0; }
        if self.shelf_tab != 1 { self.clip_thumbs.clear(); }
        self.shelf_tabs(header, 13.0);
        // 音乐快捷按钮为图钉左移时，右侧操作一起左移，避免盖住返回音乐页的命中区。
        let header=header.shifted(-self.header_music_shift(),0.0);
        // 剪贴板文字处理（翻译/润色/提取待办）面板接管正文。
        #[cfg(windows)]
        if drag <= 0.002 && self.smart_shelf_page(c, cmds) {
            return;
        }
        if self.shelf_tab == 1 {
            self.page_clipboard(c, &header, env, cmds);
            return;
        }
        header.text(344.0,23.0,crate::t!("avoidance.add"),size::SMALL,W::Regular,theme::GRAY,H::Right);
        if header.hit(311.0,8.0,38.0,22.0,"shelf-add").on_hover_text(crate::t!("pages.choose_files_from_your_computer")).clicked(){cmds.push(Cmd::AddFiles);}
        if n>5 {c.text(209.5,121.0,&crate::t!("pages.first_last_n_scroll_for_more", first = self.shelf_first+1, last = (self.shelf_first+5).min(n), n = n),10.5,W::Regular,theme::DIM,H::Center);}

        if n > 0 {
            // 「添加」左边的「清空」：第一次点变红，3 秒内再点才真正清空。
            // 「确认」与「清空」同宽，不会挤到顶栏时间。
            let confirming = self.confirm_clear.is_some();
            let label = if confirming { crate::t!("pages.confirm") } else { crate::t!("pages.clear") };
            let lw = c.text_w(crate::t!("pages.clear"), size::SMALL, W::Regular)
                .max(c.text_w(crate::t!("pages.confirm"), size::SMALL, W::Regular)) + 16.0;
            let base = if confirming { Color32::from_rgb(120, 28, 36) } else { theme::BTN };
            let hover = if confirming { Color32::from_rgb(150, 34, 44) } else { theme::BTN_HOVER };
            // 放在右下角：顶栏中间是日期时间，宽度随 12 小时制等设置变化。
            let (x, y) = (377.0 - lw, 109.0);
            let clear_c = c.faded(1.0 - drag);
            let (r, bc) = if confirming {
                capsule(&clear_c, x, y, lw, 17.0, "shelf-clear", base, hover)
            } else {
                kit.soft_capsule(&clear_c, x, y, lw, 17.0, "shelf-clear", base, hover, 0.14, 0.42)
            };
            let r = if confirming { r.on_hover_text(crate::t!("pages.click_again_to_clear_the_shelf_and_keep_the_file")) } else { r.on_hover_text(crate::t!("pages.clear_the_shelf")) };
            bc.text(x + lw / 2.0, y + 12.0, label, size::SMALL, W::Regular, theme::WHITE, H::Center);
            if r.clicked() {
                if confirming {
                    self.shelf.clear();
                    self.icons.clear();
                    self.shelf_born.clear();
                    self.shelf_x.clear();
                    self.shelf_first = 0;
                    self.confirm_clear = None;
                    self.say(crate::t!("pages.shelf_cleared_files_kept"));
                } else {
                    self.confirm_clear = Some(self.t);
                }
            }
        }

        let body = c.faded(lerp(1.0, 0.14, drag));
        if n == 0 {
            let a = 1.0 - drag;
            if a > 0.0 {
                let ec = body.faded(a);
                ec.dashed(42.0, 32.0, 335.0, 91.0, 12.0, 1.2, Color32::from_gray(70), 0.0);
                paint::tray(&ec, 209.5, 60.0, 28.0, 0.0, Color32::from_gray(200), Color32::from_gray(80));
                ec.text(209.5, 93.0, crate::t!("pages.drop_files_here"), 12.0, W::Semibold, theme::WHITE, H::Center);
                ec.text(209.5, 108.0, crate::t!("pages.stores_file_paths_click_to_open"), size::TINY, W::Regular, theme::GRAY, H::Center);
            }
        } else {
            self.shelf_row(&body, cmds);
        }
        if drag > 0.002 {
            self.drag_overlay(&c.faded(drag));
        }
    }
    pub(super) fn shelf_row(&mut self, c: &Card, cmds: &mut Vec<Cmd>) {
        let n = self.shelf.items.len();
        let slot = 68.0;
        let center = 209.5;
        let visible = n.min(5) as f32;
        let scroll = self.shelf_scroll.pos;
        let row = c.clipped(36.0, 28.0, 347.0, 100.0);
        let dt = self.dt;
        let items = self.shelf.items.clone();
        self.icons.retain(&items);
        self.shelf_x.retain(|p, _| items.contains(p));
        for (i, p) in items.iter().enumerate() {
            let target = center + (i as f32 - scroll - (visible - 1.0) / 2.0) * slot;
            let born = self.shelf_born.get(p).copied();
            let s = self.shelf_x.entry(p.clone()).or_insert_with(|| {
                // 新放入的从右侧滑进来；启动时已有的直接就位
                let start = if born.is_some() { target + slot * 0.9 } else { target };
                Spring::new(start, 230.0, 0.9)
            });
            s.target = target;
            s.step(dt);
            let x = s.pos;
            if x < 0.0 || x > 420.0 {
                continue;
            }
            let appear = born.map(|b| smoothstep(0.0, 0.35, (self.t - b) as f32)).unwrap_or(1.0);
            let edge = smoothstep(26.0, 60.0, x) * smoothstep(392.0, 358.0, x);
            let a = appear * edge;
            if a <= 0.01 {
                continue;
            }
            let r = row.hit_drag(x - 31.0, 30.0, 62.0, 78.0, ("shelf", p));
            let show_hint=self.shelf_menu_rect.is_none() && !r.context_menu_opened() && !r.secondary_clicked();
            if show_hint {
                // 提示要看完整路径，但长路径不能撑出岛体：限定宽度自动折行（无空格长文件名也能断行）。
                let path=p.display().to_string();
                // for_widget 默认「一直显示」；这里明确只在悬停时打开，
                // 又不走 for_enabled 的「指针必须静止」判定（悬停移动中也要显示路径）。
                let mut tip=egui::Tooltip::for_widget(&r);
                tip.popup=tip.popup.open(r.hovered());
                tip.width(288.0).show(move |ui| {
                    let mut job=egui::text::LayoutJob::simple(
                        path.clone(),
                        egui::TextStyle::Body.resolve(ui.style()),
                        ui.visuals().text_color(),
                        288.0,
                    );
                    job.wrap.break_anywhere=true;
                    ui.add(egui::Label::new(job));
                });
            }
            let (h, pr) = row.hover_t(&r);
            let cc = row.faded(a).scaled(x, 66.0, 1.0 - 0.04 * pr);
            if h > 0.01 {
                cc.fill(x - 31.0, 30.0, 62.0, 78.0, 10.0, Color32::from_white_alpha((16.0 * h) as u8));
            }
            let lift = -2.0 * h + (1.0 - appear) * 8.0;
            self.file_icon_at(&cc, p, x, 52.0 + lift, 36.0);
            let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let name = cc.fit(&name, size::SMALL, W::Semibold, 60.0);
            cc.text(x, 86.0, &name, size::SMALL, W::Semibold, theme::WHITE, H::Center);
            let meta=self.icons.get(c.ui.ctx(),p).map(|preview|preview.metadata).unwrap_or_default();
            cc.text(x, 99.0, &meta, size::TINY, W::Regular, theme::GRAY, H::Center);
            if r.drag_started() && p.exists() {cmds.push(Cmd::DragFile(p.clone()));}
            let remove=row.hit(x+15.0,30.0,17.0,18.0,("shelf-remove",p));
            let remove_card=row.faded(a);
            remove_card.circle(x+23.5,39.0,7.5,Color32::from_rgb(55,40,46));
            paint::close(&remove_card,x+23.5,39.0,2.4,theme::WHITE);
            let mut delete=remove.clicked();
            if show_hint {remove.on_hover_text(crate::t!("pages.remove_from_the_shelf_and_keep_the_original_file"));}
            r.context_menu(|ui|{
                if ui.button(crate::t!("local_ui.open")).clicked(){if p.exists(){cmds.push(Cmd::Open(p.clone()));}}
                if ui.button(crate::t!("page_content.reveal_in_folder")).clicked(){cmds.push(Cmd::Reveal(p.clone()));}
                if ui.button(crate::t!("page_content.copy_full_path")).clicked(){cmds.push(Cmd::Copy(p.display().to_string()));}
                if ui.button(crate::t!("page_content.remove_from_shelf")).clicked(){delete=true;}                self.shelf_menu_rect=Some(egui::Frame::menu(ui.style()).widget_rect(ui.min_rect()));
            });
            if delete { self.shelf.remove(p); self.icons.remove(p); self.shelf_x.remove(p); self.shelf_born.remove(p); self.shelf_first=self.shelf_first.min(self.shelf.items.len().saturating_sub(5)); }
            else if r.clicked() {
                // 与下载完成横幅一致：单击在资源管理器中定位（不执行文件本体），
                // 需要直接打开时用右键菜单的「打开」。系统 ShellExecute 有时静默成功却不显示窗口，
                // 定位至少给用户可见反馈。
                if p.exists(){cmds.push(Cmd::Reveal(p.clone()));} else {self.say(crate::t!("pages.file_moved_or_deleted_you_can_remove_it_from_the"));}
            }
        }
    }
    pub(super) fn file_icon_at(&mut self, c: &Card, p: &std::path::Path, cx: f32, cy: f32, sz: f32) {
        let tex=self.icons.get(c.ui.ctx(),p).and_then(|preview|preview.image);
        if let Some(tex) = tex {
            let s = tex.resolution_vec2();
            let k = sz / s.x.max(s.y);
            let r = Rect::from_center_size(c.pos(cx, cy), s * k * c.s);
            c.painter.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        } else {
            paint::file_glyph(c, paint::file_kind(p), cx, cy, sz);
        }
    }
    /// 拖入遮罩：流动虚线框 + 跟随光标的柔光 + 上下轻跳的托盘图标。
    pub(super) fn drag_overlay(&self, c: &Card) {
        let (x, y, w, h) = (42.0, 31.0, 335.0, 93.0);
        c.fill(x, y, w, h, 12.0, Color32::from_black_alpha(110));
        if let Some(p) = self.cursor_local {
            let px = p.x.clamp(x + 20.0, x + w - 20.0);
            let py = p.y.clamp(y + 10.0, y + h - 10.0);
            c.clipped(x, y, w, h).glow(px, py, 90.0, Color32::from_rgba_unmultiplied(120, 170, 255, 34));
        }
        c.dashed(x, y, w, h, 12.0, 1.4, Color32::from_white_alpha(230), self.t as f32 * 14.0);
        let bob = ((self.t * 5.0).sin() as f32 * 0.5 + 0.5) * 3.0;
        paint::tray(c, 209.5, 64.0, 30.0, bob, theme::WHITE, Color32::from_gray(90));
        c.text(209.5, 98.0, crate::t!("pages.release_to_add_to_the_shelf"), 12.0, W::Semibold, theme::WHITE, H::Center);
    }
}
