use super::Action;
use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::HDC,
        },
    },
    core::{Result, w},
};
pub const BG: u32 = 0x191d23;
pub const PANEL: u32 = 0x21252c;
pub const EDGE: u32 = 0x3c424c;
pub const INK: u32 = 0xf5f7fb;
pub const DIM: u32 = 0xb2bbc6;
pub const MINT: u32 = 0x4ee6c3;
pub const AMBER: u32 = 0xffbf49;
pub const RED: u32 = 0xff8585;
pub const TEAL: u32 = 0x153636;
pub const HOVER: u32 = 0x303842;
pub type Rect = [i32; 4];
pub fn inside([x, y, w, h]: Rect, (a, b): (i32, i32)) -> bool {
    a >= x && b >= y && a < x + w && b < y + h
}
fn rect([x, y, w, h]: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x as _,
        top: y as _,
        right: (x + w) as _,
        bottom: (y + h) as _,
    }
}
fn color(rgb: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (rgb >> 16) as f32 / 255.,
        g: ((rgb >> 8) & 255) as f32 / 255.,
        b: (rgb & 255) as f32 / 255.,
        a: 1.,
    }
}
pub struct Canvas {
    rt: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    formats: Vec<IDWriteTextFormat>,
    pub mouse: (i32, i32),
    pub hits: Vec<(Rect, Action)>,
    pub focus: Option<usize>,
}
impl Canvas {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let rt = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                ..Default::default()
            })?;
            let brush = rt.CreateSolidColorBrush(&color(INK), None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut formats = vec![];
            for (i, size) in [14., 16., 12., 18., 14., 20.].into_iter().enumerate() {
                let face = if i == 3 || i == 4 {
                    w!("Segoe MDL2 Assets")
                } else {
                    w!("Microsoft YaHei UI")
                };
                let fmt = dw.CreateTextFormat(
                    face,
                    None,
                    if i == 1 || i == 5 {
                        DWRITE_FONT_WEIGHT_SEMI_BOLD
                    } else {
                        DWRITE_FONT_WEIGHT_NORMAL
                    },
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("zh-cn"),
                )?;
                fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                let ellipsis = dw.CreateEllipsisTrimmingSign(&fmt)?;
                fmt.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &ellipsis,
                )?;
                formats.push(fmt);
            }
            Ok(Self {
                rt,
                brush,
                formats,
                hits: vec![],
                mouse: (-1, -1),
                focus: None,
            })
        }
    }
    pub fn begin(&mut self, hdc: *mut std::ffi::c_void, w: i32, h: i32, scale: f32) -> Result<()> {
        self.hits.clear();
        unsafe {
            self.rt.BindDC(
                HDC(hdc),
                &RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                },
            )?;
            self.rt.SetDpi(96. * scale, 96. * scale);
            self.rt.BeginDraw();
            self.rt.Clear(Some(&color(BG)));
        }
        Ok(())
    }
    pub fn end(&self) -> Result<()> {
        if let Some((r, _)) = self.focus.and_then(|i| self.hits.get(i)) {
            self.outline(*r, 5, MINT);
        }
        unsafe { self.rt.EndDraw(None, None) }
    }
    fn rounded(r: Rect, rad: i32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT {
            rect: rect(r),
            radiusX: rad as _,
            radiusY: rad as _,
        }
    }
    pub fn fill(&self, r: Rect, rad: i32, c: u32) {
        unsafe {
            self.brush.SetColor(&color(c));
            self.rt
                .FillRoundedRectangle(&Self::rounded(r, rad), &self.brush);
        }
    }
    pub fn outline(&self, r: Rect, rad: i32, c: u32) {
        unsafe {
            self.brush.SetColor(&color(c));
            self.rt
                .DrawRoundedRectangle(&Self::rounded(r, rad), &self.brush, 1., None);
        }
    }
    pub fn text(&self, r: Rect, s: &str, style: usize, c: u32) {
        unsafe {
            self.brush.SetColor(&color(c));
            self.rt.DrawText(
                &s.encode_utf16().collect::<Vec<_>>(),
                &self.formats[style],
                &rect(r),
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    pub fn hit(&mut self, r: Rect, a: Action) -> bool {
        self.hits.push((r, a));
        inside(r, self.mouse)
    }
    pub fn button(&mut self, r: Rect, s: &str, a: Action, c: u32) {
        let hover = self.hit(r, a);
        self.fill(r, 5, if hover { HOVER } else { PANEL });
        self.outline(r, 5, if hover { c } else { EDGE });
        self.text([r[0] + 12, r[1], r[2] - 18, r[3]], s, 0, c)
    }
    pub fn glyph(&mut self, r: Rect, s: &str, a: Action, c: u32) {
        if self.hit(r, a) {
            self.fill(r, 5, HOVER);
        }
        self.text([r[0] + (r[2] - 16) / 2, r[1], 20, r[3]], s, 4, c)
    }
    pub fn toggle(&mut self, x: i32, y: i32, on: bool, a: Action) {
        let hover = self.hit([x - 5, y - 6, 54, 34], a);
        self.fill(
            [x, y, 44, 22],
            11,
            if on {
                MINT
            } else if hover {
                DIM
            } else {
                0x545a64
            },
        );
        self.fill(
            [x + if on { 25 } else { 3 }, y + 3, 16, 16],
            8,
            if on { 0x10332d } else { INK },
        )
    }
    pub fn wave(&self, x: i32, y: i32, c: u32) {
        for (i, h) in [6, 14, 22, 14, 6].into_iter().enumerate() {
            self.fill([x + i as i32 * 5, y - h / 2, 3, h], 2, c);
        }
    }
}
