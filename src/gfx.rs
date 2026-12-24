//! Direct2D drawing on DirectComposition surfaces. Uses the CPU rasteriser (WARP) on purpose:
//! windows are small, and it keeps the graphics driver out of the process and a laptop GPU asleep.
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::{Rc, Weak},
};
use windows::Win32::{
    Foundation::*,
    Graphics::{
        Direct2D::{Common::*, *},
        Direct3D::*,
        Direct3D11::*,
        DirectComposition::*,
        DirectWrite::*,
        Dxgi::{Common::*, *},
    },
};
use windows::core::*;
use windows_numerics::Vector2;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rgba(pub f32, pub f32, pub f32, pub f32);

impl Rgba {
    pub fn hex(v: u32) -> Self {
        Rgba(
            ((v >> 16) & 255) as f32 / 255.0,
            ((v >> 8) & 255) as f32 / 255.0,
            (v & 255) as f32 / 255.0,
            1.0,
        )
    }
    pub fn to_hex(self) -> u32 {
        let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        (b(self.0) << 16) | (b(self.1) << 8) | b(self.2)
    }
    pub fn alpha(self, a: f32) -> Self {
        Rgba(self.0, self.1, self.2, a)
    }
    pub fn fade(self, k: f32) -> Self {
        Rgba(self.0, self.1, self.2, self.3 * k)
    }
    pub fn mix(self, o: Rgba, t: f32) -> Self {
        let l = |a: f32, b: f32| a + (b - a) * t;
        Rgba(
            l(self.0, o.0),
            l(self.1, o.1),
            l(self.2, o.2),
            l(self.3, o.3),
        )
    }
    pub fn luma(self) -> f32 {
        let f = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(self.0) + 0.7152 * f(self.1) + 0.0722 * f(self.2)
    }
    /// WCAG contrast ratio.
    pub fn contrast(self, o: Rgba) -> f32 {
        let (a, b) = (self.luma(), o.luma());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    /// Move towards `to` until this colour is readable on `bg`.
    pub fn until_contrast(self, bg: Rgba, to: Rgba, min: f32) -> Rgba {
        (0..=20)
            .map(|i| self.mix(to, i as f32 / 20.0))
            .find(|c| c.contrast(bg) >= min)
            .unwrap_or(to)
    }
    fn d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: self.0,
            g: self.1,
            b: self.2,
            a: self.3,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub const fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}
impl R {
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub fn has(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn inset(self, d: f32) -> R {
        r(
            self.x + d,
            self.y + d,
            (self.w - 2.0 * d).max(0.0),
            (self.h - 2.0 * d).max(0.0),
        )
    }
    pub fn mid(self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    fn d2d(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.right(),
            bottom: self.bottom(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Text style.
#[derive(Clone, Copy, PartialEq)]
pub struct Ts {
    pub size: f32,
    pub weight: i32,
    pub align: Align,
    pub wrap: bool,
    pub icon: bool,
    pub top: bool,
}
pub const fn ts(size: f32, weight: i32) -> Ts {
    Ts {
        size,
        weight,
        align: Align::Left,
        wrap: false,
        icon: false,
        top: false,
    }
}
impl Ts {
    pub const fn center(mut self) -> Ts {
        self.align = Align::Center;
        self
    }
    pub const fn right(mut self) -> Ts {
        self.align = Align::Right;
        self
    }
    pub const fn wrap(mut self) -> Ts {
        self.wrap = true;
        self.top = true;
        self
    }
}
pub const CAPTION: Ts = ts(12.0, 400);
pub const BODY: Ts = ts(14.0, 400);
pub const STRONG: Ts = ts(14.0, 600);
pub const TITLE: Ts = ts(16.0, 600);

pub struct Gfx {
    dxgi: IDXGIDevice,
    d2d: ID2D1Device,
    dwrite: IDWriteFactory,
    fonts: RefCell<HashMap<(u32, i32, bool), IDWriteTextFormat>>,
    ui_font: PCWSTR,
    icon_font: PCWSTR,
}

thread_local!(static GFX: RefCell<Weak<Gfx>> = const { RefCell::new(Weak::new()) });

impl Gfx {
    /// Shared while any window is open; everything is freed when the last one closes.
    pub fn get() -> Result<Rc<Gfx>> {
        if let Some(g) = GFX.with(|g| g.borrow().upgrade()) {
            return Ok(g);
        }
        unsafe {
            let mut dev = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                None,
            )?;
            let dxgi: IDXGIDevice = dev.ok_or(E_FAIL)?.cast()?;
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = factory.CreateDevice(&dxgi)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut coll = None;
            dwrite.GetSystemFontCollection(&mut coll, false)?;
            let coll = coll.ok_or(E_FAIL)?;
            let pick = |a: PCWSTR, b: PCWSTR| {
                let (mut i, mut ok) = (0, BOOL(0));
                if coll.FindFamilyName(a, &mut i, &mut ok).is_ok() && ok.as_bool() {
                    a
                } else {
                    b
                }
            };
            let g = Rc::new(Gfx {
                ui_font: pick(w!("Segoe UI Variable Text"), w!("Segoe UI")),
                icon_font: pick(w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets")),
                dxgi,
                d2d,
                dwrite,
                fonts: Default::default(),
            });
            GFX.with(|w| *w.borrow_mut() = Rc::downgrade(&g));
            Ok(g)
        }
    }
    fn format(&self, s: Ts) -> Result<IDWriteTextFormat> {
        let key = ((s.size * 100.0) as u32, s.weight, s.icon);
        if let Some(f) = self.fonts.borrow().get(&key) {
            return Ok(f.clone());
        }
        let f = unsafe {
            self.dwrite.CreateTextFormat(
                if s.icon { self.icon_font } else { self.ui_font },
                None,
                DWRITE_FONT_WEIGHT(s.weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                s.size,
                w!("en-us"),
            )?
        };
        self.fonts.borrow_mut().insert(key, f.clone());
        Ok(f)
    }
    pub fn layout(&self, text: &str, s: Ts, w: f32, h: f32) -> Result<IDWriteTextLayout> {
        unsafe {
            let f = self.format(s)?;
            let t: Vec<u16> = text.encode_utf16().collect();
            let l = self
                .dwrite
                .CreateTextLayout(&t, &f, w.max(0.0), h.max(0.0))?;
            l.SetWordWrapping(if s.wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            })?;
            l.SetTextAlignment(match s.align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            l.SetParagraphAlignment(if s.top {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            })?;
            if !s.wrap && !s.icon {
                let sign = self.dwrite.CreateEllipsisTrimmingSign(&f)?;
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                };
                l.SetTrimming(&trim, &sign)?;
            }
            Ok(l)
        }
    }
}

pub struct Surface {
    pub gfx: Rc<Gfx>,
    swap: IDXGISwapChain1,
    dc: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    _target: IDCompositionTarget,
    dcomp: IDCompositionDevice,
    pub px: (u32, u32),
    pub scale: f32,
}

impl Surface {
    pub fn new(hwnd: HWND, w: u32, h: u32, scale: f32) -> Result<Surface> {
        unsafe {
            let gfx = Gfx::get()?;
            let factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let px = (w.max(1), h.max(1));
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: px.0,
                Height: px.1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swap = factory.CreateSwapChainForComposition(&gfx.dxgi, &desc, None)?;
            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&gfx.dxgi)?;
            let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = dcomp.CreateVisual()?;
            visual.SetContent(&swap)?;
            target.SetRoot(&visual)?;
            dcomp.Commit()?;
            let dc = gfx
                .d2d
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = dc.CreateSolidColorBrush(&Rgba::default().d2d(), None)?;
            let s = Surface {
                gfx,
                swap,
                dc,
                brush,
                _target: target,
                dcomp,
                px,
                scale,
            };
            s.bind()?;
            Ok(s)
        }
    }
    fn bind(&self) -> Result<()> {
        unsafe {
            let buf: IDXGISurface = self.swap.GetBuffer(0)?;
            let dpi = 96.0 * self.scale;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi,
                dpiY: dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let bmp = self.dc.CreateBitmapFromDxgiSurface(&buf, Some(&props))?;
            self.dc.SetTarget(&bmp);
            self.dc.SetDpi(dpi, dpi);
            Ok(())
        }
    }
    pub fn resize(&mut self, w: u32, h: u32, scale: f32) -> Result<()> {
        let px = (w.max(1), h.max(1));
        if px == self.px && scale == self.scale {
            return Ok(());
        }
        (self.px, self.scale) = (px, scale);
        unsafe {
            self.dc.SetTarget(None);
            self.swap
                .ResizeBuffers(0, px.0, px.1, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
        }
        self.bind()
    }
    pub fn size(&self) -> (f32, f32) {
        (self.px.0 as f32 / self.scale, self.px.1 as f32 / self.scale)
    }
    pub fn begin(&self) {
        unsafe {
            self.dc.BeginDraw();
            self.dc.Clear(Some(&Rgba::default().d2d()));
        }
    }
    pub fn end(&self) -> Result<()> {
        unsafe {
            self.dc.EndDraw(None, None)?;
            self.swap.Present(1, DXGI_PRESENT(0)).ok()?;
            self.dcomp.Commit()
        }
    }

    fn paint(&self, c: Rgba) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&c.d2d()) };
        &self.brush
    }
    pub fn fill(&self, a: R, rad: f32, c: Rgba) {
        unsafe {
            if rad <= 0.0 {
                self.dc.FillRectangle(&a.d2d(), self.paint(c));
            } else {
                let rr = D2D1_ROUNDED_RECT {
                    rect: a.d2d(),
                    radiusX: rad,
                    radiusY: rad,
                };
                self.dc.FillRoundedRectangle(&rr, self.paint(c));
            }
        }
    }
    /// Outline drawn fully inside the rectangle.
    pub fn stroke(&self, a: R, rad: f32, c: Rgba, w: f32) {
        let rad = (rad - w / 2.0).max(0.0);
        let rr = D2D1_ROUNDED_RECT {
            rect: a.inset(w / 2.0).d2d(),
            radiusX: rad,
            radiusY: rad,
        };
        unsafe { self.dc.DrawRoundedRectangle(&rr, self.paint(c), w, None) }
    }
    pub fn circle(&self, x: f32, y: f32, rad: f32, c: Rgba) {
        let e = D2D1_ELLIPSE {
            point: Vector2 { x, y },
            radiusX: rad,
            radiusY: rad,
        };
        unsafe { self.dc.FillEllipse(&e, self.paint(c)) }
    }
    pub fn text(&self, t: &str, a: R, s: Ts, c: Rgba) {
        if let Ok(l) = self.gfx.layout(t, s, a.w, a.h) {
            unsafe {
                self.dc.DrawTextLayout(
                    Vector2 { x: a.x, y: a.y },
                    &l,
                    self.paint(c),
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                )
            }
        }
    }
    pub fn icon(&self, glyph: char, a: R, size: f32, c: Rgba) {
        let s = Ts {
            icon: true,
            ..ts(size, 400).center()
        };
        self.text(glyph.encode_utf8(&mut [0; 4]), a, s, c);
    }
    /// Width and height the text needs when laid out in `w`.
    pub fn measure(&self, t: &str, s: Ts, w: f32) -> (f32, f32) {
        let mut m = DWRITE_TEXT_METRICS::default();
        if let Ok(l) = self.gfx.layout(
            t,
            Ts {
                align: Align::Left,
                ..s
            },
            w,
            10_000.0,
        ) {
            unsafe {
                let _ = l.GetMetrics(&mut m);
            }
        }
        (m.widthIncludingTrailingWhitespace.ceil(), m.height.ceil())
    }
    pub fn clip(&self, a: R) {
        unsafe {
            self.dc
                .PushAxisAlignedClip(&a.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE)
        }
    }
    pub fn unclip(&self) {
        unsafe { self.dc.PopAxisAlignedClip() }
    }

    /// A line through the points. `smooth` rounds the corners, for freehand strokes.
    pub fn path(&self, p: &[(f32, f32)], w: f32, c: Rgba, smooth: bool) {
        let v = |p: (f32, f32)| Vector2 { x: p.0, y: p.1 };
        let go = || -> Result<()> {
            unsafe {
                let f = self.dc.GetFactory()?;
                let g = f.CreatePathGeometry()?;
                let k = g.Open()?;
                k.BeginFigure(v(p[0]), D2D1_FIGURE_BEGIN_HOLLOW);
                if smooth && p.len() > 2 {
                    for q in p[1..].windows(2) {
                        let mid = ((q[0].0 + q[1].0) / 2.0, (q[0].1 + q[1].1) / 2.0);
                        k.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                            point1: v(q[0]),
                            point2: v(mid),
                        });
                    }
                    k.AddLine(v(p[p.len() - 1]));
                } else {
                    p[1..].iter().for_each(|q| k.AddLine(v(*q)));
                }
                k.EndFigure(D2D1_FIGURE_END_OPEN);
                k.Close()?;
                let round = D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    ..Default::default()
                };
                let style = f.CreateStrokeStyle(&round, None)?;
                self.dc.DrawGeometry(&g, self.paint(c), w, &style);
                Ok(())
            }
        };
        match p {
            [] => {}
            [(x, y)] => self.circle(*x, *y, w / 2.0, c),
            _ => drop(go()),
        }
    }
    pub fn ellipse(&self, a: R, c: Rgba, w: f32) {
        let (x, y) = a.mid();
        let e = D2D1_ELLIPSE {
            point: Vector2 { x, y },
            radiusX: a.w / 2.0,
            radiusY: a.h / 2.0,
        };
        unsafe { self.dc.DrawEllipse(&e, self.paint(c), w, None) }
    }
    /// Draws into memory instead of the window and returns the pixels, for the screenshots.
    #[cfg(test)]
    pub fn shot(&self, draw: impl FnOnce()) -> Result<Vec<u8>> {
        unsafe {
            let dpi = 96.0 * self.scale;
            let make = |options| {
                let props = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: dpi,
                    dpiY: dpi,
                    bitmapOptions: options,
                    ..Default::default()
                };
                self.dc.CreateBitmap(
                    D2D_SIZE_U {
                        width: self.px.0,
                        height: self.px.1,
                    },
                    None,
                    0,
                    &props,
                )
            };
            let b = make(D2D1_BITMAP_OPTIONS_TARGET)?;
            let old = self.dc.GetTarget()?;
            self.dc.SetTarget(&b);
            self.begin();
            draw();
            self.dc.EndDraw(None, None)?;
            self.dc.SetTarget(&old);
            let copy = make(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW)?;
            copy.CopyFromBitmap(None, &b, None)?;
            let m = copy.Map(D2D1_MAP_OPTIONS_READ)?;
            let row = |y| {
                std::slice::from_raw_parts(m.bits.add(y * m.pitch as usize), self.px.0 as usize * 4)
            };
            let out = (0..self.px.1 as usize).flat_map(row).copied().collect();
            copy.Unmap()?;
            Ok(out)
        }
    }
}
