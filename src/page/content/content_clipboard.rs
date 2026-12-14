//! page/content 的 clipboard 相关方法。
use super::*;

impl App {
    /// 复制一条剪贴板历史：图片走 Win32 DIB 写回并带自我记录标记，文字沿用原链路。
    pub(super) fn copy_clip(&mut self, clip: &crate::clipboard::Clip, _cmds: &mut Vec<Cmd>) {
        if let Some(meta) = &clip.image {
            #[cfg(windows)]
            self.say(if crate::clipboard::copy_history_image(meta) { "已复制图片" } else { crate::t!("pages.copy_failed_try_again") });
            #[cfg(not(windows))]
            { let _ = meta; self.say(crate::t!("pages.copy_failed_try_again")); }
        } else {
            #[cfg(windows)]
            self.say(if crate::clipboard::copy_history(&clip.text) { crate::t!("app.copied") } else { crate::t!("pages.copy_failed_try_again") });
            #[cfg(not(windows))]
            _cmds.push(Cmd::Copy(clip.text.clone()));
        }
    }
    pub(super) fn clip_search(&mut self, c: &Card, cmds: &mut Vec<Cmd>) {
        // 右下侧空白带：x 377..419 不画列表，y 在箭头(≤101)与页码豆(≈131)之间。
        // 液态皮肤下：点击放大镜 → 一滴玻璃从图标位置弹起、飞到表头位置、展开成搜索胶囊。
        // 只有 HLSL 玻璃 pass 会画融球水滴；玻璃透镜/插件材质走 WGSL 材质时退回普通搜索框。
        let droplet = self.glassy() && self.hlsl_glass_pass();
        let icon = c.hit(384.0, 105.0, 26.0, 20.0, "clip-search-open");
        let (h, _) = c.hover_t(&icon);
        if h > 0.01 { c.circle(397.0, 115.0, 10.5, Color32::from_white_alpha((22.0 * h) as u8)); }
        let ink = if self.clip_search_open { theme::BLUE } else { paint::mix(theme::GRAY, theme::WHITE, h) };
        c.ring(395.2, 113.2, 4.4, 1.3, ink);
        c.seg((398.6, 116.6), (402.4, 120.4), 1.3, ink);

        // ---- 液态玻璃水滴搜索：点击 → 自动成形飞到搜索框位置 ----
        if droplet && icon.clicked() {
            match self.liquid_search_state {
                0 | 3 => {
                    // 从岛体顶部中间 snap 成一颗小融球水滴（：从顶部黑边长出），
                    // 随后交给弹簧向下展开到搜索框位置（state=2 的目标 209.5,42）。
                    self.ls_cx.snap(209.5);
                    self.ls_cy.snap(8.0);
                    self.ls_bx.snap(2.0);
                    self.ls_by.snap(2.0);
                    self.ls_k.snap(64.0);
                    self.ls_cont.snap(0.0);
                    self.liquid_search_state = 2;
                    self.clip_search_open = true;
                    self.clip_query.clear();
                    self.clip_search_focus = false;
                }
                2 => {
                    // 已展开时再点放大镜 → 缩回。
                    self.liquid_search_state = 3;
                    self.clip_search_open = false;
                    self.clip_query.clear();
                }
                _ => {}
            }
        } else if !droplet && icon.clicked() {
            // 非融球皮肤：原来的点击展开/收起。
            self.clip_search_open = !self.clip_search_open;
            self.clip_query.clear();
            self.clip_search_focus = false;
        }

        // 飞行 / 缩回途中：水滴本体由 HLSL 控件透镜画（真折射），egui 侧不画矢量玻璃。
        // 到位后（半宽接近胶囊目标）才由下面的搜索框接管。
        let forming = droplet && self.liquid_search_state == 2 && self.ls_bx.pos < 150.0;

        icon.on_hover_text(if self.clip_search_open { "收起搜索" } else { "点击弹出搜索" });
        // 飞行途中不渲染文字输入（等玻璃胶囊到位）。
        if forming { return; }
        if !self.clip_search_open { return; }
        // 输入框浮在列表卡片的上沿。液态皮肤下底/边交给 HLSL 控件透镜（真玻璃），
        // 这里只放文字；其他皮肤用原来的灰底 + 描边。
        let rect = c.rect(46.0, 32.0, 327.0, 20.0);
        if !droplet {
            c.fill(46.0, 32.0, 327.0, 20.0, 8.0, Color32::from_gray(64));
            c.stroke(46.0, 32.0, 327.0, 20.0, 8.0, 1.0, Color32::from_gray(102));
        }
        let mut ui = egui::Ui::new(c.ui.ctx().clone(), egui::Id::unique("clip-search"), egui::UiBuilder::new().layer_id(c.ui.layer_id()).max_rect(rect).style(c.ui.style().clone()));
        ui.set_clip_rect(c.painter.clip_rect());
        ui.set_opacity(c.painter.opacity());
        if !c.live { ui.disable(); }
        // 多留一点左侧内边距，文字不贴边；光标也与文字对齐。
        let text_rect = Rect::from_min_max(rect.min + egui::vec2(8.0, 2.0), rect.max - egui::vec2(26.0, 2.0));
        let mut buf = std::mem::take(&mut self.clip_query);
        let te = egui::TextEdit::singleline(&mut buf)
            .id(egui::Id::unique("clip-search-edit"))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .text_color(theme::WHITE)
            .font(theme::font(size::TINY, W::Regular))
            .hint_text(egui::RichText::new(crate::t!("pages.type_keywords_to_filter")).color(Color32::from_gray(158)).font(theme::font(size::TINY, W::Regular)))
            .desired_width(text_rect.width());
        let resp = ui.put(text_rect, te);
        self.clip_query = buf;
        // 展开后的第一帧就请求焦点并激活窗口，光标才会闪；之后点一下输入框也会重新聚焦。
        if !self.clip_search_focus || resp.clicked() {
            self.clip_search_focus = true;
            resp.request_focus();
            cmds.push(Cmd::Focus);
        }
        self.clip_typing=resp.has_focus();
        // 液态皮肤下白边由 GPU 玻璃透镜画；再叠一圈静态蓝边会和它错位不同步。
        if resp.has_focus() && !droplet { c.stroke(46.0, 32.0, 327.0, 20.0, 8.0, 1.4, theme::BLUE); }
        // Esc 退出搜索：清空关键词并收起输入框。液态胶囊态一并缩回。
        if resp.has_focus() && c.ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
            self.clip_query.clear();
            self.clip_search_open = false;
            resp.surrender_focus();
            if self.liquid_search_state == 2 { self.liquid_search_state = 3; }
        }
        let x = c.hit(352.0, 34.0, 18.0, 16.0, "clip-search-close").on_hover_text(if self.clip_query.is_empty() { "关闭搜索" } else { "清空并关闭" });
        paint::close(c, 361.0, 42.0, 2.6, if x.hovered() { theme::BLUE } else { Color32::from_gray(190) });
        if x.clicked() {
            self.clip_query.clear();
            self.clip_search_open = false;
            resp.surrender_focus();
            if self.liquid_search_state == 2 { self.liquid_search_state = 3; }
        }
    }
    pub(super) fn page_clipboard(&mut self, c: &Card, header: &Card, _env: &Env, _cmds: &mut Vec<Cmd>) {
        let glassy=self.glassy();
        if !self.settings.clipboard_history {
            c.dashed(42.0, 32.0, 335.0, 91.0, 12.0, 1.2, Color32::from_gray(70), 0.0);
            c.text(209.5, 66.0, "剪贴板记录已关闭", 12.0, W::Semibold, theme::WHITE, H::Center);
            c.text(209.5, 82.0, "开启后，最近复制的文字和图片会出现在这里", size::TINY, W::Regular, theme::GRAY, H::Center);
            let (r, bc) = if glassy {
                paint::glass_capsule(c, 179.5, 92.0, 60.0, 20.0, "clip-enable", 0.16, 0.42)
            } else {
                capsule(c, 179.5, 92.0, 60.0, 20.0, "clip-enable", theme::BTN, theme::BTN_HOVER)
            };
            bc.centered_text(209.5, 102.0, "开启", size::SMALL, W::Semibold, theme::WHITE, H::Center);            if r.clicked() { self.settings.clipboard_history = true; self.clipboard.set_enabled(true); self.settings.save(); }
            return;
        }
        // 只在版本变化时重建快照：之前是每帧把整份历史（最多 30×2 万字）克隆一遍。
        let version=self.clipboard.version();
        if self.clip_snapshot.0!=version { self.clip_snapshot=self.clipboard.snapshot(); }
        // 置顶条目按 top_order 排到前面；其余保持最近复制顺序。
        let items = {
            let mut v = (*self.clip_snapshot.1).clone();
            v.sort_by_key(|clip| (clip.top_order.is_none(), clip.top_order));
            v
        };
        let query = self.clip_query.trim().to_lowercase();
        let shown: Vec<usize> = if query.is_empty() {
            (0..items.len()).collect()
        } else {
            items.iter().enumerate().filter(|(_,clip)|clip.text.to_lowercase().contains(&query)).map(|(i,_)|i).collect()
        };
        let n = shown.len();
        let recent = items.iter().filter(|clip| !clip.pinned).count();
        // 搜索时输入框占掉卡片第一行，可见行数少一行。
        // 液态皮肤下要等融球水滴到位(drop_landed)才让位——否则点击放大镜的瞬间
        // 内容就提前少一行,而水滴还在飞,视觉上"让位"跑在动画前面。
        // 收起时融球一离开到位态(state!=2)内容立即恢复。
        let drop_landed = self.liquid_search_state == 2 && self.ls_bx.pos >= 150.0;
        let droplet = self.glassy() && self.hlsl_glass_pass();
        let searching = if droplet {
            drop_landed || !self.clip_query.is_empty()
        } else {
            self.clip_search_open || !self.clip_query.is_empty()
        };
        let rows = if searching { CLIP_ROWS - 1 } else { CLIP_ROWS };
        self.clip_first = self.clip_first.min(n.saturating_sub(rows));
        // 图片缩略图纹理缓存：只保留当前可见行的图片（最多 5 张），翻页/离开剪贴板
        // 页即释放；此前会把整份历史里的所有图片都留在内存和显存里。
        let visible_files: Vec<String> = shown
            .get(self.clip_first..(self.clip_first + rows).min(n))
            .unwrap_or(&[])
            .iter()
            .filter_map(|&i| items[i].image.as_ref().map(|im| im.file.clone()))
            .collect();
        self.clip_thumbs.retain(|file, _| visible_files.iter().any(|f| f == file));

        // 右上：条数与「清空」（只清未固定的）。
        if recent > 0 {
            let confirming = self.clip_confirm_clear.is_some_and(|at| self.t - at < 3.0);
            if !confirming { self.clip_confirm_clear = None; }
            let label = if confirming { crate::t!("pages.confirm") } else { crate::t!("pages.clear") };
            let lw = c.text_w(crate::t!("pages.clear"), size::SMALL, W::Regular)
                .max(c.text_w(crate::t!("pages.confirm"), size::SMALL, W::Regular)) + 16.0;
            let base = if confirming { Color32::from_rgb(120, 28, 36) } else { theme::BTN };
            let hover = if confirming { Color32::from_rgb(150, 34, 44) } else { theme::BTN_HOVER };
            let x = 351.0 - lw;
            let (r, bc) = if glassy && !confirming {
                paint::glass_capsule(header, x, 11.5, lw, 17.0, "clip-clear", 0.14, 0.42)
            } else {
                capsule(header, x, 11.5, lw, 17.0, "clip-clear", base, hover)
            };
            bc.text(x + lw / 2.0, 23.5, label, size::SMALL, W::Regular, theme::WHITE, H::Center);
            let r = r.on_hover_text(if confirming { crate::t!("pages.click_again_to_clear_unpinned_items") } else { crate::t!("pages.clear_unpinned_items") });
            if r.clicked() {
                if confirming {
                    self.clipboard.lock().clear_recent();
                    self.clip_first = 0;
                    self.clip_confirm_clear = None;
                    self.say(crate::t!("pages.clipboard_history_cleared_pinned_items_kept"));
                } else {
                    self.clip_confirm_clear = Some(self.t);
                }
            }
        }

        if n == 0 {
            c.dashed(42.0, 32.0, 335.0, 91.0, 12.0, 1.2, Color32::from_gray(70), 0.0);
            if query.is_empty() {
                paint::clipboard_glyph(c, 209.5, 58.0, 22.0, Color32::from_gray(200), Color32::from_gray(80));
                c.text(209.5, 93.0, "复制的文字和图片会出现在这里", 12.0, W::Semibold, theme::WHITE, H::Center);
                c.text(209.5, 108.0, "记录保存在本机，重新打开仍可查看", size::TINY, W::Regular, theme::GRAY, H::Center);
            } else {
                c.text(209.5, 70.0, "没有匹配的记录", 12.0, W::Semibold, theme::WHITE, H::Center);
                c.text(209.5, 86.0, "换个关键词试试，或点右侧小叉退出搜索", size::TINY, W::Regular, theme::GRAY, H::Center);
            }
            self.clip_search(c, _cmds);            return;
        }

        // 卡片白边始终保留。融球材质已与其他控件统一，展开后叠在卡片顶边也不会
        // 出现"双层不同步"——之前抑制卡片白边反而让剪贴板整块丢了轮廓。
        if glassy {
            paint::glass_chip(c, 42.0, 31.0, 335.0, 93.0, 12.0, 0.05);
        } else {
            c.fill(42.0, 31.0, 335.0, 93.0, 12.0, theme::CARD);
        }
        // 超过一屏时右侧细滚动条，滚轮查看。
        if n > rows {
            let (top, track) = (38.0, 79.0);
            let thumb = (track * rows as f32 / n as f32).max(12.0);
            let y = top + (track - thumb) * self.clip_first as f32 / (n - rows) as f32;
            c.fill(371.0, top, 2.5, track, 1.25, Color32::from_white_alpha(14));
            c.fill(371.0, y, 2.5, thumb, 1.25, Color32::from_white_alpha(70));
        }
        // 搜索框拿到键盘焦点时：↑↓ 选行、Enter 复制。选中行始终保持在可视范围内。
        // 用 searching(含融球到位判定)而非 clip_search_open,避免动画途中就响应键盘。
        if searching && self.clip_typing && !shown.is_empty() {
            let (down, up, enter) = c.ui.ctx().input(|i| (i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::Enter)));
            if down { self.clip_sel=(self.clip_sel+1).min(n-1); }
            if up { self.clip_sel=self.clip_sel.saturating_sub(1); }
            self.clip_sel=self.clip_sel.min(n-1);
            if self.clip_sel<self.clip_first { self.clip_first=self.clip_sel; }
            if self.clip_sel>=self.clip_first+rows { self.clip_first=self.clip_sel+1-rows; }
            if enter { self.copy_clip(&items[shown[self.clip_sel]], _cmds); }
        }
        // 0 复制 1 置顶 2 固定 3 删除；按稳定 uid 定位，避免重复文字串到别的记录。
        let mut action: Option<(u64, u8)> = None;
        for (row, index) in shown.iter().copied().skip(self.clip_first).take(rows).enumerate() {
            let clip = &items[index];
            let y = if searching { 62.0 } else { 44.0 } + row as f32 * 22.5;
            let r = c.hit(48.0, y - 10.0, 254.0, 20.0, ("clip", index, clip.text.len(), clip.at.as_str()));
            let (h, _) = c.hover_t(&r);
            let selected = searching && self.clip_typing && self.clip_first+row == self.clip_sel;
            if selected {
                c.fill(48.0, y - 10.0, 254.0, 20.0, 7.0, Color32::from_white_alpha(26));
            } else if h > 0.01 {
                c.fill(48.0, y - 10.0, 254.0, 20.0, 7.0, Color32::from_white_alpha((12.0 * h) as u8));
            }
            if clip.pinned {
                paint::pin(c, 58.0, y, 9.0, theme::BLUE);
            } else {
                c.circle(58.0, y, 2.2, Color32::from_gray(110));
            }
            let mut label_x = 68.0;
            let mut hover_tex: Option<egui::TextureHandle> = None;
            if let Some(meta) = &clip.image {
                // 图片条目画 16×16 缩略图；纹理按需解码，缓存按文件名。
                let tex = self.clip_thumbs.get(&meta.file).cloned().or_else(|| {
                    let path = crate::model::config_dir().join("clip-images").join(&meta.file);
                    let bytes = std::fs::read(&path).ok()?;
                    // 只用于 16×16 缩略图和 160×80 tooltip 预览：先缩到 320×160 再上传纹理。
                    // 此前按原图解码（最大 16M 像素 ≈ 64MB RGBA）常驻内存与显存。
                    let img = image::load_from_memory(&bytes).ok()?.thumbnail(320, 160).into_rgba8();
                    let ci = egui::ColorImage::from_rgba_unmultiplied(
                        [img.width() as usize, img.height() as usize], img.as_raw());
                    let tex = c.ui.ctx().load_texture(meta.file.clone(), ci, egui::TextureOptions::LINEAR);
                    self.clip_thumbs.insert(meta.file.clone(), tex.clone());
                    Some(tex)
                });
                if let Some(tex) = tex {
                    c.painter.image(tex.id(), c.rect(68.0, y - 8.0, 16.0, 16.0),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                    hover_tex = Some(tex); // tooltip 里画放大预览用
                } else {
                    c.fill(68.0, y - 8.0, 16.0, 16.0, 3.0, theme::BTN);
                }
                label_x = 88.0;
            }
            // 文字区止于时间列，时间右侧留给「处理」按钮（仅文字条目；图片不能翻译/润色），
            // 置顶/图钉/删除依次排在 302+，互不重叠。
            let smart_width = if cfg!(windows) && clip.image.is_none() && !clip.text.trim().is_empty() { 32.0 } else { 0.0 };
            let text = c.fit(&crate::clipboard::preview(&clip.text), size::BODY, W::Regular, 200.0 - (label_x - 68.0) - smart_width);
            c.text(label_x, y + 3.8, &text, size::BODY, W::Regular, Color32::from_gray(235), H::Left);
            c.text(300.0 - smart_width, y + 3.5, &clip.at, size::TINY, W::Regular, theme::DIM, H::Right);
            #[cfg(windows)]
            if smart_width > 0.0 {
                let smart = c.hit(270.0, y - 9.0, 31.0, 18.0, ("clip-smart", index))
                    .on_hover_text(crate::tr!("提取待办、翻译或润色", "Create task, translate or polish"));
                c.centered_text(285.5, y, "处理", size::TINY, W::Semibold, theme::BLUE, H::Center);
                if smart.clicked() { self.smart_shelf_text(clip.text.clone(), c.ui.ctx()); }
            }
            let full_text = clip.text.clone();
            let r = r.on_hover_ui(move |ui| {
                if let Some(tex) = &hover_tex {
                    // 图片预览：画布只有 270 高，条目在 y≈44–124，tooltip 向下展开
                    // 必须够矮才不超窗口底部、阴影不被裁。压到 220×120 + 一行说明。
                    let size = tex.resolution_vec2();
                    let scale = (160.0 / size.x).min(80.0 / size.y).min(1.0);
                    let shown = if scale < 1.0 { size * scale } else { size };
                    ui.add(egui::Image::new((tex.id(), shown)).fit_to_exact_size(shown));
                    ui.label(format!("{full_text} · 点击复制"));
                } else {
                    // 长文字省略号截断，保证 tooltip 完整不超屏。
                    // 用 ScrollArea 会被岛仔的自定义滚轮翻页抢走事件，滚不动。
                    const TIP_CHARS: usize = 180;
                    let chars: Vec<char> = full_text.chars().collect();
                    let tip: String = if chars.len() > TIP_CHARS {
                        format!("{}…", chars[..TIP_CHARS].iter().collect::<String>())
                    } else {
                        full_text.clone()
                    };
                    ui.label(&tip);
                    ui.label(crate::t!("pages.click_to_copy"));
                }
            });
            let uid = clip.uid;
            let widget_key = egui::Id::unique(uid);
            let topped = clip.top_order.is_some();
            let top = c.hit(302.0, y - 9.0, 18.0, 18.0, ("clip-top", widget_key)).on_hover_text(crate::t!("pages.clipboard_top"));
            let top_color = if topped || top.hovered() { theme::BLUE } else { theme::GRAY };
            c.seg((306.5, y - 4.5), (315.5, y - 4.5), 1.2, top_color);
            c.seg((311.0, y - 1.5), (311.0, y + 5.0), 1.2, top_color);
            c.seg((311.0, y - 1.5), (307.9, y + 1.5), 1.2, top_color);
            c.seg((311.0, y - 1.5), (314.1, y + 1.5), 1.2, top_color);
            let pin = c.hit(323.0, y - 9.0, 18.0, 18.0, ("clip-pin", widget_key)).on_hover_text(if clip.pinned { "取消固定" } else { "固定（清空时保留）" });            paint::pin(c, 332.0, y, 9.0, if clip.pinned || pin.hovered() { theme::BLUE } else { theme::GRAY });
            let delete = c.hit(345.0, y - 9.0, 17.0, 18.0, ("clip-delete", widget_key)).on_hover_text(crate::t!("pages.delete_item"));
            paint::close(c, 353.5, y, 2.4, theme::GRAY);
            if delete.clicked() { action = Some((uid, 3)); }
            else if pin.clicked() { action = Some((uid, 2)); }
            else if top.clicked() { action = Some((uid, 1)); }
            else if r.clicked() { action = Some((uid, 0)); }
        }
        match action {
            Some((uid, 0)) => {
                if let Some(clip) = items.iter().find(|c| c.uid == uid) { self.copy_clip(clip, _cmds); }
            }
            Some((uid, 1)) => {
                if self.clipboard.lock().toggle_top(uid).is_some_and(|v| v) { self.clip_first = 0; }
                c.ui.ctx().request_repaint();
            }
            Some((uid, 2)) => {
                let mut history = self.clipboard.lock();
                let limit = history.position_uid(uid).is_some_and(|index| !history.toggle_pin(index));
                drop(history);
                if limit { self.say(crate::t!("pages.up_to_max_pinned_items", max = crate::clipboard::MAX_PINNED)); }
            }
            Some((uid, _)) => {
                let mut history = self.clipboard.lock();
                if let Some(index) = history.position_uid(uid) { history.remove(index); }
            }
            None => {}
        }
        // 搜索框最后画：它浮在卡片上沿，画在卡片之前会被卡片底色盖掉。
        self.clip_search(c, _cmds);
    }
}
