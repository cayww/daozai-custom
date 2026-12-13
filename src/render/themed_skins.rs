//! D3D11 定制皮肤的动态绘制：星雨（夜空星点）与深海（蓝色波纹）。
//! 这两款不依赖 HLSL 玻璃 pass，直接由 egui 在岛体形状内叠加绘制。
//! 所有动画只用传入的时间 `t`，无自身状态，展开/收起/停靠都能即时跟随。

use eframe::egui::{self, Color32, Pos2, Rect, Shape};

/// 星雨：在形状内撒一层固定分布的星点，按时间缓慢闪烁。
/// 星星位置由 `idx` 的确定性 hash 决定（不用随机源，避免逐帧抖动）。
pub fn star_rain(painter: &egui::Painter, rect: Rect, t: f64, scale: f32) {
    let w = rect.width();
    let h = rect.height();
    if w < 8.0 || h < 8.0 {
        return;
    }
    // 密度随面积走，但限制上限，收起态小胶囊也有几颗。
    let count = ((w * h) / 240.0).round().clamp(6.0, 90.0) as usize;
    for i in 0..count {
        let fx = fract((i as f32 + 1.0) * 0.61803398875);
        let fy = fract((i as f32 + 1.0) * 0.41421356237);
        let x = rect.min.x + fx * w;
        let y = rect.min.y + fy * h;
        // 每颗星独立相位与周期，慢闪（2~5 秒一圈）。
        let phase = fract((i as f32 + 1.0) * 0.7548776662) * std::f32::consts::TAU;
        let period = 2.0 + fract((i as f32 + 1.0) * 0.5698402909) * 3.0;
        let k = 0.5 + 0.5 * ((t as f32 / period * std::f32::consts::TAU + phase).sin());
        let size = (0.6 + 1.5 * fract((i as f32 + 1.0) * 0.1234567)) * scale;
        let alpha = (40.0 + 190.0 * k * k).round() as u8;
        let tint = if i % 7 == 0 {
            Color32::from_rgba_unmultiplied(180, 200, 255, alpha)
        } else {
            Color32::from_white_alpha(alpha)
        };
        painter.circle_filled(Pos2::new(x, y), size.max(0.4), tint);
        // 亮星加一圈柔光。
        if k > 0.85 {
            painter.circle_filled(Pos2::new(x, y), size * 2.4, Color32::from_white_alpha(12));
        }
    }
}

/// 深海：几层缓慢横向漂移的波纹高光（正弦带），营造水下光束感。
pub fn deep_sea(painter: &egui::Painter, rect: Rect, t: f64, scale: f32) {
    let w = rect.width();
    let h = rect.height();
    if w < 8.0 || h < 8.0 {
        return;
    }
    let layers = 3;
    for layer in 0..layers {
        let speed = 0.35 + layer as f32 * 0.12;
        let phase = t as f32 * speed + layer as f32 * 1.7;
        // 每条波纹是一条细的亮带，宽度随层变化。
        let band = (h / (layers as f32 + 1.0)) * (layer as f32 + 1.0);
        let y = rect.min.y + band + phase.sin() * (h * 0.12);
        let alpha = (18.0 + 26.0 * (0.5 + 0.5 * phase.cos())) .round().clamp(0.0, 48.0) as u8;
        let pts: Vec<Pos2> = (0..=12)
            .map(|i| {
                let x = rect.min.x + (i as f32 / 12.0) * w;
                let wave = (i as f32 * 0.55 + phase).sin() * (2.5 * scale);
                Pos2::new(x, y + wave)
            })
            .collect();
        painter.add(Shape::line(
            pts,
            egui::Stroke::new((1.0 + layer as f32 * 0.3) * scale, Color32::from_rgba_unmultiplied(120, 190, 240, alpha)),
        ));
    }
    // 顶部一层浅浅的水面光，和深处拉开层次。
    let top = Rect::from_min_max(
        rect.min,
        Pos2::new(rect.max.x, rect.min.y + (h * 0.35).max(4.0)),
    );
    painter.add(Shape::rect_filled(
        top,
        0.0,
        Color32::from_rgba_unmultiplied(90, 170, 235, 22),
    ));
}

#[inline]
fn fract(v: f32) -> f32 {
    v - v.floor()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_star_positions_are_bounded() {
        // 星点位置公式对任意 idx 都落在 [0,1)，保证始终画在形状内。
        for i in 0..100usize {
            let fx = fract((i as f32 + 1.0) * 0.61803398875);
            let fy = fract((i as f32 + 1.0) * 0.41421356237);
            assert!(fx >= 0.0 && fx < 1.0);
            assert!(fy >= 0.0 && fy < 1.0);
        }
    }
}
