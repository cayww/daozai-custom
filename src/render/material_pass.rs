//! 外观材质 pass 的 egui `PaintCallback` 标记（P0 原型）。
//!
//! 外圈叠加 / 收起态覆盖型材质（多彩描边、透明标等）叠在 egui 自绘岛体的皮肤
//! （经典/奶油/深海/星雨/悬浮云/毛玻璃）上时，材质必须落在「岛体底色之后、内容之前」。
//! 宿主在 `paint_body` 之后插入这个标记形状；egui 保持形状顺序，运行时把 tessellation
//! 前的形状流在标记处切成两段，中间执行材质 pass，从而无需改 egui 渲染器本体即可
//! 获得正确的层序。
use std::any::Any;
use std::sync::Arc;

/// `PaintCallback.callback` 的负载类型，仅作标记；真实绘制由运行时的材质 pass 完成。
#[derive(Debug, Clone, Copy, Default)]
pub struct MaterialPass;

/// 构造一个标记形状：插在岛体底色之后、内容之前。
pub fn callback(rect: egui::Rect) -> egui::PaintCallback {
    egui::PaintCallback {
        rect,
        callback: Arc::new(MaterialPass),
    }
}

/// 判断回调负载是否是本宿主的材质 pass 标记。
pub fn is_material_pass(callback: &Arc<dyn Any + Send + Sync>) -> bool {
    callback.downcast_ref::<MaterialPass>().is_some()
}

/// 判断形状是否是材质 pass 标记（供形状流切分与测试使用）。
pub fn is_marker_shape(shape: &egui::Shape) -> bool {
    match shape {
        egui::Shape::Callback(cb) => is_material_pass(&cb.callback),
        _ => false,
    }
}

/// 在形状流中找到材质 pass 标记并切开：返回标记**之后**的形状，`shapes` 留下
/// 「底色及之前」（并去掉标记本身）。没有标记返回 `None`。
pub fn take_split(shapes: &mut Vec<egui::epaint::ClippedShape>) -> Option<Vec<egui::epaint::ClippedShape>> {
    let idx = shapes.iter().position(|s| is_marker_shape(&s.shape))?;
    let after = shapes.split_off(idx + 1);
    shapes.pop(); // 移除标记形状本身，Renderer 不认识它
    Some(after)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// egui 必须按形状顺序输出 callback：矩形 → Callback → 矩形，宿主才能在中间切分。
    #[test]
    fn paint_callback_stays_between_body_and_content_in_shape_order() {
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(100.0))),
            ..Default::default()
        };
        let out = ctx.run_ui(raw, |ui| {
            let p = ui.painter();
            p.rect_filled(egui::Rect::from_min_size(egui::Pos2::new(10.0, 10.0), egui::Vec2::new(40.0, 20.0)), 4.0, egui::Color32::BLACK);
            p.add(callback(ui.max_rect()));
            p.rect_filled(egui::Rect::from_min_size(egui::Pos2::new(20.0, 14.0), egui::Vec2::new(10.0, 4.0)), 1.0, egui::Color32::WHITE);
        });
        let marker = out.shapes.iter().position(|s| is_marker_shape(&s.shape))
            .expect("形状流里必须有材质 pass 标记");
        assert!(marker > 0 && marker + 1 < out.shapes.len(), "标记必须在底色与内容之间：{marker}/{}", out.shapes.len());
        // Tessellate 也要保持顺序：中间是 Callback 图元。
        let prims = ctx.tessellate(out.shapes, 1.0);
        let pos = prims.iter().position(|p| matches!(p.primitive, egui::epaint::Primitive::Callback(_)))
            .expect("tessellation 后应保留 Callback 图元");
        assert!(pos > 0 && pos + 1 < prims.len(), "Callback 图元应在中间：{pos}/{}", prims.len());
    }

    /// 宿主切分：标记之前的留给第一段（底色），之后的是内容；标记本身被移除。
    #[test]
    fn take_split_removes_marker_and_keeps_order() {
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(100.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            let p = ui.painter();
            p.rect_filled(egui::Rect::from_min_size(egui::Pos2::new(10.0, 10.0), egui::Vec2::new(40.0, 20.0)), 4.0, egui::Color32::BLACK);
            p.add(callback(ui.max_rect()));
            p.rect_filled(egui::Rect::from_min_size(egui::Pos2::new(20.0, 14.0), egui::Vec2::new(10.0, 4.0)), 1.0, egui::Color32::WHITE);
        });
        let before_count = out.shapes.len();
        let after = take_split(&mut out.shapes).expect("应能切出标记之后的形状");
        assert_eq!(after.len() + out.shapes.len(), before_count - 1, "标记本身必须被移除");
        assert!(out.shapes.iter().all(|s| !is_marker_shape(&s.shape)));
        assert!(after.iter().all(|s| !is_marker_shape(&s.shape)));
        assert!(out.shapes.len() >= 1 && after.len() >= 1, "底色段与内容段都不能空");
        assert!(take_split(&mut out.shapes).is_none(), "没有标记时应返回 None");
    }
}
