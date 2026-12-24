use egui::{self, vec2, Color32, Context, FontId, Response, Sense, Stroke, Ui};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
};

pub struct Glass {
    presented: bool,
    ink: crate::ink::Ink,
    color: Color32,
    pub theme: crate::preferences::Theme,
    pub transparency: u8,
    native_blur: bool,
    plate: Option<crate::compositor::Backplate>,
    outline: crate::backdrop::WindowOutline,
    motion: bool,
}

pub enum Action { Copy, Settings, Close }

fn white(alpha: u8) -> Color32 {
    Color32::from_rgba_premultiplied(alpha, alpha, alpha, alpha)
}

pub fn toolbar(ui: &mut Ui, action: Action, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(28., 26.), Sense::click());
    let painter = ui.painter();
    crate::material::surface(painter, rect.shrink(1.1), 8., false, ui.visuals().text_color(),
        response.hovered() as u8 as f32, response.is_pointer_button_down_on() as u8 as f32, selected || response.has_focus());
    let center = rect.center();
    let pen = Stroke::new(1.55, ui.visuals().text_color());
    let line = |x1, y1, x2, y2| painter.line_segment(
        [center + vec2(x1, y1), center + vec2(x2, y2)], pen);
    let label = match action {
        Action::Close => {
            line(-4., -4., 4., 4.);
            line(4., -4., -4., 4.);
            "关闭"
        }
        Action::Copy => {
            painter.rect_stroke(egui::Rect::from_center_size(center + vec2(1.5, 1.5), vec2(8., 10.)), 1.8, pen);
            painter.add(egui::Shape::line(vec![center + vec2(-5.5, 3.), center + vec2(-5.5, -6.5), center + vec2(2., -6.5)], pen));
            "复制链接"
        }
        Action::Settings => {
            for (height, knob) in [(-3.5, -2.5), (3.5, 2.5)] {
                line(-6., height, knob - 2., height);
                line(knob + 2., height, 6., height);
                painter.circle_stroke(center + vec2(knob, height), 2., pen);
            }
            "设置"
        }
    };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, label));
    response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label)
}

