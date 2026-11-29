use crate::{glass::Glass, material, preferences::Theme};
use egui::{self, vec2, Ui};

fn label(ui: &mut Ui, text: &str) {
    ui.allocate_ui_with_layout(
        vec2(88., 26.),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(88.);
            ui.label(text);
        },
    );
}

pub fn controls(ui: &mut Ui, glass: &mut Glass) -> bool {
    let mut commit = false;
    ui.horizontal(|ui| {
        label(ui, "主题");
        let width = (ui.available_width() - 2. * ui.spacing().item_spacing.x) / 3.;
        for (theme, name) in [
            (Theme::Light, "浅色"),
            (Theme::Dark, "深色"),
            (Theme::Frosted, "毛玻璃"),
        ] {
            if material::small(ui, name, vec2(width, 26.), glass.theme == theme).clicked()
                && glass.theme != theme
            {
                glass.theme = theme;
                commit = true;
            }
        }
    });
    if glass.theme == Theme::Frosted {
        ui.horizontal(|ui| {
            label(ui, "透明度");
            ui.spacing_mut().slider_width = ui.available_width() - 48.;
            let response =
                ui.add(egui::Slider::new(&mut glass.transparency, 0..=100).show_value(false));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("{}%", glass.transparency));
            });
            if response.changed() {
                ui.ctx().request_repaint();
            }
            commit |= response.drag_stopped() || (response.changed() && !response.dragged());
        });
    }
    if commit {
        ui.ctx().request_repaint();
    }
    commit
}
