
use windows::{
    core::{ComInterface, Result},
    Foundation::Numerics::{Vector2, Vector3},
    System::{DispatcherQueue, DispatcherQueueController},
    Win32::{
        Foundation::HWND,
        System::WinRT::{
            Composition::ICompositorDesktopInterop, CreateDispatcherQueueController,
            DispatcherQueueOptions, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        },
    },
    UI::Composition::{
        CompositionPath, CompositionPathGeometry, CompositionVisualSurface,
        Core::CompositorController, Desktop::DesktopWindowTarget, DropShadow, ShapeVisual, SpriteVisual,
    },
};
use windows_sys::Win32::{Foundation::RECT, Graphics::Dwm::*, UI::WindowsAndMessaging::*};
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::System::WinRT::Graphics::Direct2D::{IGeometrySource2DInterop, IGeometrySource2DInterop_Impl};

#[windows::core::implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Source(ID2D1Geometry);
impl IGeometrySource2D_Impl for Source {}
impl IGeometrySource2DInterop_Impl for Source {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> { Ok(self.0.clone()) }
    fn TryGetGeometryUsingFactory(&self, factory: Option<&ID2D1Factory>) -> Result<ID2D1Geometry> {
        if factory == unsafe { self.0.GetFactory().ok() }.as_ref() { self.GetGeometry() }
        else { Err(windows::Win32::Foundation::E_NOTIMPL.into()) }
    }
}

fn window_path(factory: &ID2D1Factory, width: f32, height: f32, extent: f32) -> Result<CompositionPath> {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width,height));
    let points = crate::contour::outline(bounds, extent, 1.);
    unsafe {
        let geometry = factory.CreatePathGeometry()?;
        let sink = geometry.Open()?;
        let point = |pos: &egui::Pos2| D2D_POINT_2F { x: pos.x, y: pos.y };
        sink.BeginFigure(point(&points[0]), D2D1_FIGURE_BEGIN_FILLED);
        for pos in &points[1..] { sink.AddLine(point(pos)); }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        let source: IGeometrySource2D = Source(geometry.cast()?).into();
        CompositionPath::Create(&source)
    }
}

struct Plate(isize);
impl Drop for Plate {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}

pub struct Backplate {
    visual: SpriteVisual,
    clip: CompositionPathGeometry,
    shadow: DropShadow,
    caster: SpriteVisual,
    matte: ShapeVisual,
    silhouette: CompositionVisualSurface,
    factory: ID2D1Factory,
    _target: DesktopWindowTarget,
    controller: CompositorController,
    _queue: Option<DispatcherQueueController>,
    plate: Plate,
    popup: isize,
    layout: (i32, i32, i32, i32, i32, bool, bool),
}

