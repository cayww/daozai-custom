//! page/performance 的 memory 相关方法。
use super::*;

impl App {
    pub(super) fn performance_memory(&self, c: &Card, r: &Reading, color: Color32, t: f64) {
        self.hero(c, "memory", r.ram(), &percent(r.ram()), crate::t!("performance_ui.used"), color);
        let (used, total) = r.memory.unwrap_or((0, 0));
        self.hero_rows(c, [
            (crate::t!("performance_ui.used"), r.memory.map_or_else(|| "—".into(), |_| bytes(used)), INK),
            (crate::t!("performance_ui.available"), r.memory.map_or_else(|| "—".into(), |_| bytes(total.saturating_sub(used))), INK),
            (crate::t!("performance_ui.cache"), r.memory.map_or_else(|| "—".into(), |_| bytes(memory_parts(r).0[2].1)), INK),
            (crate::t!("performance_ui.total"), r.memory.map_or_else(|| "—".into(), |_| bytes(total)), INK),
        ]);
        let (parts, free) = memory_parts(r);
        let whole = total.max(1) as f32;
        let bar = [COL_X, VIZ_Y - 1., COL_W, 28.];
        let legend_y = VIZ_Y + 44.;
        let legend_w = COL_W / 2.;
        let legend = |i: usize| (COL_X + (i % 2) as f32 * legend_w, legend_y + (i / 2) as f32 * 16.);
        // 只有悬停构成条本身时突出对应的一段，其余压暗，标题右侧换成这一段的大小；图例只跟着变暗，自己不响应。
        let pointer = c.ui.ctx().pointer_hover_pos().map(|p| c.to_local(p));
        let mut focus = None;
        // 「可用」= 缓存 + 空闲（缓存随时能让给程序用），在条上是已用之后的整段；悬停这一段时整段一起亮。
        let available = total.saturating_sub(used);
        let used_share = if c.live { c.ui.ctx().animate_value_with_time(egui::Id::unique("performance-memory-available"), used as f32 / whole, 0.5) } else { used as f32 / whole };
        let mut available_hover = false;
        if let Some(p) = pointer.filter(|_| c.live) {
            if (bar[1]..bar[1] + bar[3]).contains(&p.y) && (bar[0]..bar[0] + bar[2]).contains(&p.x) {
                let at = (p.x - bar[0]) / bar[2];
                if at >= used_share {
                    available_hover = true;
                    focus = Some(2);
                } else {
                    let mut acc = 0.;
                    focus = parts.iter().position(|(_, n, _)| {
                        acc += *n as f32 / whole;
                        at < acc
                    });
                }
            }
        }
        // 悬停下面的某个程序：整条压暗，只点亮「程序」段里属于它的那一小截（按排行顺序从左往右排）。
        // 在列表里上下移动时亮块滑到下一个程序，不会先全亮再亮起。
        let programs = &r.by_memory;
        let offset = self.list_offset(c, View::Memory, programs.len());
        let hovered = row_hover(c, LIST_Y, LIST_ROWS, offset, programs.len());
        let ctx = c.ui.ctx().clone();
        // 刚移进列表时亮块直接出现在当前行，之后在行间移动才滑过去。
        let was = ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<bool>(egui::Id::unique("performance-memory-span-on")), hovered.is_some()));
        let glide = if was { 0.14 } else { 0. };
        let span = hovered.map(|i| {
            let limit = parts[0].1 as f32 / whole;
            let before: u64 = programs[..i].iter().map(|p| p.memory).sum();
            let from = (before as f32 / whole).min(limit);
            let to = (from + programs[i].memory as f32 / whole).min(limit);
            let ease = |id: &str, v: f32| ctx.animate_value_with_time(egui::Id::unique(("performance-memory-span", id)), v, glide);
            (ease("from", from), ease("to", to))
        });
        let note = match (hovered, focus) {
            (Some(i), _) => format!("{} {}", programs[i].display_name(), bytes(programs[i].memory)),
            (None, _) if available_hover => crate::t!("performance_ui.available_2", arg0 = bytes(available)),
            (None, Some(i)) => format!("{} {}", parts[i].0, bytes(parts[i].1)),
            (None, None) => crate::t!("performance_ui.available_2", arg0 = bytes(available)),
        };
        let focus = if hovered.is_some() { Some(0) } else { focus };
        self.section(c, VIZ_Y - 7., crate::t!("performance_ui.memory_breakdown"), &note, if focus.is_some() { INK } else { FAINT });
        let energy = r.ram().unwrap_or(0.) / 100.;
        // 悬停「可用」时条本身不点亮任何一段：可用是余量，只用括号和一圈淡描边圈出来，和点亮某一段区分开。
        let bar_focus = if span.is_some() { Some(usize::MAX) } else if available_hover { None } else { focus };
        glass_bar(c, bar, &parts.map(|(_, n, col)| (n as f32 / whole, col)), bar_focus, energy, t, 17, "memory");
        if let Some((from, to)) = span {
            glass_span(c, bar, from, to, color, energy, t, 17);
        }
        // 条下方一道细括号标出「可用」那一整段（缓存 + 空闲）。悬停时已用部分轻轻压暗，
        // 可用段只描一圈淡淡的边、括号稍微提亮，不发光，比悬停程序、内核那种点亮要安静。
        let [bx, by, bw, bh] = bar;
        let a = bx + bw * used_share.clamp(0., 1.);
        if bx + bw - a > 6. {
            let cache = mix(RAM, NET, 0.75);
            let ink = alpha(cache, if available_hover { 0.85 } else { 0.55 });
            let y = by + bh + 5.;
            c.seg((a + 1., y), (bx + bw - 1., y), 1., ink);
            for x in [a + 1., bx + bw - 1.] {
                c.seg((x, y - 3.), (x, y + 0.5), 1., ink);
            }
            if available_hover {
                c.fill(bx + 1., by + 1., (a - bx - 1.).max(0.), bh - 2., 2., alpha(Color32::BLACK, 0.35));
                c.stroke(a + 0.5, by + 0.5, (bx + bw - a - 1.).max(0.), bh - 1., 2., 1., alpha(cache, 0.4));
            }
        }
        let rows = parts.iter().copied().chain([(crate::t!("performance_ui.free"), free, Color32::from_rgb(58, 62, 70))]);
        for (i, (label, amount, col)) in rows.enumerate() {
            let (x, y) = legend(i);
            let dim = focus.is_some_and(|f| f != i) && !(available_hover && i == 3);
            c.circle(x + 3., y - 3.5, 2.5, if dim { alpha(col, 0.35) } else { col });
            c.text(x + 10., y, label, 9., W::Regular, if dim { FAINT } else { MUTED }, H::Left);
            c.text(x + legend_w - 10., y, &bytes(amount), 9., W::Bold, if dim { FAINT } else { INK }, H::Right);
        }
        let peak = self.peak(|s| s.ram(), 60.).map(|p| crate::t!("performance_ui.peak_p_0", p = p : {:.0})).unwrap_or_default();
        self.section(c, 182., crate::t!("performance_ui.last_minute"), &peak, FAINT);
        self.trend(c, |s| s.ram(), 100., color, [COL_X, 188., COL_W, 28.]);
        self.section(c, LIST_Y, crate::t!("performance_ui.top_apps_by_memory"), "", FAINT);
        self.program_rows(c, LIST_Y, LIST_ROWS, &r.by_memory, Some(offset), color, |p| (p.memory as f32, bytes(p.memory)));
    }
}
