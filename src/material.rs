use egui::{self, pos2, vec2, Color32, Mesh, Painter, Pos2, Rect, Stroke, Vec2};

fn tint(level: f32, alpha: f32) -> Color32 {
    let alpha = alpha.clamp(0., 255.) as u8;
    let rgb = (level * alpha as f32) as u8;
    Color32::from_rgba_premultiplied(rgb, rgb, rgb, alpha)
}

fn rim(rect: Rect, radius: f32) -> Vec<(Pos2, Vec2)> {
    let mut points = Vec::with_capacity(80);
    let corners = [
        rect.right_bottom() - vec2(radius, radius),
        rect.left_bottom() + vec2(radius, -radius),
        rect.left_top() + vec2(radius, radius),
        rect.right_top() + vec2(-radius, radius),
    ];
    for (index, center) in corners.iter().enumerate() {
        for step in 0..=12 {
            let normal =
                Vec2::angled((index as f32 + step as f32 / 12.) * std::f32::consts::FRAC_PI_2);
            points.push((*center + normal * radius, normal));
        }
        let normal = points.last().unwrap().1;
        for step in 1..6 {
            let position = center.lerp(corners[(index + 1) % 4], step as f32 / 6.);
            points.push((position + normal * radius, normal));
        }
    }
    points
}

fn band(
    mesh: &mut Mesh,
    points: &[(Pos2, Vec2)],
    distances: &[f32],
    mut vertex: impl FnMut(Pos2, Vec2, usize) -> (Vec2, Color32),
) {
    let base = mesh.vertices.len() as u32;
    let stride = points.len() as u32;
    for (layer, distance) in distances.iter().enumerate() {
        for (index, &(position, normal)) in points.iter().enumerate() {
            let (offset, color) = vertex(position, normal, layer);
            mesh.colored_vertex(position + normal * *distance + offset, color);
            if layer > 0 {
                let outer = base + (layer as u32 - 1) * stride;
                let start = outer + index as u32;
                let end = outer + (index as u32 + 1) % stride;
                mesh.add_triangle(start, end, start + stride);
                mesh.add_triangle(end, end + stride, start + stride);
            }
        }
    }
}

pub fn surface(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    large: bool,
    light_ink: bool,
    hover: f32,
    press: f32,
    selected: bool,
) {
    let points = rim(rect, radius);
    let depth = if large { 1. } else { 0.62 };
    let mut shadow = Mesh::default();
    band(
        &mut shadow,
        &points,
        &[7.5 * depth, 4. * depth, 1.7 * depth, 0., -2. * depth],
        |_, _, layer| {
            let alpha = [0., 7., 20., 34., 12.][layer] * (1. - 0.35 * press);
            (vec2(0., depth * (1.8 - press)), tint(0., alpha))
        },
    );
    painter.add(egui::Shape::mesh(shadow));
    let fill = if light_ink {
        tint(0., 13. + 9. * press + if selected { 24. } else { 0. })
    } else {
        tint(1., 17. + hover * 14. + if selected { 65. } else { 0. })
    };
    painter.rect_filled(rect, radius, fill);
    let mut optics = Mesh::default();
    let depth = depth * (1.0 - 0.2 * press);
    band(
        &mut optics,
        &points,
        &[0.8, 0., -0.7, -1.65 * depth, -3.5 * depth, -6.8 * depth],
        |position, normal, layer| {
            let glint = normal.dot(vec2(-0.48, -0.88)).max(0.);
            let return_light = normal.dot(vec2(0.54, 0.84)).max(0.);
            let along = (position.x - rect.left()) / rect.width();
            let highlight = glint * (1. - along * 0.50) + return_light * (0.3 + along * 0.65);
            let color = match layer {
                1 => tint(0., if light_ink { 37. } else { 54. }),
                2 => tint(1., 58. + 171. * highlight + hover * 12.),
                3 => tint(1., 12. + 114. * highlight * highlight),
                4 => {
                    if glint > 0.3 {
                        tint(0., 5. + 12. * glint)
                    } else {
                        tint(1., return_light * 29.)
                    }
                }
                _ => Color32::TRANSPARENT,
            };
            (Vec2::ZERO, color)
        },
    );
    painter.add(egui::Shape::mesh(optics));
    if selected {
        painter.rect_stroke(
            rect.shrink(0.45),
            radius,
            Stroke::new(
                1.3,
                if light_ink {
                    tint(1., 174.)
                } else {
                    tint(0., 130.)
                },
            ),
        );
    }
}

pub fn small(ui: &mut egui::Ui, label: &str, size: Vec2, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let ink = ui.visuals().text_color();
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, selected, label));
    surface(
        ui.painter(),
        rect.shrink(0.75),
        8.,
        false,
        ink == Color32::WHITE,
        response.hovered() as u8 as f32,
        response.is_pointer_button_down_on() as u8 as f32,
        selected || response.has_focus(),
    );
    ui.painter().text(
        pos2(rect.center().x, rect.center().y),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(14.),
        ink,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