impl Backplate {
    pub fn new(popup: isize) -> Result<Self> {
        unsafe {
            let queue = if DispatcherQueue::GetForCurrentThread().is_ok() {
                None
            } else {
                Some(CreateDispatcherQueueController(DispatcherQueueOptions {
                    dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
                    threadType: DQTYPE_THREAD_CURRENT,
                    apartmentType: DQTAT_COM_STA,
                })?)
            };
            let controller = CompositorController::new()?;
            let compositor = controller.Compositor()?;
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST,
                windows_sys::core::w!("STATIC"),
                std::ptr::null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                0,
                0,
                0,
                std::ptr::null(),
            );
            if hwnd == 0 {
                return Err(windows::core::Error::from_win32());
            }
            let plate = Plate(hwnd);
            crate::backdrop::disable_window_transition(hwnd);
            let enable = 1i32;
            windows::core::HRESULT(DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_HOSTBACKDROPBRUSH as u32,
                (&enable as *const i32).cast(),
                4,
            ))
            .ok()?;
            let interop: ICompositorDesktopInterop = compositor.cast()?;
            let target = interop.CreateDesktopWindowTarget(HWND(hwnd), false)?;
            let visual = compositor.CreateSpriteVisual()?;
            let brush = compositor.CreateHostBackdropBrush()?;
            visual.SetBrush(&brush)?;
            let factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None)?;
            let clip = compositor.CreatePathGeometryWithPath(&window_path(&factory, 1., 1., 0.4)?)?;
            visual.SetClip(&compositor.CreateGeometricClipWithGeometry(&clip)?)?;
            let root = compositor.CreateContainerVisual()?;
            let caster = compositor.CreateSpriteVisual()?;
            let matte = compositor.CreateShapeVisual()?;
            let shape = compositor.CreateSpriteShapeWithGeometry(&clip)?;
            shape.SetFillBrush(&compositor.CreateColorBrushWithColor(windows::UI::Color { A: 255, R: 255, G: 255, B: 255 })?)?;
            matte.Shapes()?.Append(&shape)?;
            let silhouette = compositor.CreateVisualSurface()?;
            silhouette.SetSourceVisual(&matte)?;
            let shadow = compositor.CreateDropShadow()?;
            shadow.SetMask(&compositor.CreateSurfaceBrushWithSurface(&silhouette)?)?;
            shadow.SetColor(windows::UI::Color { A: 255, R: 15, G: 19, B: 27 })?;
            shadow.SetOpacity(0.38)?;
            caster.SetShadow(&shadow)?;
            root.Children()?.InsertAtTop(&caster)?;
            root.Children()?.InsertAtTop(&visual)?;
            target.SetRoot(&root)?;
            Ok(Self {
                visual,
                clip,
                shadow,
                caster,
                matte,
                silhouette,
                factory,
                _target: target,
                controller,
                _queue: queue,
                plate,
                popup,
                layout: Default::default(),
            })
        }
    }
    pub fn reveal(&mut self) -> bool {
        unsafe {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
            let batch = BeginDeferWindowPos(2);
            if batch == 0 { return false; }
            let batch = DeferWindowPos(batch, self.popup, HWND_TOPMOST, 0,0,0,0, flags);
            if batch == 0 { return false; }
            let batch = DeferWindowPos(batch, self.plate.0, self.popup, 0,0,0,0, flags | SWP_NOACTIVATE);
            if batch == 0 || EndDeferWindowPos(batch) == 0 { return false; }
            self.layout.5 = true;
            true
        }
    }

    pub fn sync(&mut self, scale: f32, frosted: bool) {
        unsafe {
            let mut bounds: RECT = std::mem::zeroed();
            if GetWindowRect(self.popup, &mut bounds) == 0 {
                return;
            }
            let (w, h) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
            let visible = IsWindowVisible(self.popup) != 0 && IsIconic(self.popup) == 0;
            let radius = (crate::contour::EXTENT * scale).round() as i32;
            let padding = (56. * scale).ceil() as i32;
            let layout = (bounds.left, bounds.top, w, h, radius, visible, frosted);
            if self.layout == layout {
                return;
            }
            let size = Vector2 {
                X: w as f32,
                Y: h as f32,
            };
            let configure = || -> Result<()> {
                if self.layout.2 != w || self.layout.3 != h || self.layout.4 != radius {
                    let offset = Vector3 { X: padding as f32, Y: padding as f32, Z: 0. };
                    self.visual.SetOffset(offset)?;
                    self.caster.SetOffset(offset)?;
                    self.visual.SetSize(size)?;
                    self.caster.SetSize(size)?;
                    self.matte.SetSize(size)?;
                    self.silhouette.SetSourceSize(size)?;
                    self.shadow.SetOffset(Vector3 { X: 0., Y: 7. * scale, Z: 0. })?;
                    self.shadow.SetBlurRadius(20. * scale)?;
                    self.clip.SetPath(&window_path(&self.factory, size.X, size.Y, radius as f32)?)?;
                }
                self.visual.SetIsVisible(frosted)?;
                self.controller.Commit()
            };
            if let Err(err) = configure() {
                eprintln!("Composition backplate: {err}");
                return;
            }
            if SetWindowPos(
                self.plate.0,
                self.popup,
                bounds.left - padding,
                bounds.top - padding,
                w + 2 * padding,
                h + 2 * padding,
                SWP_NOACTIVATE
                    | if visible {
                        SWP_SHOWWINDOW
                    } else {
                        SWP_HIDEWINDOW
                    },
            ) != 0
            {
                self.layout = layout;
            }
        }
    }
}