impl Glass {
    pub fn new(ctx: &egui::Context, hwnd: isize, config: &crate::preferences::Config) -> Self {
        let outline = crate::backdrop::prepare(hwnd);
        let plate = crate::compositor::Backplate::new(outline.hwnd)
            .map_err(|err| eprintln!("Compositor: {err}"))
            .ok();
        let native_blur = plate.is_none() && crate::backdrop::apply_blur(outline.hwnd);
        let mut enabled = 1i32;
        unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut enabled as *mut i32).cast(),
                0,
            );
        }
        let mut style = (*ctx.style()).clone();
        style.visuals = egui::Visuals::light();
        style.visuals.override_text_color = Some(Color32::from_gray(18));
        style.visuals.widgets.noninteractive.bg_stroke =
            Stroke::new(0.8, Color32::from_black_alpha(48));
        for visual in [
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
        ] {
            visual.rounding = 8.0.into();
            visual.weak_bg_fill = Color32::TRANSPARENT;
            visual.bg_stroke = Stroke::new(0.8, Color32::from_black_alpha(56));
        }
        style.visuals.widgets.hovered.weak_bg_fill = Color32::from_black_alpha(10);
        style.visuals.widgets.active.weak_bg_fill = Color32::from_black_alpha(20);
        style.spacing.item_spacing = vec2(8., 6.);
        ctx.set_style(style);
        let seed = (config.theme == crate::preferences::Theme::Frosted && (plate.is_some() || native_blur))
            .then_some(config.transparency.min(100));
        let ink = crate::ink::Ink::new(outline.hwnd, ctx.clone(), seed);
        Self {
            presented: false,
            ink,
            color: crate::ink::DARK,
            theme: config.theme,
            transparency: config.transparency.min(100),
            outline,
            native_blur,
            plate,
            motion: enabled != 0,
        }
    }

    pub fn backdrop(&mut self, ctx: &Context) {
        use crate::preferences::Theme;
        let frosted = self.theme == Theme::Frosted;
        self.ink.enable(frosted && self.presented);
        let light = match self.theme {
            Theme::Light => false,
            Theme::Dark => true,
            Theme::Frosted => self.ink.light(),
        };
        let duration = if frosted && self.motion { 0.12 } else { 0. };
        let target = if light { 1. } else { 0. };
        let animated = ctx.animate_value_with_time(egui::Id::new("glass-ink"), target, duration);
        let progress = if duration > 0. { animated } else { target };
        let eased = progress * progress * (3. - 2. * progress);
        self.color = crate::ink::mix(crate::ink::DARK, crate::ink::LIGHT, eased);
        self.outline.sync(ctx.pixels_per_point());
        if let Some(plate) = &mut self.plate {
            plate.sync(ctx.pixels_per_point(), frosted);
        }
        let rect = ctx.screen_rect().shrink(0.5);
        let painter = ctx.layer_painter(egui::LayerId::background());
        let fill = match self.theme {
            Theme::Light => Color32::from_rgb(245,246,249),
            Theme::Dark => Color32::from_rgb(37,39,44),
            Theme::Frosted if self.plate.is_some() || self.native_blur => white(((100 - self.transparency) as f32 * 2.55).round() as u8),
            Theme::Frosted => Color32::from_rgb(240,242,245),
        };
        let outline = |inset| crate::contour::outline(rect.shrink(inset), crate::contour::EXTENT-inset, ctx.pixels_per_point());
        painter.add(egui::Shape::convex_polygon(outline(0.), fill, Stroke::new(1.05, Color32::from_black_alpha(75))));
        painter.add(egui::Shape::closed_line(outline(0.95), Stroke::new(0.75, white(138))));
    }

    pub fn show_first_frame(&mut self, scale: f32) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOW};
        if !self.plate.as_mut().is_some_and(|plate| plate.reveal()) {
            unsafe { ShowWindow(self.outline.hwnd, SW_SHOW); }
        }
        if let Some(plate) = &mut self.plate {
            plate.sync(scale, self.theme == crate::preferences::Theme::Frosted);
        }
        self.presented = true;
        self.ink.enable(self.theme == crate::preferences::Theme::Frosted);
    }

    pub fn adapt(&self, ui: &mut Ui) {
        let ink = self.color;
        ui.visuals_mut().override_text_color = Some(ink);
        ui.visuals_mut().widgets.noninteractive.bg_stroke.color =
            crate::ink::mix(Color32::from_black_alpha(42), white(56), crate::ink::lightness(ink));
    }

    pub fn link_status_color(&self, state: &crate::UrlExtractionState) -> Color32 {
        use crate::UrlExtractionState::*;
        let (dark, light) = match state {
            Pending | Loading => ([15, 77, 168], [124, 193, 255]),
            Success => ([0, 99, 58], [86, 231, 155]),
            Failed(_) => ([172, 32, 43], [255, 128, 133]),
        };
        crate::ink::mix(Color32::from_rgb(dark[0], dark[1], dark[2]),
            Color32::from_rgb(light[0], light[1], light[2]), crate::ink::lightness(self.color))
    }

    pub fn button(&self, ui: &mut Ui, name: &str, width: f32) -> Response {
        let (slot, response) = ui.allocate_exact_size(vec2(width, 40.), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, name));
        let time = if self.motion { 0.12 } else { 0. };
        let hover =
            ui.ctx()
                .animate_bool_with_time(response.id.with("hover"), response.hovered(), time);
        let press = ui.ctx().animate_bool_with_time(
            response.id.with("press"),
            response.is_pointer_button_down_on(),
            time * 0.5,
        );
        let rect = slot.shrink(press * 0.55);
        let ink = self.color;
        let radius = rect.height() * 0.5;
        crate::material::surface(ui.painter(), rect, radius, true, ink, hover, press, false);
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.5, ink),
            );
        }
        ui.painter().text(
            slot.center(),
            egui::Align2::CENTER_CENTER,
            name,
            FontId::new(16., egui::FontFamily::Name("semibold".into())),
            ink,
        );
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}
