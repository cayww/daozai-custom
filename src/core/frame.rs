//! 每帧渲染输出协议：原生窗口区域、命中区与外壳命令。
//!
//! 从 `app.rs` 搬出；`app.rs` 用 `pub use` 保持旧路径。
use crate::core::protocol::Cmd;
use crate::model;
use crate::shape;
use eframe::egui::{Pos2, Rect, Vec2};



pub struct FrameOut {
    /// 原生窗口应保留的可见区域（相对 `win` 左上角）。
    pub region: Rect,
    /// 毛玻璃 + 系统模糊时，替代 `region` 的贴合轮廓；其余情况为 None。
    pub glass: Option<Vec<GlassShape>>,
    /// 鼠标命中区（相对 `win` 左上角），区域外点击穿透到下层窗口。
    pub hit: Rect,
    /// 切到较矮页面时旧页边缘临时保留的续滚范围，不参与绘制/点击命中。
    /// 极简细条只感应悬停，点击交给下层窗口（命中区清零由 main.rs 消费）。
    /// 光标停在原触发区的岛外部分时，由原生监视线程检测移动。
    pub watch_outside_hover: bool,
    pub click_through: bool,
    /// 极简收起态细条的精确矩形，供原生层在深休眠下按细条范围唤醒（不用覆盖整窗的 GetWindowRgnBox）。
    pub strip_rect: Option<Rect>,
    pub page_scroll_area: Option<Rect>,
    pub notice_hit: Option<Rect>,
    /// 当前可点击的通知范围（相对 `win` 左上角），供顶部任务栏遮挡判断。
    pub top_bar_notice: Option<Rect>,
    /// 文件拖入感应区；独立于普通鼠标命中区。
    pub file_drop_zone: Option<Rect>,
    /// 展开状态立即生效，不等待展开动画结束。
    pub expanded: bool,
    pub editing: bool,
    pub animating: bool,
    pub repaint_after: std::time::Duration,
    /// D3D12 材质栈待绘制的岛体层；仅 `--features d3d12` 时存在。
    #[cfg(all(windows, feature = "d3d12"))]
    pub material_layer: Option<crate::d3d12::material::Layer>,
    pub cmds: Vec<Cmd>,
}
/// 毛玻璃皮肤下原生窗口区域的组成部分（相对 `win` 左上角，逻辑点）。
/// 系统模糊只出现在窗口区域内，所以区域要贴合岛体轮廓，而不是外接矩形。
#[derive(Clone, Debug, PartialEq)]
pub enum GlassShape {
    /// 任意闭合轮廓。
    Outline(Vec<Pos2>),
    /// 岛体 / 通知胶囊：顶部外翻肩部 + 竖直侧边 + 底部圆角（参数同 `shape::fill`）。
    Notch { rect: Rect, flare: f32, flare_h: f32, radius: f32 },
    /// 停靠在左右边缘的岛体：肩部沿屏幕边缘展开（参数同 `shape::fill_docked`）。
    Docked { rect: Rect, dock: model::Dock, flare: f32, flare_h: f32, radius: f32 },
    /// 圆角矩形（通知详情、提示、浮动确认）。
    Round(Rect, f32),
}

impl GlassShape {
    /// 闭合轮廓（逻辑点）；窗口区域按它裁剪。
    pub fn outline(&self) -> Vec<Pos2> {
        match self {
            Self::Outline(points) => points.clone(),
            Self::Notch { rect, flare, flare_h, radius } => shape::outline(*rect, *flare, *flare_h, *radius),
            Self::Docked { rect, dock, flare, flare_h, radius } => shape::outline_docked(*rect, *dock, *flare, *flare_h, *radius),
            Self::Round(r, radius) => shape::outline(*r, 0.0, 0.5, *radius),
        }
    }
}

/// 一块系统模糊：物理像素的窗口坐标与圆角半径（0 = 直角）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlurPiece {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub radius: f32,
}

