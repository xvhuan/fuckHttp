use egui::{self, Rect, Ui};

pub const LIMIT: usize = 6;

pub fn show(ui: &mut Ui, id: &str, count: usize, row: f32, content: impl FnOnce(&mut Ui)) -> Rect {
    if count <= LIMIT {
        content(ui);
        ui.clip_rect()
    } else {
        let height = row * LIMIT as f32 + ui.spacing().item_spacing.y * (LIMIT - 1) as f32;
        ui.scope(|ui| {
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            ui.spacing_mut().scroll.bar_width = 6.;
            egui::ScrollArea::vertical()
                .id_source(id)
                .max_height(height)
                .min_scrolled_height(height)
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .show(ui, content)
                .inner_rect
        })
        .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2, Context, Event, RawInput, Sense};

    #[test]
    fn seventh_row_scrolls_into_the_same_six_row_viewport() {
        for row in [25., 40.] {
            let ctx = Context::default();
            let mut first = None;
            let mut last = None;
            for frame in 0..30 {
                let mut input = RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(400., 600.))),
                    time: Some(frame as f64 / 60.),
                    ..Default::default()
                };
                input.events.push(Event::PointerMoved(pos2(120., 90.)));
                if frame == 3 {
                    input.events.push(Event::Scroll(vec2(0., -550.)));
                }
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.;
                        let mut rows = Vec::new();
                        let clip = show(ui, "browsers", 9, row, |ui| {
                            for _ in 0..9 {
                                rows.push(
                                    ui.allocate_exact_size(vec2(280., row), Sense::click()).0,
                                );
                            }
                        });
                        assert!((clip.height() - (6. * row + 30.)).abs() < 0.1);
                        if frame == 1 {
                            first = Some((clip, rows.clone()));
                        }
                        if frame == 29 {
                            last = Some((clip, rows));
                        }
                    });
                });
            }
            let (before, rows) = first.unwrap();
            assert!(before.contains(rows[5].center()) && !before.intersects(rows[6]));
            let (after, rows) = last.unwrap();
            assert_eq!(before, after);
            assert!(!after.intersects(rows[0]) && after.contains(rows[8].center()));
        }
    }
}
