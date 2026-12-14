//! Refined Fluent light & dark color palette and ClearType child-control font helper
//! for the native Fan Control window (Win32 COLORREF = 0x00BBGGRR).

use crate::config::colorref;

#[derive(Debug, Clone, Copy)]
pub struct FanTheme {
    pub is_dark: bool,
    pub window_bg: u32,
    pub card_bg: u32,
    pub canvas_bg: u32,
    pub surface_subtle: u32,
    pub surface_hover: u32,
    pub input_bg: u32,
    pub border: u32,
    pub border_strong: u32,
    pub grid_line: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub text_on_accent: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub accent_soft: u32,
    pub cpu_line: u32,
    pub gpu_line: u32,
    pub target_line: u32,
    pub fan_line: u32,
    pub warn: u32,
    pub warn_soft: u32,
    pub danger: u32,
    pub danger_soft: u32,
    pub ok: u32,
    pub ok_soft: u32,
    pub bar_track: u32,
    pub shadow_alpha: u8,
}

impl FanTheme {
    pub const fn light() -> Self {
        Self {
            is_dark: false,
            window_bg: colorref(245, 247, 250),
            card_bg: colorref(255, 255, 255),
            canvas_bg: colorref(249, 250, 252),
            surface_subtle: colorref(238, 242, 247),
            surface_hover: colorref(228, 234, 242),
            input_bg: colorref(255, 255, 255),
            border: colorref(226, 232, 240),
            border_strong: colorref(203, 213, 225),
            grid_line: colorref(234, 239, 245),
            text_primary: colorref(17, 24, 39),
            text_secondary: colorref(75, 85, 99),
            text_muted: colorref(132, 144, 160),
            text_on_accent: colorref(255, 255, 255),
            accent: colorref(15, 118, 110),
            accent_hover: colorref(17, 94, 89),
            accent_soft: colorref(209, 242, 237),
            cpu_line: colorref(220, 68, 68),
            gpu_line: colorref(37, 99, 235),
            target_line: colorref(217, 119, 6),
            fan_line: colorref(13, 148, 136),
            warn: colorref(194, 108, 6),
            warn_soft: colorref(254, 243, 199),
            danger: colorref(208, 56, 56),
            danger_soft: colorref(254, 226, 226),
            ok: colorref(21, 128, 61),
            ok_soft: colorref(220, 252, 231),
            bar_track: colorref(226, 232, 240),
            shadow_alpha: 12,
        }
    }

    pub const fn dark() -> Self {
        Self {
            is_dark: true,
            window_bg: colorref(22, 25, 31),
            card_bg: colorref(31, 36, 45),
            canvas_bg: colorref(25, 29, 36),
            surface_subtle: colorref(41, 47, 58),
            surface_hover: colorref(52, 60, 74),
            input_bg: colorref(25, 29, 36),
            border: colorref(50, 58, 70),
            border_strong: colorref(68, 78, 94),
            grid_line: colorref(40, 47, 57),
            text_primary: colorref(241, 245, 249),
            text_secondary: colorref(163, 175, 192),
            text_muted: colorref(114, 127, 145),
            text_on_accent: colorref(15, 23, 30),
            accent: colorref(45, 212, 191),
            accent_hover: colorref(94, 234, 212),
            accent_soft: colorref(22, 66, 65),
            cpu_line: colorref(248, 113, 113),
            gpu_line: colorref(96, 165, 250),
            target_line: colorref(251, 191, 36),
            fan_line: colorref(45, 212, 191),
            warn: colorref(251, 191, 36),
            warn_soft: colorref(66, 48, 22),
            danger: colorref(248, 113, 113),
            danger_soft: colorref(74, 30, 34),
            ok: colorref(74, 222, 128),
            ok_soft: colorref(22, 62, 42),
            bar_track: colorref(49, 57, 70),
            shadow_alpha: 0,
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
    use windows::Win32::Graphics::Gdi::{
        CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH, HFONT,
        OUT_DEFAULT_PRECIS,
    };
    use windows::core::PCWSTR;

    use crate::win32::to_wide;

    /// ClearType logical font for the minimal native Win32 input controls (Edit / ComboBox).
    pub fn create_control_font(px_height: i32) -> HFONT {
        let face = to_wide("Microsoft YaHei UI");
        let mut lf_face = [0u16; 32];
        let copy_len = face.len().min(32);
        lf_face[..copy_len].copy_from_slice(&face[..copy_len]);
        // SAFETY: Creating ClearType GDI font; caller releases via `DeleteObject`.
        unsafe {
            CreateFontW(
                -px_height.max(11),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                OUT_DEFAULT_PRECIS.0 as u32,
                CLIP_DEFAULT_PRECIS.0 as u32,
                CLEARTYPE_QUALITY.0 as u32,
                DEFAULT_PITCH.0 as u32,
                PCWSTR(lf_face.as_ptr()),
            )
        }
    }
}
