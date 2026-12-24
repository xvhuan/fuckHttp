use crate::{cpu_surface::Surface, BrowserSelectorApp};
use egui::{Context, TexturesDelta, ViewportCommand, ViewportId};
use egui_winit::{accesskit_winit::ActionRequestEvent, State};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{error::Error, io, time::Instant};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_LAYERED,
};
use winit::platform::windows::{IconExtWindows, WindowBuilderExtWindows};
use winit::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Icon, Window, WindowBuilder, WindowLevel},
};

enum Wake {
    Repaint(Instant, u64),
    Access(ActionRequestEvent),
}
impl From<ActionRequestEvent> for Wake {
    fn from(event: ActionRequestEvent) -> Self {
        Self::Access(event)
    }
}

struct View {
    ctx: Context,
    state: State,
    app: BrowserSelectorApp,
    surface: Surface,
    shown: bool,
}

impl View {
    fn draw(&mut self, window: &Window) -> io::Result<bool> {
        let mut pending = TexturesDelta::default();
        for pass in 0..2 {
            let mut input = self.state.take_egui_input(window);
            if let Some(info) = input.viewports.get_mut(&ViewportId::ROOT) {
                egui_winit::update_viewport_info(info, &self.ctx, window);
            }
            let output = self.ctx.run(input, |ctx| self.app.update(ctx));
            pending.append(output.textures_delta);
            self.state
                .handle_platform_output(window, output.platform_output);
            let scale = output.pixels_per_point;
            let before = window.inner_size();
            if let Some(viewport) = output.viewport_output.get(&ViewportId::ROOT) {
                for command in &viewport.commands {
                    match command {
                        ViewportCommand::Close => return Ok(false),
                        ViewportCommand::InnerSize(size) => {
                            let size = winit::dpi::PhysicalSize::new(
                                (size.x * scale).round() as u32,
                                (size.y * scale).round() as u32,
                            );
                            if before != size {
                                let _ = window.request_inner_size(size);
                            }
                        }
                        _ => {}
                    }
                }
            }
            let size = window.inner_size();
            if size != before && pass == 0 {
                continue;
            }
            if size.width == 0 || size.height == 0 {
                return Ok(true);
            }
            let meshes = self.ctx.tessellate(output.shapes, scale);
            self.surface
                .paint(size.width, size.height, scale, &meshes, &pending)?;
            if !self.shown {
                self.app.glass.show_first_frame(scale);
                self.shown = true;
            }
            break;
        }
        Ok(true)
    }
}

pub fn run(
    initial_height: f32,
    make_app: impl FnOnce(&Context, isize) -> BrowserSelectorApp,
) -> Result<(), Box<dyn Error>> {
    let events = EventLoopBuilder::<Wake>::with_user_event().build()?;
    let mut builder = WindowBuilder::new()
        .with_title("fuckHttp")
        .with_visible(false)
        .with_resizable(false)
        .with_decorations(false)
        .with_window_level(WindowLevel::AlwaysOnTop)
        .with_inner_size(LogicalSize::new(400., initial_height))
        .with_window_icon(Icon::from_resource(1, Some(PhysicalSize::new(32, 32))).ok())
        .with_taskbar_icon(Icon::from_resource(1, Some(PhysicalSize::new(64, 64))).ok());
    if let Some(monitor) = events.primary_monitor() {
        let origin = monitor.position();
        let size = monitor.size();
        let scale = monitor.scale_factor();
        builder = builder.with_position(PhysicalPosition::new(
            origin.x + (size.width as i32 - (400. * scale) as i32) / 2,
            origin.y + (size.height as i32 - (initial_height as f64 * scale) as i32) / 2,
        ));
    }
    let window = builder.build(&events)?;
    let RawWindowHandle::Win32(handle) = window.window_handle()?.as_raw() else {
        return Err("Expected a Windows window".into());
    };
    let hwnd = handle.hwnd.get();
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED as isize);
        if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_LAYERED as isize == 0 {
            return Err(io::Error::last_os_error().into());
        }
    }
    let ctx = Context::default();
    let proxy = events.create_proxy();
    ctx.set_request_repaint_callback(move |info| {
        if let Some(deadline) = Instant::now().checked_add(info.delay) {
            let _ = proxy.send_event(Wake::Repaint(deadline, info.current_frame_nr));
        }
    });
    let mut state = State::new(
        ctx.clone(),
        ViewportId::ROOT,
        &events,
        Some(window.scale_factor() as f32),
        None,
    );
    let access = ctx.clone();
    state.init_accesskit(&window, events.create_proxy(), move || {
        access.enable_accesskit();
        access.request_repaint();
        access.accesskit_placeholder_tree_update()
    });
    let surface = Surface::new(hwnd)?;
    let app = make_app(&ctx, hwnd);
    let mut view = View {
        ctx,
        state,
        app,
        surface,
        shown: false,
    };
    let mut due: Option<Instant> = None;
    let failure = std::cell::RefCell::new(None);
    events.run(|event, target| match event {
        Event::NewEvents(StartCause::Init)
        | Event::WindowEvent {
            event: WindowEvent::RedrawRequested,
            ..
        } => match view.draw(&window) {
            Ok(true) => {}
            Ok(false) => target.exit(),
            Err(err) => {
                failure.replace(Some(err));
                target.exit();
            }
        },
        Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } => target.exit(),
        Event::WindowEvent { event, .. } => {
            if view.state.on_window_event(&window, &event).repaint {
                window.request_redraw();
            }
        }
        Event::UserEvent(Wake::Access(action)) => {
            view.state.on_accesskit_action_request(action.request);
            window.request_redraw();
        }
        Event::UserEvent(Wake::Repaint(deadline, frame)) => {
            if frame.saturating_add(1) >= view.ctx.frame_nr() {
                due = Some(due.map_or(deadline, |old| old.min(deadline)));
            }
        }
        Event::AboutToWait => {
            if due.is_some_and(|deadline| deadline <= Instant::now()) {
                due = None;
                window.request_redraw();
            }
            target.set_control_flow(due.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
        }
        _ => {}
    })?;
    if let Some(err) = failure.into_inner() {
        return Err(err.into());
    }
    Ok(())
}
