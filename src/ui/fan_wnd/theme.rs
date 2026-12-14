//! Color palette and GDI drawing helpers for the native Fan Control window.
//! Clean, restrained light & dark enterprise palette (Win32 COLORREF = 0x00BBGGRR).

use crate::config::colorref;

#[derive(Debug, Clone, Copy)]
pub struct FanTheme {
    pub is_dark: bool,
    pub window_bg: u32,
    pub card_bg: u32,
    pub canvas_bg: u32,
    pub border: u32,
    pub grid_line: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub accent: u32,
    pub accent_soft: u32,
    pub cpu_line: u32,
    pub gpu_line: u32,
    pub target_line: u32,
    pub fan_line: u32,
    pub warn: u32,
    pub danger: u32,
    pub ok: u32,
    pub bar_track: u32,
}

impl FanTheme {
    pub const fn light() -> Self {
        Self {
            is_dark: false,
            window_bg: colorref(244, 246, 249),
            card_bg: colorref(255, 255, 255),
            canvas_bg: colorref(250, 251, 253),
            border: colorref(218, 224, 232),
            grid_line: colorref(232, 236, 242),
            text_primary: colorref(24, 32, 44),
            text_secondary: colorref(82, 96, 114),
            text_muted: colorref(132, 144, 160),
            accent: colorref(15, 118, 110),
            accent_soft: colorref(204, 235, 231),
            cpu_line: colorref(217, 68, 68),
            gpu_line: colorref(59, 130, 246),
            target_line: colorref(217, 119, 6),
            fan_line: colorref(13, 148, 136),
            warn: colorref(217, 119, 6),
            danger: colorref(217, 68, 68),
            ok: colorref(22, 163, 74),
            bar_track: colorref(226, 232, 240),
        }
    }

    pub const fn dark() -> Self {
        Self {
            is_dark: true,
            window_bg: colorref(24, 27, 32),
            card_bg: colorref(33, 37, 44),
            canvas_bg: colorref(27, 31, 37),
            border: colorref(58, 65, 76),
            grid_line: colorref(44, 50, 59),
            text_primary: colorref(236, 240, 246),
            text_secondary: colorref(165, 176, 192),
            text_muted: colorref(118, 129, 145),
            accent: colorref(45, 212, 191),
            accent_soft: colorref(26, 68, 66),
            cpu_line: colorref(248, 113, 113),
            gpu_line: colorref(96, 165, 250),
            target_line: colorref(251, 191, 36),
            fan_line: colorref(45, 212, 191),
            warn: colorref(251, 191, 36),
            danger: colorref(248, 113, 113),
            ok: colorref(74, 222, 128),
            bar_track: colorref(52, 59, 70),
        }
    }

    pub fn from_name(name: &str) -> Self {
        if name == "dark" {
            Self::dark()
        } else {
            Self::light()
        }
    }
}

#[cfg(windows)]
pub mod gdi {
    use windows::Win32::Foundation::{COLORREF, RECT};
    use windows::Win32::Graphics::Gdi::{
        ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreatePen, CreateSolidBrush,
        DEFAULT_CHARSET, DEFAULT_PITCH, DRAW_TEXT_FORMAT, DeleteObject, DrawTextW, FillRect, HDC,
        HFONT, OUT_DEFAULT_PRECIS, PS_DASH, PS_SOLID, RoundRect, SelectObject, SetBkMode,
        SetTextColor, TRANSPARENT,
    };
    use windows::core::PCWSTR;

    use crate::win32::to_wide;

    pub fn create_ui_font(px_height: i32, bold: bool) -> HFONT {
        let face = to_wide("Microsoft YaHei UI");
        let mut lf_face = [0u16; 32];
        let copy_len = face.len().min(32);
        lf_face[..copy_len].copy_from_slice(&face[..copy_len]);
        // SAFETY: Creating a GDI logical font; caller frees with `DeleteObject`.
        unsafe {
            CreateFontW(
                -px_height.max(10),
                0,
                0,
                0,
                if bold { 700 } else { 400 },
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32,
                ANTIALIASED_QUALITY.0 as u32,
                DEFAULT_PITCH.0 as u32,
                PCWSTR(lf_face.as_ptr()),
            )
        }
    }

    pub fn fill_rect_solid(dc: HDC, rect: RECT, color: u32) {
        // SAFETY: Creating temporary solid brush, filling rect, and deleting brush.
        unsafe {
            let brush = CreateSolidBrush(COLORREF(color));
            let _ = FillRect(dc, &rect, brush);
            let _ = DeleteObject(brush);
        }
    }

    pub fn draw_card(dc: HDC, rect: RECT, fill: u32, border: u32, radius: i32) {
        // SAFETY: Drawing rounded rectangle card with temporary pen and brush.
        unsafe {
            let pen = CreatePen(PS_SOLID, 1, COLORREF(border));
            let brush = CreateSolidBrush(COLORREF(fill));
            let old_pen = SelectObject(dc, pen);
            let old_brush = SelectObject(dc, brush);
            let _ = RoundRect(
                dc,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                radius,
                radius,
            );
            SelectObject(dc, old_brush);
            SelectObject(dc, old_pen);
            let _ = DeleteObject(brush);
            let _ = DeleteObject(pen);
        }
    }

    pub fn draw_text(
        dc: HDC,
        font: HFONT,
        text: &str,
        rect: RECT,
        color: u32,
        flags: DRAW_TEXT_FORMAT,
    ) {
        if text.is_empty() {
            return;
        }
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rc = rect;
        // SAFETY: Drawing UTF-16 string onto valid DC with selected font.
        unsafe {
            let old_font = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(color));
            let _ = DrawTextW(dc, &mut wide, &mut rc, flags);
            SelectObject(dc, old_font);
        }
    }

    pub fn draw_line(
        dc: HDC,
        from: (i32, i32),
        to: (i32, i32),
        color: u32,
        width: i32,
        dashed: bool,
    ) {
        use windows::Win32::Graphics::Gdi::{LineTo, MoveToEx};
        let style = if dashed { PS_DASH } else { PS_SOLID };
        // SAFETY: Drawing line with temporary pen on valid DC.
        unsafe {
            let pen = CreatePen(style, width.max(1), COLORREF(color));
            let old = SelectObject(dc, pen);
            SetBkMode(dc, TRANSPARENT);
            let _ = MoveToEx(dc, from.0, from.1, None);
            let _ = LineTo(dc, to.0, to.1);
            SelectObject(dc, old);
            let _ = DeleteObject(pen);
        }
    }
}
