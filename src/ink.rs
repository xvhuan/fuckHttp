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

fn sample(hwnd: isize, initial: Option<u8>, previous: bool) -> bool {
    let transmission = initial.unwrap_or(100) as f32 / 100.;
    unsafe {
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return previous;
        }
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        if width < 1 || height < 1 {
            return previous;
        }
        let screen = GetDC(0);
        if screen == 0 {
            return previous;
        }
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, 2, height);
        let (mut dark, mut bright) = (0, 0);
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
                    let row = height * (4 * band + 2 * column + 1) / 40;
                    let point = POINT { x: rect.left + width * offset / 400, y: rect.top + row };
                    if initial.is_none() && WindowFromPoint(point) != hwnd {
                        continue;
                    }
                    let rgb = GetPixel(memory, column, row);
                    if rgb != u32::MAX {
                        let level = luminance(rgb, transmission);
                        dark += usize::from(level < 0.175);
                        bright += usize::from(level > 0.19);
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
        consensus(dark, bright, 20, previous)
    }
}

pub struct Ink {
    light_ink: Arc<AtomicBool>,
    active: Arc<AtomicBool>,
    wake: Sender<()>,
}

impl Ink {
    pub fn new(hwnd: isize, ctx: Context, seed_transparency: Option<u8>) -> Self {
        let light_ink = Arc::new(AtomicBool::new(
            seed_transparency.is_some() && sample(hwnd, seed_transparency, false),
        ));
        let state = light_ink.clone();
        let active = Arc::new(AtomicBool::new(false));
        let sampling = active.clone();
        let (wake, events) = mpsc::channel();
        std::thread::spawn(move || loop {
            if !sampling.load(Ordering::Relaxed) {
                if events.recv().is_err() {
                    break;
                }
                continue;
            }
            unsafe {
                if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
                    let previous = state.load(Ordering::Relaxed);
                    let next = sample(hwnd, None, previous);
                    if next != previous {
                        state.store(next, Ordering::Relaxed);
                        ctx.request_repaint();
                    }
                }
            }
            if let Err(mpsc::RecvTimeoutError::Disconnected) =
                events.recv_timeout(Duration::from_millis(32))
            {
                break;
            }
        });
        Self {
            light_ink,
            active,
            wake,
        }
    }

    pub fn enable(&self, enabled: bool) {
        if !self.active.swap(enabled, Ordering::Relaxed) && enabled {
            let _ = self.wake.send(());
        }
    }

    pub fn light(&self) -> bool {
        self.light_ink.load(Ordering::Relaxed)
    }
}

pub fn mix(from: Color32, to: Color32, amount: f32) -> Color32 {
    let channel = |start: u8, end: u8| egui::lerp(start as f32..=end as f32, amount).round() as u8;
    Color32::from_rgba_premultiplied(
        channel(from.r(), to.r()), channel(from.g(), to.g()),
        channel(from.b(), to.b()), channel(from.a(), to.a()),
    )
}

pub fn lightness(color: Color32) -> f32 {
    egui::remap_clamp(color.r() as f32, DARK.r() as f32..=255., 0.0..=1.0)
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
