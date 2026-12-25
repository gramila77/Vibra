//! Векторный кадр создаётся по событию и освобождается сразу после вывода.
use std::{
    collections::HashMap,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::GUID,
    Win32::Graphics::{Gdi::HDC, GdiPlus::*},
};
pub const W: i32 = 864;
pub const H: i32 = 676;
pub const WHITE: u32 = 0xf0f6f1;
pub const DIM: u32 = 0xa2b4ae;
pub const MINT: u32 = 0xaff088;
pub const INK: u32 = 0x102214;
pub const CARD: u32 = 0x16211e;
pub const EDGE: u32 = 0x2a3b34;
pub const BG: u32 = 0x0b1210;
pub fn mix(a: u32, b: u32, v: f32) -> u32 {
    let c = |shift: u32| {
        let a = ((a >> shift) & 255) as f32;
        let b = ((b >> shift) & 255) as f32;
        ((a + (b - a) * v.clamp(0., 1.)) as u32) << shift
    };
    c(16) | c(8) | c(0)
}
pub struct Graphics(usize);
impl Graphics {
    pub fn start() -> Self {
        unsafe {
            let mut token = 0;
            let mut settings: GdiplusStartupInput = std::mem::zeroed();
            settings.GdiplusVersion = 1;
            assert_eq!(GdiplusStartup(&mut token, &settings, null_mut()), 0);
            Self(token)
        }
    }
}
impl Drop for Graphics {
    fn drop(&mut self) {
        unsafe { GdiplusShutdown(self.0) }
    }
}

