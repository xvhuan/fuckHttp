use std::ffi::c_void;
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::{Dwm::*, Gdi::*},
    UI::WindowsAndMessaging::{GetWindowRect, IsWindowVisible},
};

#[repr(C)]
struct AccentPolicy {
    state: i32,
    flags: u32,
    tint: u32,
    animation: u32,
}
#[repr(C)]
struct CompositionData {
    attribute: i32,
    data: *const c_void,
    bytes: usize,
}
#[link(name = "user32")]
extern "system" {
    fn SetWindowCompositionAttribute(hwnd: isize, data: *const CompositionData) -> i32;
}

#[derive(Default)]
pub struct WindowOutline {
    pub hwnd: isize,
    applied: (i32, i32, i32),
    visible: bool,
}

impl WindowOutline {
    pub fn sync(&mut self, pixels_per_point: f32) {
        if self.hwnd == 0 {
            return;
        }
        unsafe {
            let mut rect: RECT = std::mem::zeroed();
            if GetWindowRect(self.hwnd, &mut rect) == 0 {
                return;
            }
            let size = (
                rect.right - rect.left,
                rect.bottom - rect.top,
                (crate::contour::EXTENT * pixels_per_point).round() as i32,
            );
            let visible = IsWindowVisible(self.hwnd) != 0;
            if (size == self.applied && visible == self.visible) || size.0 <= 0 || size.1 <= 0 {
                return;
            }
            let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(size.0 as f32, size.1 as f32));
            let points: Vec<POINT> = crate::contour::outline(bounds.expand(1.5), size.2 as f32, 1.).iter()
                .map(|point| POINT { x: point.x.round() as i32, y: point.y.round() as i32 }).collect();
            let region = CreatePolygonRgn(points.as_ptr(), points.len() as i32, WINDING);
            if region == 0 {
                return;
            }
            if SetWindowRgn(self.hwnd, region, 1) != 0 {
                self.applied = size;
                self.visible = visible;
            } else {
                DeleteObject(region);
            }
        }
    }
}

pub fn prepare(hwnd: isize) -> WindowOutline {
    disable_window_transition(hwnd);
    WindowOutline { hwnd, ..Default::default() }
}

pub fn disable_window_transition(hwnd: isize) {
    let enabled = 1i32;
    unsafe { DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED as u32, (&enabled as *const i32).cast(), 4); }
}

pub fn apply_blur(hwnd: isize) -> bool {
    let accent = AccentPolicy {
        state: 3,
        flags: 0,
        tint: 0,
        animation: 0,
    };
    let data = CompositionData {
        attribute: 19,
        data: (&accent as *const AccentPolicy).cast(),
        bytes: std::mem::size_of_val(&accent),
    };
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            (&DWMSBT_NONE as *const i32).cast(),
            4,
        );
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&DWMWCP_DONOTROUND as *const i32).cast(),
            4,
        );
        SetWindowCompositionAttribute(hwnd, &data) != 0
    }
}
