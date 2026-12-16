//! Warm Paper & Terracotta design system tokens, GDI brushes, and Windows 11 DWM chrome helpers.

use crate::config::colorref;

/// Active theme mode (Warm Paper light palette; structured for future dark-mode extension).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ThemeMode {
    WarmPaper,
}

/// Primary UI font family for DirectWrite and modern chrome surfaces.
pub const UI_FONT_FAMILY: &str = "Microsoft YaHei UI";

// --- Warm Paper & Terracotta Palette (Win32 COLORREF 0x00BBGGRR) ---

/// Dialog & page warm paper canvas (`#FAF8F4`).
pub const BG_PAPER: u32 = colorref(250, 248, 244);
/// Left navigation rail & subtle inset background (`#F3EFE8`).
pub const BG_SIDEBAR: u32 = colorref(243, 239, 232);
/// Elevated card, popup menu, and input surface (`#FFFFFF`).
pub const BG_SURFACE: u32 = colorref(255, 255, 255);
/// Subtle warm hover highlight (`#F5F0E8`).
pub const BG_HOVER: u32 = colorref(245, 240, 232);
/// Warm apricot-terracotta active/selected pill (`#F7EAE4`).
pub const BG_ACTIVE_PILL: u32 = colorref(247, 234, 228);
/// Soft inset container for segmented controls and subtle badges (`#F3EFE8`).
pub const BG_SEGMENT_TRACK: u32 = colorref(241, 236, 229);
/// Warm slider / switch inactive track (`#DDD5C9`).
pub const TRACK_INACTIVE: u32 = colorref(221, 213, 201);
/// Subtle warm border for popups & cards (`#E7E1D8`).
pub const BORDER_SUBTLE: u32 = colorref(231, 225, 216);
/// Stronger warm border for buttons & controls (`#D6CEC3`).
pub const BORDER_STRONG: u32 = colorref(214, 206, 195);
/// Soft divider & chart grid line (`#EFEAE2`).
pub const DIVIDER: u32 = colorref(239, 234, 226);

/// Deep warm charcoal primary text (`#2B2723`).
pub const TEXT_PRIMARY: u32 = colorref(43, 39, 35);
/// Secondary warm slate text (`#635B53`).
pub const TEXT_SECONDARY: u32 = colorref(99, 91, 83);
/// Muted metadata, shortcut, and disabled text (`#8B8379`).
pub const TEXT_MUTED: u32 = colorref(139, 131, 121);

/// Primary terracotta accent (`#BE5532`).
pub const ACCENT: u32 = colorref(190, 85, 50);
/// Darker terracotta for pressed / hover states (`#A64626`).
pub const ACCENT_HOVER: u32 = colorref(166, 70, 38);
/// Deep terracotta text on soft apricot pill (`#9E4122`).
pub const ACCENT_SOFT_TEXT: u32 = colorref(158, 65, 34);
/// Pure white text on solid accent buttons (`#FFFFFF`).
pub const TEXT_ON_ACCENT: u32 = colorref(255, 255, 255);

/// Semantic status pill tokens (sage green for ready, warm amber for warning/OEM).
pub const STATUS_OK_BG: u32 = colorref(235, 245, 237);
pub const STATUS_OK_DOT: u32 = colorref(46, 128, 76);
pub const STATUS_OK_TEXT: u32 = colorref(36, 102, 60);
pub const STATUS_WARN_BG: u32 = colorref(252, 241, 222);
pub const STATUS_WARN_DOT: u32 = colorref(194, 114, 30);
pub const STATUS_WARN_TEXT: u32 = colorref(148, 82, 18);

/// Semantic chart colors harmonized with the warm paper palette.
pub const CHART_CPU: u32 = colorref(200, 75, 49);
pub const CHART_GPU: u32 = colorref(59, 110, 140);
pub const CHART_TARGET: u32 = colorref(184, 122, 30);
pub const CHART_FAN: u32 = colorref(45, 122, 110);
pub const CHART_WARN_BG: u32 = colorref(251, 240, 217);