pub struct Canvas {
    img: *mut GpBitmap,
    g: *mut GpGraphics,
    format: *mut GpStringFormat,
    fonts: HashMap<(i32, bool), *mut GpFont>,
    width: i32,
    height: i32,
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            for font in self.fonts.values() {
                GdipDeleteFont(*font);
            }
            GdipDeleteStringFormat(self.format);
            GdipDeleteGraphics(self.g);
            GdipDisposeImage(self.img.cast());
        }
    }
}
fn rgb(c: u32) -> u32 {
    0xff000000 | c
}
impl Canvas {
    pub fn new(width: i32, height: i32) -> Self {
        unsafe {
            let (mut img, mut g, mut format) = (null_mut(), null_mut(), null_mut());
            assert_eq!(
                GdipCreateBitmapFromScan0(width, height, 0, 0x26200a, null(), &mut img),
                0
            );
            GdipGetImageGraphicsContext(img.cast(), &mut g);
            GdipSetPageUnit(g, UnitPixel);
            GdipScaleWorldTransform(
                g,
                width as f32 / W as f32,
                height as f32 / H as f32,
                MatrixOrderPrepend,
            );
            GdipGraphicsClear(g, rgb(BG));
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
            GdipCreateStringFormat(0x1000, 0, &mut format);
            GdipSetStringFormatLineAlign(format, StringAlignmentCenter);
            GdipSetStringFormatTrimming(format, StringTrimmingEllipsisCharacter);
            Self {
                img,
                g,
                format,
                fonts: HashMap::new(),
                width,
                height,
            }
        }
    }
    pub fn present(&self, dc: HDC) {
        unsafe {
            let mut g = null_mut();
            GdipCreateFromHDC(dc, &mut g);
            GdipDrawImageRectI(g, self.img.cast(), 0, 0, self.width, self.height);
            GdipDeleteGraphics(g);
        }
    }
    pub fn export(&self, file: &str) {
        unsafe {
            let encoder = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
            let path: Vec<_> = file.encode_utf16().chain([0]).collect();
            assert_eq!(
                GdipSaveImageToFile(self.img.cast(), path.as_ptr(), &encoder, null()),
                0
            );
        }
    }
    fn path(x: i32, y: i32, w: i32, h: i32, r: i32) -> *mut GpPath {
        unsafe {
            let mut p = null_mut();
            GdipCreatePath(FillModeWinding, &mut p);
            let d = (2 * r).min(w).min(h);
            if d < 2 {
                GdipAddPathRectangleI(p, x, y, w, h);
            } else {
                for (a, b, t) in [
                    (x, y, 180.),
                    (x + w - d, y, 270.),
                    (x + w - d, y + h - d, 0.),
                    (x, y + h - d, 90.),
                ] {
                    GdipAddPathArcI(p, a, b, d, d, t, 90.);
                }
            }
            GdipClosePathFigure(p);
            p
        }
    }
    pub fn rect(&self, x: i32, y: i32, w: i32, h: i32, r: i32, fill: u32, stroke: u32) {
        unsafe {
            if w <= 0 || h <= 0 {
                return;
            }
            let p = Self::path(x, y, w, h, r);
            if fill != 0 {
                let mut b = null_mut();
                GdipCreateSolidFill(rgb(fill), &mut b);
                GdipFillPath(self.g, b.cast(), p);
                GdipDeleteBrush(b.cast());
            }
            if stroke != 0 {
                let mut pen = null_mut();
                GdipCreatePen1(rgb(stroke), 1., UnitPixel, &mut pen);
                GdipDrawPath(self.g, pen, p);
                GdipDeletePen(pen);
            }
            GdipDeletePath(p);
        }
    }
    pub fn line(&self, pts: &[(i32, i32)], width: f32, color: u32) {
        let ps: Vec<_> = pts.iter().map(|&(x, y)| Point { X: x, Y: y }).collect();
        unsafe {
            let mut pen = null_mut();
            GdipCreatePen1(rgb(color), width, UnitPixel, &mut pen);
            GdipSetPenLineJoin(pen, LineJoinRound);
            GdipSetPenStartCap(pen, LineCapRound);
            GdipSetPenEndCap(pen, LineCapRound);
            GdipDrawLinesI(self.g, pen, ps.as_ptr(), ps.len() as i32);
            GdipDeletePen(pen);
        }
    }
    pub fn dot(&self, x: i32, y: i32, r: i32, color: u32) {
        self.rect(x - r, y - r, r * 2, r * 2, r, color, 0)
    }
    pub fn text(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        s: &str,
        size: i32,
        color: u32,
        bold: bool,
        align: i32,
    ) {
        unsafe {
            let font = *self.fonts.entry((size, bold)).or_insert_with(|| {
                let mut family = null_mut();
                let mut font = null_mut();
                let name: Vec<_> = "Segoe UI".encode_utf16().chain([0]).collect();
                GdipCreateFontFamilyFromName(name.as_ptr(), null_mut(), &mut family);
                GdipCreateFont(family, size as f32, bold as i32, UnitPixel, &mut font);
                GdipDeleteFontFamily(family);
                font
            });
            let slice: Vec<u16> = s.encode_utf16().collect();
            let rect = RectF {
                X: x as f32,
                Y: (y - size) as f32,
                Width: w as f32,
                Height: (size * 2) as f32,
            };
            let mut b = null_mut();
            GdipCreateSolidFill(rgb(color), &mut b);
            GdipSetStringFormatAlign(self.format, align);
            GdipDrawString(
                self.g,
                slice.as_ptr(),
                slice.len() as i32,
                font,
                &rect,
                self.format,
                b.cast(),
            );
            GdipDeleteBrush(b.cast());
        }
    }
    pub fn wave(&self, y: i32, h: i32, lit: bool) {
        unsafe {
            let p = Self::path(28, y, 808, h, 19);
            let mut b = null_mut();
            let base = if lit { 0x153624 } else { 0x1b2b25 };
            GdipCreateLineBrushFromRectI(
                &Rect {
                    X: 28,
                    Y: y,
                    Width: 808,
                    Height: h,
                },
                rgb(base),
                rgb(if lit { 0x165238 } else { 0x233d35 }),
                LinearGradientModeHorizontal,
                WrapModeTile,
                &mut b,
            );
            GdipFillPath(self.g, b.cast(), p);
            GdipDeleteBrush(b.cast());
            GdipSetClipPath(self.g, p, CombineModeReplace);
            // Субпиксельные координаты и градиент на самом пере исключают резкий
            // левый край и отдельный проход по каждому столбцу пикселей.
            let mut pts = Vec::with_capacity(172);
            let origin = if h > 110 { 330 } else { 400 };
            for j in (0..43).rev() {
                let a = j as f32 / 43.;
                pts.clear();
                for i in 0..172 {
                    let t = i as f32 / 170.;
                    let v =
                        0.70 - 0.42 * t + 0.42 * a + (0.10 + 0.14 * t) * (t * 9.5 + 3.1 * a).sin()
                            - 0.32 * (-((t - 0.63 - 0.16 * a) / 0.17).powi(2)).exp()
                            + 0.12 * (14. * t - 2. * a).sin();
                    pts.push(PointF {
                        X: origin as f32 + (840 - origin) as f32 * t,
                        Y: y as f32 + v * h as f32,
                    });
                }
                let col = mix(if lit { 0xc6ff77 } else { 0x88af9c }, 0x164637, a.sqrt());
                let mut gradient = null_mut();
                let mut pen = null_mut();
                let alpha = if h > 110 { 0xff000000 } else { 0x98000000 };
                GdipCreateLineBrushI(
                    &Point {
                        X: origin - 4,
                        Y: y,
                    },
                    &Point { X: 850, Y: y },
                    col,
                    alpha | col,
                    WrapModeTileFlipX,
                    &mut gradient,
                );
                GdipSetLinePresetBlend(
                    gradient,
                    [col, col, alpha | col, alpha | col].as_ptr(),
                    [0., 0.025, 0.38, 1.].as_ptr(),
                    4,
                );
                GdipCreatePen2(gradient.cast(), 0.93, UnitPixel, &mut pen);
                GdipDrawLines(self.g, pen, pts.as_ptr(), pts.len() as i32);
                GdipDeletePen(pen);
                GdipDeleteBrush(gradient.cast());
            }
            GdipResetClip(self.g);
            GdipDeletePath(p);
        }
    }
}
