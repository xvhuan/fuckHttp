use egui::{Color32, Context};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
        Arc,
    },
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetPixel, ReleaseDC, SelectObject, CAPTUREBLT, SRCCOPY,
    },
    UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsWindowVisible, WindowFromPoint},
};

pub const DARK: Color32 = Color32::from_rgb(13, 18, 22);
pub const LIGHT: Color32 = Color32::WHITE;

fn consensus(dark: usize, bright: usize, total: usize, current: bool) -> bool {
    if dark * 5 > total * 4 {
        true
    } else if bright * 5 > total * 4 {
        false
    } else {
        current
    }
}

fn luminance(rgb: u32, transmission: f32) -> f32 {
    let linear = |channel: u32| {
        let value = (1. - transmission) + transmission * channel as f32 / 255.;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb & 255)
        + 0.7152 * linear((rgb >> 8) & 255)
        + 0.0722 * linear((rgb >> 16) & 255)
}

fn initial_light_ink(hwnd: isize, transparency: u8) -> bool {
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return false;
        }
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        if width < 1 || height < 1 {
            return false;
        }
        let screen = GetDC(0);
        if screen == 0 {
            return false;
        }
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, 2, height);
        let mut dark = 0;
        if memory != 0 && bitmap != 0 {
            let saved = SelectObject(memory, bitmap);
            for (column, offset) in [(0, 10), (1, 390)] {
                if BitBlt(
                    memory,
                    column,
                    0,
                    1,
                    height,
                    screen,
                    rect.left + width * offset / 400,
                    rect.top,
                    SRCCOPY | CAPTUREBLT,
                ) == 0
                {
                    continue;
                }
                for band in 0..10 {
                    let rgb = GetPixel(memory, column, height * (4 * band + 2 * column + 1) / 40);
                    if rgb != u32::MAX && luminance(rgb, transparency as f32 / 100.) < 0.175 {
                        dark += 1;
                    }
                }
            }
            SelectObject(memory, saved);
        }
        if bitmap != 0 {
            DeleteObject(bitmap);
        }
        if memory != 0 {
            DeleteDC(memory);
        }
        ReleaseDC(0, screen);
        consensus(dark, 0, 20, false)
    }
}

pub struct Ink {
    light_ink: Arc<AtomicBool>,
    active: Arc<AtomicBool>,
    _stop: Sender<()>,
}

impl Ink {
    pub fn new(hwnd: isize, ctx: Context, seed_transparency: Option<u8>) -> Self {
        let light_ink = Arc::new(AtomicBool::new(
            seed_transparency.is_some_and(|value| initial_light_ink(hwnd, value)),
        ));
        let state = light_ink.clone();
        let active = Arc::new(AtomicBool::new(false));
        let sampling = active.clone();
        let (stop, wake) = mpsc::channel();
        std::thread::spawn(move || loop {
            unsafe {
                let mut rect: RECT = std::mem::zeroed();
                if sampling.load(Ordering::Relaxed)
                    && IsWindowVisible(hwnd) != 0
                    && IsIconic(hwnd) == 0
                    && GetWindowRect(hwnd, &mut rect) != 0
                {
                    let previous = state.load(Ordering::Relaxed);
                    let (mut dark, mut bright) = (0, 0);
                    let dc = GetDC(0);
                    if dc != 0 {
                        for index in 0..20 {
                            let offset = if index % 2 == 0 { 10 } else { 390 };
                            let x = rect.left + (rect.right - rect.left) * offset / 400;
                            let y = rect.top + (rect.bottom - rect.top) * (2 * index + 1) / 40;
                            if WindowFromPoint(POINT { x, y }) != hwnd {
                                continue;
                            }
                            let rgb = GetPixel(dc, x, y);
                            if rgb == u32::MAX {
                                continue;
                            }
                            let luminance = luminance(rgb, 1.);
                            if luminance < 0.175 {
                                dark += 1;
                            }
                            if luminance > 0.19 {
                                bright += 1;
                            }
                        }
                        ReleaseDC(0, dc);
                    }
                    let next = consensus(dark, bright, 20, previous);
                    if next != previous {
                        state.store(next, Ordering::Relaxed);
                        ctx.request_repaint();
                    }
                }
            }
            if !matches!(
                wake.recv_timeout(Duration::from_millis(180)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                break;
            }
        });
        Self {
            light_ink,
            active,
            _stop: stop,
        }
    }

    pub fn enable(&self, enabled: bool) {
        self.active.store(enabled, Ordering::Relaxed);
    }

    pub fn color(&self) -> Color32 {
        if self.light_ink.load(Ordering::Relaxed) {
            LIGHT
        } else {
            DARK
        }
    }
}

#[cfg(test)]
mod tests {
    use super::consensus;
    #[test]
    fn strict_global_threshold_keeps_previous_color_on_mixed_or_obscured_windows() {
        assert!(!consensus(16, 4, 20, false));
        assert!(consensus(4, 16, 20, true));
        assert!(consensus(17, 3, 20, false));
        assert!(!consensus(3, 17, 20, true));
        assert!(!consensus(8, 0, 20, false));
    }
}
