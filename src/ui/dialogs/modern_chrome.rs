//! Warm Paper & Terracotta Win32 dialog chrome, pure-white rounded card backdrops,
//! Options left navigation sidebar with vector icons, and page header/footer painters.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;

use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, FillRect, HDC, InvalidateRect, PAINTSTRUCT, ScreenToClient, SetBkColor,
    SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, EnumChildWindows, GWL_STYLE, GetClassNameW, GetClientRect,
    GetDlgCtrlID, GetParent, GetWindowLongW, GetWindowRect, IDC_ARROW, IDC_HAND, IDOK,
    IsWindowVisible, LoadCursorW, RegisterClassW, SendMessageW, WINDOW_EX_STYLE, WM_CTLCOLORBTN,
    WM_CTLCOLORDLG, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_ERASEBKGND,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS,
    WS_VISIBLE,
};
use windows::core::PCWSTR;

use crate::ui::d2d_text::{TextHAlign, draw_text_dwrite_px};
use crate::ui::dialogs::modern_controls::{
    OffscreenDib, install_button_subclass, install_checkbox_subclass, install_groupbox_subclass,
    install_radio_subclass, install_trackbar_subclass,
};
use crate::ui::surface_draw::{
    draw_hline, draw_icon_fan, draw_icon_sliders, draw_icon_taskbar, draw_icon_window,
    fill_rounded_rect, stroke_rounded_rect,
};
use crate::ui::theme::{
    ACCENT, ACCENT_SOFT_TEXT, BG_ACTIVE_PILL, BG_HOVER, BG_PAPER, BG_SIDEBAR, BG_SURFACE,
    BORDER_SUBTLE, DIVIDER, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, UI_FONT_FAMILY,
    apply_modern_window_chrome, paper_brush, split_colorref, surface_brush,
};
use crate::win32::{current_module, get_window_dpi, scale_dpi, to_wide};

const WM_MOUSELEAVE: u32 = 0x02A3;
const BS_TYPEMASK_U32: u32 = 0x0000_000F;
const BS_PUSHBUTTON_U32: u32 = 0x0000_0000;
const BS_DEFPUSHBUTTON_U32: u32 = 0x0000_0001;
const BS_CHECKBOX_U32: u32 = 0x0000_0002;
const BS_AUTOCHECKBOX_U32: u32 = 0x0000_0003;
const BS_RADIOBUTTON_U32: u32 = 0x0000_0004;
const BS_GROUPBOX_U32: u32 = 0x0000_0007;
const BS_AUTORADIOBUTTON_U32: u32 = 0x0000_0009;

const SIDEBAR_CLASS_NAME: &str = "TrafficMonitorWarmPaperSidebar";

/// Custom message sent by the Options sidebar to its parent when the user picks a tab.
pub const WM_SIDEBAR_SELECT: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 210;

struct SidebarState {
    parent: HWND,
    items: Vec<String>,
    active: usize,
    hovered: Option<usize>,
    tracking: bool,
}

thread_local! {
    static SIDEBARS: RefCell<HashMap<isize, SidebarState>> = RefCell::new(HashMap::new());
}

/// Apply Win11 DWM warm-paper chrome and subclass all supported child controls inside `hwnd`.
pub fn apply_modern_dialog_theme(hwnd: HWND, primary_button_ids: &[u16]) {
    apply_modern_window_chrome(hwnd);
    style_dialog_children(hwnd, primary_button_ids);
}

/// Subclass push buttons, checkboxes, radio buttons, trackbars, and groupboxes inside `hwnd`.
/// Controls inside a visible GroupBox card automatically blend against `BG_SURFACE` (`#FFFFFF`).
pub fn style_dialog_children(hwnd: HWND, primary_button_ids: &[u16]) {
    style_dialog_children_with_bg(hwnd, primary_button_ids, None);
}

/// Same as [`style_dialog_children`], but forces a specific surface background color for every
/// subclassed child control (useful for footer bars or custom pure-white card pages).
pub fn style_dialog_children_on_surface(hwnd: HWND, primary_button_ids: &[u16], bg_color: u32) {
    style_dialog_children_with_bg(hwnd, primary_button_ids, Some(bg_color));
}

