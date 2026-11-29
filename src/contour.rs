use egui::{pos2, Pos2, Rect};

pub const EXTENT: f32 = 38.;

pub fn outline(rect: Rect, extent: f32, scale: f32) -> Vec<Pos2> {
    let radius = extent.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let steps = ((radius * scale * 0.55).ceil() as usize).clamp(8, 128);
    let mut points = Vec::with_capacity(4 * (steps + 1));
    for (corner, center) in [
        (0, pos2(rect.right() - radius, rect.bottom() - radius)),
        (1, pos2(rect.left() + radius, rect.bottom() - radius)),
        (2, pos2(rect.left() + radius, rect.top() + radius)),
        (3, pos2(rect.right() - radius, rect.top() + radius)),
    ] {
        for step in 0..=steps {
            let angle = (corner as f32 + step as f32 / steps as f32) * std::f32::consts::FRAC_PI_2;
            let (sin, cos) = angle.sin_cos();
            let distance = radius / (cos.powi(4) + sin.powi(4)).sqrt().sqrt();
            points.push(pos2(center.x + distance * cos, center.y + distance * sin));
        }
    }
    points
}