/// 把毛玻璃轮廓拆成合成引擎能直接表达的圆角矩形块：
/// 主体向上多延伸一个圆角半径，让顶部两角落在窗口外，只留下底部圆角；
/// 外翻的肩部按物理像素逐行拼出（相邻同宽的行合并），边缘误差不超过半个像素。
pub fn blur_pieces(shapes: &[GlassShape], ppp: f32) -> Vec<BlurPiece> {
    let mut out = Vec::new();
    for shape in shapes {
        match shape {
            GlassShape::Docked { rect, dock, flare, flare_h, radius } => {
                if rect.width() <= 0.0 || rect.height() <= 0.0 { continue; }
                // 在贴顶坐标系里按刘海拆块，再把每块转到左 / 右边缘（宽高互换）。
                let (map, frame) = shape::EdgeMap::of(*rect, *dock);
                let mut pieces = blur_pieces(&[GlassShape::Notch { rect: frame, flare: *flare, flare_h: *flare_h, radius: *radius }], ppp);
                let edge = (map.apply(Pos2::ZERO).x * ppp).round();
                for p in &mut pieces {
                    let (x, y, w, h) = (p.x, p.y, p.w, p.h);
                    *p = BlurPiece { x: if *dock == model::Dock::Left { edge + y } else { edge - y - h }, y: x, w: h, h: w, radius: p.radius };
                }
                out.extend(pieces);
            }
            GlassShape::Notch { rect, flare, flare_h, radius } => {
                if rect.width() <= 0.0 || rect.height() <= 0.0 { continue; }
                let r = radius.min(rect.height() * 0.5).min(rect.width() * 0.5).max(0.0) * ppp;
                let fh = flare_h.min(rect.height() * 0.5).max(0.5) * ppp;
                let (x0, x1, y0, y1) = ((rect.left() * ppp).round(), (rect.right() * ppp).round(), (rect.top() * ppp).round(), (rect.bottom() * ppp).round());
                out.push(BlurPiece { x: x0, y: y0 - r, w: x1 - x0, h: y1 - y0 + r, radius: r });
                let rows = fh.ceil() as i32;
                let mut i = 0;
                while i < rows {
                    let wing = |row: i32| (flare * ppp * (1.0 - ((row as f32 + 0.5) / fh).min(1.0)).powf(2.4)).round();
                    let w = wing(i);
                    if w < 1.0 { break; }
                    let mut h = 1;
                    while i + h < rows && wing(i + h) == w { h += 1; }
                    let y = y0 + i as f32;
                    out.push(BlurPiece { x: x0 - w, y, w, h: h as f32, radius: 0.0 });
                    out.push(BlurPiece { x: x1, y, w, h: h as f32, radius: 0.0 });
                    i += h;
                }
            }
            GlassShape::Round(r, radius) => {
                let (x,y,right,bottom)=((r.left()*ppp).round(),(r.top()*ppp).round(),(r.right()*ppp).round(),(r.bottom()*ppp).round());
                let (w,h)=(right-x,bottom-y);
                if w<=0.0 || h<=0.0 {continue;}
                // 收起动画先按物理边界取整，再限制圆角，避免上下圆弧在中线交叠。
                out.push(BlurPiece { x,y,w,h,radius:(radius*ppp).max(0.0).min(w.min(h)*0.5) });
            }
            GlassShape::Outline(points) => {
                // 任意轮廓只能退化为外接矩形；岛体本身走 Notch，不会用到这里。
                let b = Rect::from_points(points);
                if b.is_positive() {
                    out.push(BlurPiece { x: (b.left() * ppp).round(), y: (b.top() * ppp).round(), w: (b.width() * ppp).round(), h: (b.height() * ppp).round(), radius: 0.0 });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod blur_piece_tests {
    use super::*;

    fn covered(pieces: &[BlurPiece], x: f32, y: f32) -> bool {
        pieces.iter().any(|p| {
            if !(x >= p.x && x < p.x + p.w && y >= p.y && y < p.y + p.h) { return false; }
            // 圆角：只判断四角的圆弧外侧
            let r = p.radius;
            let cx = x.clamp(p.x + r, p.x + p.w - r);
            let cy = y.clamp(p.y + r, p.y + p.h - r);
            (x - cx).powi(2) + (y - cy).powi(2) <= r * r + 1e-3
        })
    }

    #[test]
    fn blur_follows_the_island_outline_not_its_bounding_box() {
        for ppp in [1.0, 1.25, 1.5, 2.0] {
            let rect = Rect::from_min_size(Pos2::new(110.0, 0.0), Vec2::new(419.0, 140.0));
            let shape = GlassShape::Notch { rect, flare: 17.6, flare_h: 16.0, radius: 33.0 };
            let pieces = blur_pieces(std::slice::from_ref(&shape), ppp);
            let outline = shape.outline();
            // 轮廓内部的点都被模糊覆盖，外部（含底部圆角外、肩部外）都不覆盖；边缘留 1.5 像素容差。
            let inside = |x: f32, y: f32| {
                let mut c = false;
                let mut prev = *outline.last().unwrap();
                for &next in &outline {
                    if (next.y > y) != (prev.y > y) && x < (prev.x - next.x) * (y - next.y) / (prev.y - next.y) + next.x { c = !c; }
                    prev = next;
                }
                c
            };
            let mut checked = 0;
            for yi in 0..(150.0 * ppp) as i32 {
                for xi in ((80.0 * ppp) as i32..(560.0 * ppp) as i32).step_by(3) {
                    let (x, y) = (xi as f32 + 0.5, yi as f32 + 0.5);
                    let (lx, ly) = (x / ppp, y / ppp);
                    let deep_in = inside(lx, ly) && [(-1.5, 0.0), (1.5, 0.0), (0.0, 1.5), (0.0, -1.5)].iter().all(|(dx, dy)| inside(lx + dx / ppp, (ly + dy / ppp).max(0.01)));
                    let far_out = !inside(lx, ly) && [(-1.5, 0.0), (1.5, 0.0), (0.0, 1.5), (0.0, -1.5)].iter().all(|(dx, dy)| !inside(lx + dx / ppp, ly + dy / ppp));
                    if deep_in { assert!(covered(&pieces, x, y), "{ppp} 缩放下岛体内 ({x},{y}) 没有模糊"); checked += 1; }
                    if far_out && y >= 0.0 { assert!(!covered(&pieces, x, y), "{ppp} 缩放下岛体外 ({x},{y}) 不能出现模糊"); }
                }
            }
            assert!(checked > 1000);
            assert!(pieces.len() < 60, "肩部合并后块数应很少：{}", pieces.len());
        }
    }

    #[test]
    fn side_docked_blur_follows_the_rotated_outline() {
        for dock in [model::Dock::Left, model::Dock::Right] {
            for ppp in [1.0, 1.5] {
                let x = if dock == model::Dock::Left { 0.0 } else { 81.0 };
                let shape = GlassShape::Docked { rect: Rect::from_min_size(Pos2::new(x, 200.0), Vec2::new(419.0, 140.0)), dock, flare: 17.6, flare_h: 16.0, radius: 33.0 };
                let pieces = blur_pieces(std::slice::from_ref(&shape), ppp);
                let outline = shape.outline();
                let inside = |x: f32, y: f32| {
                    let mut c = false;
                    let mut prev = *outline.last().unwrap();
                    for &next in &outline {
                        if (next.y > y) != (prev.y > y) && x < (prev.x - next.x) * (y - next.y) / (prev.y - next.y) + next.x { c = !c; }
                        prev = next;
                    }
                    c
                };
                let mut checked = 0;
                for yi in ((170.0 * ppp) as i32..(370.0 * ppp) as i32).step_by(2) {
                    for xi in (0..(500.0 * ppp) as i32).step_by(3) {
                        let (px, py) = (xi as f32 + 0.5, yi as f32 + 0.5);
                        let (lx, ly) = (px / ppp, py / ppp);
                        let near = [(-1.5, 0.0), (1.5, 0.0), (0.0, 1.5), (0.0, -1.5)];
                        let deep_in = inside(lx, ly) && near.iter().all(|(dx, dy)| inside((lx + dx / ppp).clamp(0.01, 499.99), ly + dy / ppp));
                        let far_out = !inside(lx, ly) && near.iter().all(|(dx, dy)| !inside(lx + dx / ppp, ly + dy / ppp));
                        if deep_in { assert!(covered(&pieces, px, py), "{dock:?} {ppp}: 岛体内 ({px},{py}) 没有模糊"); checked += 1; }
                        let on_canvas = lx > 0.5 && lx < 499.5;
                        if far_out && on_canvas { assert!(!covered(&pieces, px, py), "{dock:?} {ppp}: 岛体外 ({px},{py}) 不能有模糊"); }
                    }
                }
                assert!(checked > 1000);
            }
        }
    }

    #[test]
    fn collapsing_pill_blur_radius_fits_the_physical_bounds() {
        for ppp in [1.0,1.25,1.5,2.0] {
            for height in [30.02,30.3,30.49,30.5,30.8,31.0,31.2,32.1,35.3] {
                let rect=Rect::from_min_size(Pos2::new(230.23,6.0),Vec2::new(179.31,height));
                let radius=15.0+(height-30.0)*0.1;
                let pieces=blur_pieces(&[GlassShape::Round(rect,radius)],ppp);
                assert_eq!(pieces.len(),1);
                let p=pieces[0];
                assert!(p.radius*2.0<=p.w.min(p.h),"收起时圆弧不能超过物理边界：ppp={ppp}, height={height}, piece={p:?}");
                assert_eq!(p.x+p.w,(rect.right()*ppp).round(),"模糊与岛体右边界应使用同一像素位置");
                assert_eq!(p.y+p.h,(rect.bottom()*ppp).round(),"模糊与岛体下边界应使用同一像素位置");
            }
        }
    }

    #[test]
    fn rounded_rectangles_and_empty_shapes() {
        let pieces = blur_pieces(&[GlassShape::Round(Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(100.0, 40.0)), 10.0)], 1.5);
        assert_eq!(pieces, vec![BlurPiece { x: 15.0, y: 30.0, w: 150.0, h: 60.0, radius: 15.0 }]);
        assert!(blur_pieces(&[GlassShape::Notch { rect: Rect::NOTHING, flare: 5.0, flare_h: 8.0, radius: 12.0 }], 1.0).is_empty());
        // 极简细条：没有肩部，只有一块
        let tiny = blur_pieces(&[GlassShape::Notch { rect: Rect::from_min_size(Pos2::new(298.0, 0.0), Vec2::new(44.0, 4.5)), flare: 0.0, flare_h: 8.0, radius: 2.25 }], 1.25);
        assert_eq!(tiny.len(), 1);
    }
}




/// 帧时间差：`dt` 用于动画（夹到 100ms），`elapsed` 用于状态续期（不截断）。
pub(crate) fn frame_timing(last_t: Option<f64>, now: f64) -> (f32, f32) {
    let dt = match last_t {
        Some(t0) => (now - t0).clamp(0.0, 0.1) as f32,
        None => 0.0,
    };
    let elapsed = last_t.map(|at| (now - at).max(0.0) as f32).unwrap_or(0.0);
    (dt, elapsed)
}

/// 液态玻璃抓屏节拍：有形变/按压/悬停时每帧抓，静止时降频；非液态皮肤为 0。
pub(crate) fn glass_tick(skin: model::Skin, morph: f32, ctl_down: bool, cursor_in_window: bool) -> u8 {
    if skin != model::Skin::Liquid { return 0; }
    if morph > 0.01 || ctl_down || cursor_in_window { 1 } else { 3 }
}

/// 液态玻璃深浅目标：自动模式先用 OKLab tone 滞回，再对 WCAG 极端值兜底。
pub(crate) fn liquid_target(theme: model::LiquidTheme, tone: f32, wcag: f32, current: f32) -> f32 {
    let target = theme.target_tone(tone, current);
    if theme != model::LiquidTheme::Auto { return target; }
    if wcag > 0.82 { 1.0 } else if wcag < 0.06 { 0.0 } else { target }
}

/// 收起态通知胶囊的目标宽度：紧凑模式且有通知/铃铛时占 44px，否则不占位。
pub(crate) fn notice_width_target(compact: bool, messenger_notice: bool, has_notice: bool, has_bell: bool) -> f32 {
    if !messenger_notice && compact && (has_notice || has_bell) { 44.0 } else { 0.0 }
}

/// 未放日期组时，时钟按 12 小时制 / 秒数额外占宽。
pub(crate) fn clock_extra_width(show_period: bool, show_seconds: bool) -> f32 {
    let mut extra = 0.0;
    if show_period { extra += 40.0; }
    if show_seconds { extra += 24.0; }
    extra
}

/// 玻璃底色的逐帧逼近：首帧直接落到目标，之后按 3.0 速率平滑。
pub(crate) fn glass_tint_step(
    skin: model::Skin,
    backdrop: Option<[f32; 3]>,
    glass_blur: bool,
    current: f32,
    dt: f32,
) -> f32 {
    let target = if skin == model::Skin::GlassLight {
        crate::glass::light_tint(backdrop, glass_blur)
    } else {
        crate::glass::glass_tint(backdrop, glass_blur)
    };
    if current <= 0.0 { target } else { crate::anim::approach(current, target, 3.0, dt) }
}

/// 通知详情的淡入淡出：有通知时 16.0 速率，散场时 8.0。
pub(crate) fn notice_alpha(current: f32, has_notice: bool, dt: f32) -> f32 {
    crate::anim::approach(
        current,
        if has_notice { 1.0 } else { 0.0 },
        if has_notice { 16.0 } else { 8.0 },
        dt,
    )
}

/// 布尔状态驱动的 0/1 动画量（拖拽框等），速率 16.0。
pub(crate) fn approach_flag(current: f32, active: bool, dt: f32) -> f32 {
    crate::anim::approach(current, if active { 1.0 } else { 0.0 }, 16.0, dt)
}

/// 通知/徽章热区命中：展开时把热区向面板方向延伸，覆盖图标与面板之间的空隙。
pub(crate) fn notice_rect_hovered(
    cursor: Option<Pos2>,
    rects: &[Rect],
    open: bool,
    side: bool,
    hit: Rect,
    details: Option<Rect>,
) -> bool {
    cursor.is_some_and(|c| {
        rects.iter().any(|&r| {
            let mut r = r;
            if open {
                r.extend_with_x(hit.x_range().clamp(r.center().x));
                if !side { r.extend_with_y(hit.top()); }
            }
            r.contains(c)
        }) || details.is_some_and(|r| r.contains(c))
    })
}

/// 悬停是否要求展开：通知被紧凑模式或非通知场景放行时才生效。
pub(crate) fn hover_wants_open(
    page_hover: bool,
    open: bool,
    opening_area_hovered: bool,
    hover_lock: bool,
    notices_ok: bool,
) -> bool {
    (page_hover || open && opening_area_hovered) && !hover_lock && notices_ok
}

/// 最终展开意图：插件详情、保持展开、悬停、通知、强开、拖拽/放置、音量拖动、编辑态任一成立即展开。
#[allow(clippy::too_many_arguments)]
pub(crate) fn expand_wants(
    plugin_detail: bool,
    hold_open: bool,
    hover_wants: bool,
    open: bool,
    on_notice: bool,
    forced_open: bool,
    drag_hot: bool,
    drop_hovered: bool,
    volume_dragging: bool,
    editing: bool,
) -> bool {
    plugin_detail || hold_open || hover_wants
        || open && on_notice
        || open && forced_open
        || drag_hot || drop_hovered || volume_dragging
        || editing && open
}

/// 光标是否落在主命中区或附加菜单区内。
pub(crate) fn cursor_in_rects(cursor: Option<Pos2>, primary: Rect, extra: Option<Rect>) -> bool {
    cursor.is_some_and(|c| primary.contains(c) || extra.is_some_and(|r| r.contains(c)))
}

/// 页面独立滚动区是否继续保留：仅在展开、可悬停、光标在内且无按键打断时有效。
pub(crate) fn keep_page_scroll_area(
    area: Rect,
    open: bool,
    hover_lock: bool,
    fullscreen_hidden: bool,
    screen_locked: bool,
    cursor: Option<Pos2>,
    input_blocked: bool,
) -> bool {
    open && !hover_lock
        && !fullscreen_hidden && !screen_locked
        && cursor.is_some_and(|c| area.contains(c))
        && !input_blocked
}

/// 插件胶囊快捷热区是否应屏蔽普通悬停：收起态且有固定显示时，光标压在胶囊上不算面板悬停。
#[cfg(feature = "sdk-js")]
pub(crate) fn pinned_entry_blocks_hover(
    cursor: Option<Pos2>,
    open: bool,
    pinned_displays_empty: bool,
    rects: &[(model::Dock, Rect)],
) -> bool {
    !open && !pinned_displays_empty
        && cursor.is_some_and(|p| rects.iter().any(|(_, rect)| rect.contains(p)))
}

/// 清掉本帧滚轮输入，避免同一次滚动被内容区与翻页逻辑重复消费。
pub(crate) fn clear_wheel_events(ctx: &egui::Context) {
    ctx.input_mut(|i| {
        i.smooth_scroll_delta = Vec2::ZERO;
        i.events.retain(|e| !matches!(e, egui::Event::MouseWheel { .. }));
    });
}

/// 列表滚动目标行：下一行夹在上限，上一行 saturating 减。
pub(crate) fn scroll_target(first: usize, max: usize, next: bool) -> usize {
    if next { (first + 1).min(max) } else { first.saturating_sub(1) }
}

/// 连续满足条件时保持首次时间戳，条件中断即清空。
pub(crate) fn advance_since(active: bool, since: Option<f64>, now: f64) -> Option<f64> {
    match (active, since) {
        (true, Some(s)) => Some(s),
        (true, None) => Some(now),
        (false, _) => None,
    }
}

/// 各渲染档位与插件/canvas 请求共同决定本帧重绘间隔。
#[allow(clippy::too_many_arguments)]
pub(crate) fn repaint_interval(
    glass_tick: u8,
    deep_sleep: bool,
    transitioning: bool,
    ambient: bool,
    lyric_scrolling: bool,
    pet_visible: bool,
    pet_sleeping: bool,
    idle_fps: u8,
    interaction_interval: std::time::Duration,
    canvas_repaint: Option<std::time::Duration>,
    pinned_repaint: Option<std::time::Duration>,
) -> std::time::Duration {
    use std::time::Duration;
    let secs = match glass_tick {
        1 => 1.0 / 60.0,
        2 | 3 if deep_sleep => 1.0,
        2 => 1.0 / 30.0,
        3 => 1.0 / idle_fps.max(1) as f64,
        _ => if transitioning {
            interaction_interval.as_secs_f64()
        } else if ambient || lyric_scrolling {
            1.0 / 30.0
        } else if pet_visible {
            if pet_sleeping { 0.1 } else { 0.05 }
        } else {
            1.0
        },
    };
    Duration::from_secs_f64(secs)
        .min(canvas_repaint.unwrap_or(Duration::MAX))
        .min(pinned_repaint.unwrap_or(Duration::MAX))
}

/// 把拖拽放大、辅助线、通知/消息胶囊、提示框与贴边留白并入窗口区域。
pub(crate) fn extend_window_region(
    mut region: Rect,
    drag_lift: f32,
    drag_stretch: f32,
    panel: Rect,
    center_guide: Option<Rect>,
    messenger_rect: Option<Rect>,
    notice_shape: Option<Rect>,
    notice_details: Option<Rect>,
    pill: bool,
    side: bool,
    dock: model::Dock,
    win: Rect,
) -> Rect {
    if drag_lift.abs() > 0.005 || drag_stretch.abs() > 0.001 {
        region = region.union(panel.expand2(Vec2::new(18.0, 22.0)));
    }
    if let Some(r) = center_guide { region = region.union(r); }
    if let Some(r) = messenger_rect { region = region.union(r.expand(5.0)); }
    if let Some(r) = notice_shape { region = region.union(r.expand2(Vec2::new(12.0, 8.0))); }
    if let Some(r) = notice_details { region = region.union(r.expand(12.0)); }
    if pill && !side {
        if dock == model::Dock::Bottom {
            region.max.y = region.max.y.max(win.bottom());
        } else {
            region.min.y = region.min.y.min(win.top());
        }
    }
    region
}