fn style_dialog_children_with_bg(hwnd: HWND, primary_button_ids: &[u16], forced_bg: Option<u32>) {
    let group_rects = if forced_bg.is_none() {
        collect_visible_groupbox_rects(hwnd)
    } else {
        Vec::new()
    };

    struct EnumCtx<'a> {
        parent: HWND,
        primary_ids: &'a [u16],
        forced_bg: Option<u32>,
        group_rects: &'a [RECT],
    }

    unsafe extern "system" fn enum_proc(child: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` points to stack-allocated `EnumCtx` during synchronous `EnumChildWindows`.
        let ctx = unsafe { &*(lparam.0 as *const EnumCtx<'_>) };
        if unsafe { GetParent(child) }.ok() != Some(ctx.parent) {
            return BOOL(1);
        }
        let mut cls_buf = [0u16; 36];
        let len = unsafe { GetClassNameW(child, &mut cls_buf) } as usize;
        let cls = String::from_utf16_lossy(&cls_buf[..len]);

        let bg = ctx.forced_bg.unwrap_or_else(|| {
            if is_child_inside_any_rect(ctx.parent, child, ctx.group_rects) {
                BG_SURFACE
            } else {
                BG_PAPER
            }
        });

        if cls.eq_ignore_ascii_case("Button") {
            let style = unsafe { GetWindowLongW(child, GWL_STYLE) } as u32;
            let btype = style & BS_TYPEMASK_U32;
            match btype {
                BS_PUSHBUTTON_U32 | BS_DEFPUSHBUTTON_U32 => {
                    let ctrl_id = unsafe { GetDlgCtrlID(child) };
                    let is_primary = ctrl_id == IDOK.0
                        || ctx.primary_ids.iter().any(|&id| i32::from(id) == ctrl_id);
                    install_button_subclass(child, is_primary, bg);
                }
                BS_CHECKBOX_U32 | BS_AUTOCHECKBOX_U32 => {
                    install_checkbox_subclass(child, bg);
                }
                BS_RADIOBUTTON_U32 | BS_AUTORADIOBUTTON_U32 => {
                    install_radio_subclass(child, bg);
                }
                BS_GROUPBOX_U32 => {
                    install_groupbox_subclass(child, BG_SURFACE);
                }
                _ => {}
            }
        } else if cls.eq_ignore_ascii_case("msctls_trackbar32") {
            install_trackbar_subclass(child, bg);
        }
        BOOL(1)
    }

    let ctx = EnumCtx {
        parent: hwnd,
        primary_ids: primary_button_ids,
        forced_bg,
        group_rects: &group_rects,
    };
    // SAFETY: Enumerating direct child controls of a valid dialog HWND.
    let _ = unsafe {
        EnumChildWindows(
            hwnd,
            Some(enum_proc),
            LPARAM((&ctx as *const EnumCtx<'_>) as isize),
        )
    };
}

/// Handle `WM_CTLCOLOR*` and `WM_ERASEBKGND` for standard Warm Paper dialogs (without white cards).
pub fn handle_warm_ctlcolor(hwnd: HWND, msg: u32, wparam: WPARAM) -> Option<isize> {
    match msg {
        WM_ERASEBKGND => {
            let hdc = HDC(wparam.0 as *mut c_void);
            let mut rc = RECT::default();
            // SAFETY: Filling dialog client background with Warm Paper brush.
            unsafe {
                if GetClientRect(hwnd, &mut rc).is_ok() {
                    let _ = FillRect(hdc, &rc, paper_brush());
                    return Some(1);
                }
            }
            None
        }
        WM_CTLCOLORDLG => Some(paper_brush().0 as isize),
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = HDC(wparam.0 as *mut c_void);
            // SAFETY: Configuring transparent warm-paper text rendering on dialog controls.
            unsafe {
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, COLORREF(TEXT_PRIMARY));
            }
            Some(paper_brush().0 as isize)
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let hdc = HDC(wparam.0 as *mut c_void);
            // SAFETY: Pure white surface with deep charcoal text for inputs and lists.
            unsafe {
                SetBkColor(hdc, COLORREF(BG_SURFACE));
                SetTextColor(hdc, COLORREF(TEXT_PRIMARY));
            }
            Some(surface_brush().0 as isize)
        }
        _ => None,
    }
}

/// Handle `WM_CTLCOLOR*` and `WM_ERASEBKGND` for card-backed settings pages: paints anti-aliased
/// pure-white rounded cards behind every visible `BS_GROUPBOX` and automatically returns the
/// matching surface brush for controls inside those cards.
pub fn handle_warm_ctlcolor_cards(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<isize> {
    match msg {
        WM_ERASEBKGND => {
            let hdc = HDC(wparam.0 as *mut c_void);
            paint_warm_card_backdrop(hwnd, hdc);
            Some(1)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = HDC(wparam.0 as *mut c_void);
            let child = HWND(lparam.0 as *mut c_void);
            let inside_card = if !child.0.is_null() {
                let groups = collect_visible_groupbox_rects(hwnd);
                is_child_inside_any_rect(hwnd, child, &groups)
            } else {
                false
            };
            unsafe {
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, COLORREF(TEXT_PRIMARY));
            }
            if inside_card {
                Some(surface_brush().0 as isize)
            } else {
                Some(paper_brush().0 as isize)
            }
        }
        _ => handle_warm_ctlcolor(hwnd, msg, wparam),
    }
}

fn paint_warm_card_backdrop(hwnd: HWND, hdc: HDC) {
    let mut rc = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
        return;
    }
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    let groups = collect_visible_groupbox_rects(hwnd);
    if groups.is_empty() {
        let _ = unsafe { FillRect(hdc, &rc, paper_brush()) };
        return;
    }
    if let Some(mut dib) = OffscreenDib::new(hdc, w, h) {
        let dpi = get_window_dpi(hwnd);
        let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
        let radius = f(10.0);

        dib.fill_solid(BG_PAPER);
        let buf = dib.pixels_mut();
        for gr in groups {
            let x0 = (gr.left as f32).max(0.5);
            let y0 = (gr.top as f32).max(0.5);
            let x1 = (gr.right as f32).min(w as f32 - 0.5);
            let y1 = (gr.bottom as f32).min(h as f32 - 0.5);
            if x1 - x0 > 12.0 && y1 - y0 > 12.0 {
                fill_rounded_rect(buf, w, h, x0, y0, x1, y1, radius, BG_SURFACE, 255);
                stroke_rounded_rect(
                    buf,
                    w,
                    h,
                    x0,
                    y0,
                    x1,
                    y1,
                    radius,
                    f(1.0),
                    BORDER_SUBTLE,
                    255,
                );
            }
        }
        dib.blit(hdc);
    } else {
        let _ = unsafe { FillRect(hdc, &rc, paper_brush()) };
    }
}

fn collect_visible_groupbox_rects(parent: HWND) -> Vec<RECT> {
    struct Ctx<'a> {
        parent: HWND,
        out: &'a mut Vec<RECT>,
    }

    unsafe extern "system" fn enum_cb(child: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut Ctx<'_>) };
        if unsafe { GetParent(child) }.ok() != Some(ctx.parent)
            || !unsafe { IsWindowVisible(child) }.as_bool()
        {
            return BOOL(1);
        }
        let mut cls_buf = [0u16; 24];
        let len = unsafe { GetClassNameW(child, &mut cls_buf) } as usize;
        let cls = String::from_utf16_lossy(&cls_buf[..len]);
        if cls.eq_ignore_ascii_case("Button") {
            let style = unsafe { GetWindowLongW(child, GWL_STYLE) } as u32;
            if (style & BS_TYPEMASK_U32) == BS_GROUPBOX_U32
                && let Some(rc) = child_rect_in_parent(ctx.parent, child)
            {
                ctx.out.push(rc);
            }
        }
        BOOL(1)
    }

    let mut out = Vec::new();
    let mut ctx = Ctx {
        parent,
        out: &mut out,
    };
    let _ = unsafe {
        EnumChildWindows(
            parent,
            Some(enum_cb),
            LPARAM((&mut ctx as *mut Ctx<'_>) as isize),
        )
    };
    out
}

fn child_rect_in_parent(parent: HWND, child: HWND) -> Option<RECT> {
    let mut wr = RECT::default();
    if unsafe { GetWindowRect(child, &mut wr) }.is_err() {
        return None;
    }
    let mut tl = POINT {
        x: wr.left,
        y: wr.top,
    };
    let mut br = POINT {
        x: wr.right,
        y: wr.bottom,
    };
    unsafe {
        let _ = ScreenToClient(parent, &mut tl);
        let _ = ScreenToClient(parent, &mut br);
    }
    Some(RECT {
        left: tl.x,
        top: tl.y,
        right: br.x,
        bottom: br.y,
    })
}

fn is_child_inside_any_rect(parent: HWND, child: HWND, rects: &[RECT]) -> bool {
    if rects.is_empty() {
        return false;
    }
    let Some(cr) = child_rect_in_parent(parent, child) else {
        return false;
    };
    let cx = (cr.left + cr.right) / 2;
    let cy = (cr.top + cr.bottom) / 2;
    rects.iter().any(|r| {
        cx >= r.left
            && cx <= r.right
            && cy >= r.top
            && cy <= r.bottom
            && !(cr.left == r.left
                && cr.top == r.top
                && cr.right == r.right
                && cr.bottom == r.bottom)
    })
}

// --- Options Window Header & Footer Chrome ---

/// Paint the Options dialog's right-side page header (title + subtitle) and pure-white footer bar.
pub fn paint_options_chrome(
    hwnd: HWND,
    sidebar_w: i32,
    header_h: i32,
    footer_h: i32,
    title: &str,
    subtitle: &str,
) {
    let mut ps = PAINTSTRUCT::default();
    let mut rc = RECT::default();
    // SAFETY: Standard BeginPaint / EndPaint cycle on the Options parent dialog.
    unsafe {
        let dc = BeginPaint(hwnd, &mut ps);
        if GetClientRect(hwnd, &mut rc).is_ok() {
            let cw = rc.right - rc.left;
            let ch = rc.bottom - rc.top;
            let right_w = (cw - sidebar_w).max(0);
            let dpi = get_window_dpi(hwnd);
            let s = |px: i32| scale_dpi(px, dpi);
            let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;

            if right_w > 0
                && header_h > 0
                && let Some(mut dib) = OffscreenDib::new(dc, right_w, header_h)
            {
                dib.fill_solid(BG_PAPER);
                let title_rc = RECT {
                    left: s(18),
                    top: s(9),
                    right: (right_w - s(16)).max(s(40)),
                    bottom: s(32),
                };
                let _ = draw_text_dwrite_px(
                    dib.pixels_mut(),
                    right_w,
                    header_h,
                    UI_FONT_FAMILY,
                    f(16.5),
                    700,
                    title,
                    title_rc,
                    TEXT_PRIMARY,
                    TextHAlign::Left,
                );
                let sub_rc = RECT {
                    left: s(18),
                    top: s(31),
                    right: (right_w - s(16)).max(s(40)),
                    bottom: header_h - s(4),
                };
                let _ = draw_text_dwrite_px(
                    dib.pixels_mut(),
                    right_w,
                    header_h,
                    UI_FONT_FAMILY,
                    f(11.2),
                    400,
                    subtitle,
                    sub_rc,
                    TEXT_MUTED,
                    TextHAlign::Left,
                );
                draw_hline(
                    dib.pixels_mut(),
                    right_w,
                    header_h,
                    0,
                    right_w,
                    header_h - 1,
                    1,
                    DIVIDER,
                    255,
                );
                dib.blit_at(dc, sidebar_w, 0);
            }

            let footer_y = (ch - footer_h).max(header_h);
            let actual_fh = (ch - footer_y).max(0);
            if right_w > 0
                && actual_fh > 0
                && let Some(mut dib) = OffscreenDib::new(dc, right_w, actual_fh)
            {
                dib.fill_solid(BG_SURFACE);
                draw_hline(
                    dib.pixels_mut(),
                    right_w,
                    actual_fh,
                    0,
                    right_w,
                    0,
                    1,
                    BORDER_SUBTLE,
                    255,
                );
                dib.blit_at(dc, sidebar_w, footer_y);
            }
        }
        let _ = EndPaint(hwnd, &ps);
    }
}

// --- Options Left Sidebar Navigation ---

/// Create a Warm Paper left navigation rail child window for the Options dialog.
pub fn create_options_sidebar(parent: HWND, items: Vec<String>, initial_active: usize) -> HWND {
    let hinst = current_module();
    let cls_w = to_wide(SIDEBAR_CLASS_NAME);
    let wc = WNDCLASSW {
        lpfnWndProc: Some(sidebar_wnd_proc),
        hInstance: hinst.into(),
        // SAFETY: Loading standard arrow cursor.
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: PCWSTR(cls_w.as_ptr()),
        ..Default::default()
    };
    // SAFETY: Registering sidebar child window class (idempotent).
    unsafe {
        let _ = RegisterClassW(&wc);
    }

    // SAFETY: Creating child sidebar window inside the Options dialog.
    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(cls_w.as_ptr()),
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            0,
            0,
            184,
            300,
            parent,
            None,
            hinst,
            None,
        )
    }) else {
        return HWND::default();
    };

    let active = initial_active.min(items.len().saturating_sub(1));
    SIDEBARS.with(|map| {
        if let Ok(mut guard) = map.try_borrow_mut() {
            guard.insert(
                hwnd.0 as isize,
                SidebarState {
                    parent,
                    items,
                    active,
                    hovered: None,
                    tracking: false,
                },
            );
        }
    });
    hwnd
}

pub fn set_sidebar_active(sidebar: HWND, active: usize) {
    if sidebar.0.is_null() {
        return;
    }
    SIDEBARS.with(|map| {
        if let Ok(mut guard) = map.try_borrow_mut()
            && let Some(st) = guard.get_mut(&(sidebar.0 as isize))
        {
            st.active = active.min(st.items.len().saturating_sub(1));
        }
    });
    // SAFETY: Triggering repaint of the sidebar after active tab changed.
    let _ = unsafe { InvalidateRect(sidebar, None, false) };
}

fn sidebar_hit_test(hwnd: HWND, y: i32, count: usize) -> Option<usize> {
    let dpi = get_window_dpi(hwnd);
    let top = scale_dpi(72, dpi);
    let item_h = scale_dpi(40, dpi);
    let gap = scale_dpi(5, dpi);
    let stride = item_h + gap;
    if y < top {
        return None;
    }
    let idx = ((y - top) / stride) as usize;
    let offset_in_slot = (y - top) % stride;
    if idx < count && offset_in_slot < item_h {
        Some(idx)
    } else {
        None
    }
}

unsafe extern "system" fn sidebar_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let key = hwnd.0 as isize;
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let (needs_track, changed, has_hit) = SIDEBARS.with(|map| {
                if let Ok(mut guard) = map.try_borrow_mut()
                    && let Some(st) = guard.get_mut(&key)
                {
                    let hit = sidebar_hit_test(hwnd, y, st.items.len());
                    let changed = hit != st.hovered;
                    st.hovered = hit;
                    let need = !st.tracking;
                    st.tracking = true;
                    (need, changed, hit.is_some())
                } else {
                    (false, false, false)
                }
            });
            if needs_track {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = unsafe { TrackMouseEvent(&mut tme) };
            }
            if has_hit && let Ok(cur) = unsafe { LoadCursorW(None, IDC_HAND) } {
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::SetCursor(cur);
                }
            }
            if changed {
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            let changed = SIDEBARS.with(|map| {
                if let Ok(mut guard) = map.try_borrow_mut()
                    && let Some(st) = guard.get_mut(&key)
                {
                    st.tracking = false;
                    let c = st.hovered.is_some();
                    st.hovered = None;
                    c
                } else {
                    false
                }
            });
            if changed {
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let selected = SIDEBARS.with(|map| {
                let mut guard = map.try_borrow_mut().ok()?;
                let st = guard.get_mut(&key)?;
                let idx = sidebar_hit_test(hwnd, y, st.items.len())?;
                st.active = idx;
                Some((st.parent, idx))
            });
            if let Some((parent, idx)) = selected {
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                // SAFETY: Notifying parent Options dialog of newly selected sidebar tab.
                let _ = unsafe { SendMessageW(parent, WM_SIDEBAR_SELECT, WPARAM(idx), LPARAM(0)) };
            }
            LRESULT(0)
        }
        WM_PAINT => {
            paint_sidebar(hwnd);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            SIDEBARS.with(|map| {
                if let Ok(mut guard) = map.try_borrow_mut() {
                    guard.remove(&key);
                }
            });
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn paint_sidebar(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let mut rc = RECT::default();
    // SAFETY: Standard BeginPaint / EndPaint cycle for custom sidebar window.
    unsafe {
        let dc = BeginPaint(hwnd, &mut ps);
        if GetClientRect(hwnd, &mut rc).is_ok() {
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            if let Some(mut dib) = OffscreenDib::new(dc, w, h) {
                let dpi = get_window_dpi(hwnd);
                let s = |px: i32| scale_dpi(px, dpi);
                let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;

                dib.fill_solid(BG_SIDEBAR);

                // 1px warm right vertical edge divider
                {
                    let buf = dib.pixels_mut();
                    let (r, g, b) = split_colorref(BORDER_SUBTLE);
                    for py in 0..h {
                        let idx = ((py * w + (w - 1).max(0)) * 4) as usize;
                        if idx + 3 < buf.len() {
                            buf[idx] = b;
                            buf[idx + 1] = g;
                            buf[idx + 2] = r;
                            buf[idx + 3] = 255;
                        }
                    }
                }

                // Brand mark + title block at top of sidebar
                fill_rounded_rect(
                    dib.pixels_mut(),
                    w,
                    h,
                    f(14.0),
                    f(16.0),
                    f(22.0),
                    f(46.0),
                    f(4.0),
                    ACCENT,
                    255,
                );
                let brand_rc = RECT {
                    left: s(30),
                    top: s(13),
                    right: (w - s(10)).max(s(40)),
                    bottom: s(33),
                };
                let _ = draw_text_dwrite_px(
                    dib.pixels_mut(),
                    w,
                    h,
                    UI_FONT_FAMILY,
                    f(14.0),
                    700,
                    "TrafficMonitor",
                    brand_rc,
                    TEXT_PRIMARY,
                    TextHAlign::Left,
                );
                let sub_rc = RECT {
                    left: s(30),
                    top: s(32),
                    right: (w - s(10)).max(s(40)),
                    bottom: s(48),
                };
                let _ = draw_text_dwrite_px(
                    dib.pixels_mut(),
                    w,
                    h,
                    UI_FONT_FAMILY,
                    f(10.5),
                    500,
                    "ECC Fan Control",
                    sub_rc,
                    TEXT_MUTED,
                    TextHAlign::Left,
                );
                draw_hline(
                    dib.pixels_mut(),
                    w,
                    h,
                    s(14),
                    (w - s(14)).max(s(20)),
                    s(58),
                    1,
                    BORDER_SUBTLE,
                    210,
                );

                // Navigation items
                let items_snap = SIDEBARS.with(|map| {
                    map.try_borrow().ok().and_then(|g| {
                        g.get(&(hwnd.0 as isize))
                            .map(|st| (st.items.clone(), st.active, st.hovered))
                    })
                });
                if let Some((items, active, hovered)) = items_snap {
                    let top_start = s(72);
                    let item_h = s(40);
                    let gap = s(5);
                    let pad_x = s(10);
                    let pill_r = f(9.0);

                    for (idx, title) in items.iter().enumerate() {
                        let y0 = top_start + (idx as i32) * (item_h + gap);
                        let y1 = y0 + item_h;
                        let is_active = idx == active;
                        let is_hovered = hovered == Some(idx);

                        if is_active {
                            let buf = dib.pixels_mut();
                            fill_rounded_rect(
                                buf,
                                w,
                                h,
                                pad_x as f32,
                                y0 as f32,
                                (w - pad_x) as f32,
                                y1 as f32,
                                pill_r,
                                BG_ACTIVE_PILL,
                                255,
                            );
                            fill_rounded_rect(
                                buf,
                                w,
                                h,
                                (pad_x + s(4)) as f32,
                                (y0 + s(10)) as f32,
                                (pad_x + s(7)) as f32,
                                (y1 - s(10)) as f32,
                                f(1.5),
                                ACCENT,
                                255,
                            );
                        } else if is_hovered {
                            fill_rounded_rect(
                                dib.pixels_mut(),
                                w,
                                h,
                                pad_x as f32,
                                y0 as f32,
                                (w - pad_x) as f32,
                                y1 as f32,
                                pill_r,
                                BG_HOVER,
                                255,
                            );
                        }

                        let icon_col = if is_active { ACCENT } else { TEXT_SECONDARY };
                        let icon_cx = (pad_x + s(21)) as f32;
                        let icon_cy = ((y0 + y1) as f32) * 0.5;
                        let icon_sz = f(14.5);
                        match idx {
                            0 => draw_icon_window(
                                dib.pixels_mut(),
                                w,
                                h,
                                icon_cx,
                                icon_cy,
                                icon_sz,
                                icon_col,
                            ),
                            1 => draw_icon_taskbar(
                                dib.pixels_mut(),
                                w,
                                h,
                                icon_cx,
                                icon_cy,
                                icon_sz,
                                icon_col,
                            ),
                            2 => draw_icon_sliders(
                                dib.pixels_mut(),
                                w,
                                h,
                                icon_cx,
                                icon_cy,
                                icon_sz,
                                icon_col,
                            ),
                            _ => draw_icon_fan(
                                dib.pixels_mut(),
                                w,
                                h,
                                icon_cx,
                                icon_cy,
                                icon_sz,
                                icon_col,
                            ),
                        }

                        let text_col = if is_active {
                            ACCENT_SOFT_TEXT
                        } else {
                            TEXT_PRIMARY
                        };
                        let weight = if is_active { 600 } else { 400 };
                        let tr = RECT {
                            left: pad_x + s(35),
                            top: y0,
                            right: (w - pad_x - s(6)).max(pad_x + s(44)),
                            bottom: y1,
                        };
                        let _ = draw_text_dwrite_px(
                            dib.pixels_mut(),
                            w,
                            h,
                            UI_FONT_FAMILY,
                            f(12.8),
                            weight,
                            title,
                            tr,
                            text_col,
                            TextHAlign::Left,
                        );
                    }
                }

                // Subtle bottom footer inside sidebar
                if h > s(260) {
                    let fy = h - s(36);
                    draw_hline(
                        dib.pixels_mut(),
                        w,
                        h,
                        s(14),
                        (w - s(14)).max(s(20)),
                        fy,
                        1,
                        BORDER_SUBTLE,
                        180,
                    );
                    let foot_rc = RECT {
                        left: s(16),
                        top: fy + s(6),
                        right: (w - s(12)).max(s(24)),
                        bottom: h - s(6),
                    };
                    let _ = draw_text_dwrite_px(
                        dib.pixels_mut(),
                        w,
                        h,
                        UI_FONT_FAMILY,
                        f(10.5),
                        400,
                        "PawnIO EC · QNLXS / NL5",
                        foot_rc,
                        TEXT_MUTED,
                        TextHAlign::Left,
                    );
                }

                dib.blit(dc);
            }
        }
        let _ = EndPaint(hwnd, &ps);
    }
}