/// Warm espresso tint for soft diffused popup drop shadows (`#241C14`).
pub const SHADOW_TINT: u32 = colorref(36, 28, 20);

/// Extract `(r, g, b)` channels from a Win32 `COLORREF` (`0x00BBGGRR`).
#[inline]
pub const fn split_colorref(c: u32) -> (u8, u8, u8) {
    (
        (c & 0xFF) as u8,
        ((c >> 8) & 0xFF) as u8,
        ((c >> 16) & 0xFF) as u8,
    )
}

#[cfg(windows)]
mod win {
    use std::cell::RefCell;
    use std::ffi::c_void;

    use windows::Win32::Foundation::{COLORREF, HWND};
    use windows::Win32::Graphics::Dwm::{DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
    use windows::Win32::Graphics::Gdi::{CreateSolidBrush, HBRUSH};

    use super::{BG_PAPER, BG_SIDEBAR, BG_SURFACE, BORDER_SUBTLE, TEXT_PRIMARY};

    // Windows 11 DWM attribute IDs (harmless no-op on Windows 10).
    const DWMWA_USE_IMMERSIVE_DARK_MODE: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(20);
    const DWMWA_WINDOW_CORNER_PREFERENCE: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(33);
    const DWMWA_BORDER_COLOR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(34);
    const DWMWA_CAPTION_COLOR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(35);
    const DWMWA_TEXT_COLOR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(36);
    const DWMWCP_ROUND: u32 = 2;

    struct ThemeBrushes {
        paper: HBRUSH,
        sidebar: HBRUSH,
        surface: HBRUSH,
    }

    impl ThemeBrushes {
        fn new() -> Self {
            // SAFETY: Creating cached solid GDI brushes for the UI thread lifetime.
            unsafe {
                Self {
                    paper: CreateSolidBrush(COLORREF(BG_PAPER)),
                    sidebar: CreateSolidBrush(COLORREF(BG_SIDEBAR)),
                    surface: CreateSolidBrush(COLORREF(BG_SURFACE)),
                }
            }
        }
    }

    thread_local! {
        static BRUSHES: RefCell<Option<ThemeBrushes>> = const { RefCell::new(None) };
    }

    fn with_brushes<R>(f: impl FnOnce(&ThemeBrushes) -> R) -> R {
        BRUSHES.with(|cell| {
            let mut slot = cell.borrow_mut();
            let brushes = slot.get_or_insert_with(ThemeBrushes::new);
            f(brushes)
        })
    }

    pub fn paper_brush() -> HBRUSH {
        with_brushes(|b| b.paper)
    }

    #[allow(dead_code)]
    pub fn sidebar_brush() -> HBRUSH {
        with_brushes(|b| b.sidebar)
    }

    pub fn surface_brush() -> HBRUSH {
        with_brushes(|b| b.surface)
    }

    /// Apply Windows 11 rounded corners, warm-paper titlebar, charcoal title text, and subtle border.
    /// Gracefully ignored on Windows 10 builds that do not support these DWM attributes.
    pub fn apply_modern_window_chrome(hwnd: HWND) {
        if hwnd.0.is_null() {
            return;
        }
        let dark_mode: u32 = 0;
        let corner: u32 = DWMWCP_ROUND;
        let caption: u32 = BG_PAPER;
        let text: u32 = TEXT_PRIMARY;
        let border: u32 = BORDER_SUBTLE;
        let u32_size = std::mem::size_of::<u32>() as u32;

        // SAFETY: Passing valid stack-allocated u32 attribute values to DwmSetWindowAttribute.
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark_mode as *const u32).cast::<c_void>(),
                u32_size,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner as *const u32).cast::<c_void>(),
                u32_size,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR,
                (&caption as *const u32).cast::<c_void>(),
                u32_size,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TEXT_COLOR,
                (&text as *const u32).cast::<c_void>(),
                u32_size,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&border as *const u32).cast::<c_void>(),
                u32_size,
            );
        }
    }
}

#[cfg(windows)]
pub use win::{apply_modern_window_chrome, paper_brush, surface_brush};
