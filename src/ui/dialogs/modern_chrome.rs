//! Warm Paper & Terracotta Win32 dialog chrome, rounded anti-aliased push buttons,
//! clean outlined GroupBox cards, and Options left sidebar navigation.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;

use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection,
    CreatePen, DIB_RGB_COLORS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, FillRect, GetStockObject, HBITMAP, HDC, HFONT, HGDIOBJ,
    InvalidateRect, NULL_BRUSH, PAINTSTRUCT, PS_SOLID, RoundRect, SRCCOPY, SelectObject,
    SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    IsWindowEnabled, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, EnumChildWindows, GWL_STYLE, GWLP_WNDPROC,
    GetClassNameW, GetClientRect, GetDlgCtrlID, GetParent, GetWindowLongW, GetWindowTextW,
    IDC_ARROW, IDC_HAND, IDOK, LoadCursorW, RegisterClassW, SendMessageW, SetWindowLongPtrW,
    WINDOW_EX_STYLE, WM_CTLCOLORBTN, WM_CTLCOLORDLG, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX,
    WM_CTLCOLORSTATIC, WM_ENABLE, WM_ERASEBKGND, WM_GETFONT, WM_KILLFOCUS, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WM_SETFOCUS, WNDCLASSW, WNDPROC, WS_CHILD,
    WS_CLIPSIBLINGS, WS_VISIBLE,
};
use windows::core::PCWSTR;

use crate::ui::d2d_text::{TextHAlign, draw_text_dwrite_px};
use crate::ui::surface_draw::{draw_hline, fill_rounded_rect, stroke_rounded_rect};
use crate::ui::theme::{
    ACCENT, ACCENT_HOVER, ACCENT_SOFT_TEXT, BG_ACTIVE_PILL, BG_HOVER, BG_PAPER, BG_SIDEBAR,
    BG_SURFACE, BORDER_STRONG, BORDER_SUBTLE, TEXT_MUTED, TEXT_ON_ACCENT, TEXT_PRIMARY,
    TEXT_SECONDARY, UI_FONT_FAMILY, apply_modern_window_chrome, paper_brush, split_colorref,
    surface_brush,
};
use crate::win32::{current_module, get_window_dpi, scale_dpi, to_wide};

const WM_MOUSELEAVE: u32 = 0x02A3;
const BS_TYPEMASK_U32: u32 = 0x0000_000F;
const BS_PUSHBUTTON_U32: u32 = 0x0000_0000;
const BS_DEFPUSHBUTTON_U32: u32 = 0x0000_0001;
const BS_GROUPBOX_U32: u32 = 0x0000_0007;

const SIDEBAR_CLASS_NAME: &str = "TrafficMonitorWarmPaperSidebar";

/// Custom message sent by the Options sidebar to its parent when the user picks a tab.
pub const WM_SIDEBAR_SELECT: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 210;

struct ButtonSubState {
    orig_proc: WNDPROC,
    primary: bool,
    hovered: bool,
    pressed: bool,
    tracking: bool,
}

struct GroupBoxSubState {
    orig_proc: WNDPROC,
}

struct SidebarState {
    parent: HWND,
    items: Vec<String>,
    active: usize,
    hovered: Option<usize>,
    tracking: bool,
}

thread_local! {
    static BUTTON_SUBS: RefCell<HashMap<isize, ButtonSubState>> = RefCell::new(HashMap::new());
    static GROUPBOX_SUBS: RefCell<HashMap<isize, GroupBoxSubState>> = RefCell::new(HashMap::new());
    static SIDEBARS: RefCell<HashMap<isize, SidebarState>> = RefCell::new(HashMap::new());
}

/// Apply Win11 DWM warm-paper chrome and subclass push buttons & groupboxes inside `hwnd`.
pub fn apply_modern_dialog_theme(hwnd: HWND, primary_button_ids: &[u16]) {
    apply_modern_window_chrome(hwnd);
    style_dialog_children(hwnd, primary_button_ids);
}

/// Subclass push buttons and groupboxes that are direct children of `hwnd`.
pub fn style_dialog_children(hwnd: HWND, primary_button_ids: &[u16]) {
    struct EnumCtx<'a> {
        parent: HWND,
        primary_ids: &'a [u16],
    }

    unsafe extern "system" fn enum_proc(child: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` points to stack-allocated `EnumCtx` during synchronous `EnumChildWindows`.
        let ctx = unsafe { &*(lparam.0 as *const EnumCtx<'_>) };
        if unsafe { GetParent(child) }.ok() != Some(ctx.parent) {
            return BOOL(1);
        }
        let mut cls_buf = [0u16; 32];
        // SAFETY: Reading Win32 window class name into stack buffer.
        let len = unsafe { GetClassNameW(child, &mut cls_buf) } as usize;
        let cls = String::from_utf16_lossy(&cls_buf[..len]);
        if cls.eq_ignore_ascii_case("Button") {
            // SAFETY: Querying button style bits.
            let style = unsafe { GetWindowLongW(child, GWL_STYLE) } as u32;
            let btype = style & BS_TYPEMASK_U32;
            if btype == BS_PUSHBUTTON_U32 || btype == BS_DEFPUSHBUTTON_U32 {
                // SAFETY: Reading control ID.
                let ctrl_id = unsafe { GetDlgCtrlID(child) };
                let is_primary =
                    ctrl_id == IDOK.0 || ctx.primary_ids.iter().any(|&id| i32::from(id) == ctrl_id);
                install_button_subclass(child, is_primary);
            } else if btype == BS_GROUPBOX_U32 {
                install_groupbox_subclass(child);
            }
        }
        BOOL(1)
    }

    let ctx = EnumCtx {
        parent: hwnd,
        primary_ids: primary_button_ids,
    };
    // SAFETY: Enumerating child controls of a valid dialog HWND.
    let _ = unsafe {
        EnumChildWindows(
            hwnd,
            Some(enum_proc),
            LPARAM((&ctx as *const EnumCtx<'_>) as isize),
        )
    };
}

/// Handle `WM_CTLCOLOR*` and `WM_ERASEBKGND` to give any RC dialog the Warm Paper surface palette.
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

fn install_button_subclass(ctrl: HWND, primary: bool) {
    let key = ctrl.0 as isize;
    let already = BUTTON_SUBS.with(|map| map.borrow().contains_key(&key));
    if already {
        return;
    }
    // SAFETY: Replacing button WndProc with our anti-aliased rounded button proc.
    let prev =
        unsafe { SetWindowLongPtrW(ctrl, GWLP_WNDPROC, modern_button_proc as *const () as isize) };
    if prev == 0 {
        return;
    }
    // SAFETY: `prev` is the valid previous WNDPROC pointer returned by SetWindowLongPtrW.
    let orig_proc = unsafe { std::mem::transmute::<isize, WNDPROC>(prev) };
    BUTTON_SUBS.with(|map| {
        map.borrow_mut().insert(
            key,
            ButtonSubState {
                orig_proc,
                primary,
                hovered: false,
                pressed: false,
                tracking: false,
            },
        );
    });
}

fn install_groupbox_subclass(ctrl: HWND) {
    let key = ctrl.0 as isize;
    let already = GROUPBOX_SUBS.with(|map| map.borrow().contains_key(&key));
    if already {
        return;
    }
    // SAFETY: Replacing GroupBox WndProc with our clean rounded-card outline proc.
    let prev = unsafe {
        SetWindowLongPtrW(
            ctrl,
            GWLP_WNDPROC,
            modern_groupbox_proc as *const () as isize,
        )
    };
    if prev == 0 {
        return;
    }
    // SAFETY: `prev` is the valid previous WNDPROC pointer returned by SetWindowLongPtrW.
    let orig_proc = unsafe { std::mem::transmute::<isize, WNDPROC>(prev) };
    GROUPBOX_SUBS.with(|map| {
        map.borrow_mut().insert(key, GroupBoxSubState { orig_proc });
    });
}

unsafe extern "system" fn modern_button_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let key = hwnd.0 as isize;
    let orig_proc = BUTTON_SUBS.with(|map| map.borrow().get(&key).map(|s| s.orig_proc));
    let Some(orig) = orig_proc else {
        // SAFETY: Fallback to DefWindowProcW if subclass state was already removed.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let needs_track = BUTTON_SUBS.with(|map| {
                if let Some(st) = map.borrow_mut().get_mut(&key) {
                    let changed = !st.hovered;
                    st.hovered = true;
                    let need = !st.tracking;
                    st.tracking = true;
                    (need, changed)
                } else {
                    (false, false)
                }
            });
            if needs_track.0 {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: Tracking mouse leave for button hover state.
                let _ = unsafe { TrackMouseEvent(&mut tme) };
            }
            if needs_track.1 {
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
            }
            // SAFETY: Forwarding message to original button WndProc.
            unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) }
        }
        WM_MOUSELEAVE => {
            BUTTON_SUBS.with(|map| {
                if let Some(st) = map.borrow_mut().get_mut(&key) {
                    st.hovered = false;
                    st.pressed = false;
                    st.tracking = false;
                }
            });
            let _ = unsafe { InvalidateRect(hwnd, None, false) };
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            BUTTON_SUBS.with(|map| {
                if let Some(st) = map.borrow_mut().get_mut(&key) {
                    st.pressed = true;
                }
            });
            let res = unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) };
            let _ = unsafe { InvalidateRect(hwnd, None, false) };
            res
        }
        WM_LBUTTONUP | WM_ENABLE | WM_SETFOCUS | WM_KILLFOCUS => {
            if msg == WM_LBUTTONUP {
                BUTTON_SUBS.with(|map| {
                    if let Some(st) = map.borrow_mut().get_mut(&key) {
                        st.pressed = false;
                    }
                });
            }
            let res = unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) };
            let _ = unsafe { InvalidateRect(hwnd, None, false) };
            res
        }
        WM_PAINT => {
            let (primary, hovered, pressed) = BUTTON_SUBS
                .with(|map| {
                    map.borrow()
                        .get(&key)
                        .map(|s| (s.primary, s.hovered, s.pressed))
                })
                .unwrap_or((false, false, false));
            paint_modern_button(hwnd, primary, hovered, pressed);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            BUTTON_SUBS.with(|map| {
                map.borrow_mut().remove(&key);
            });
            // SAFETY: Restoring original WndProc before destruction completes.
            unsafe {
                let orig_addr = std::mem::transmute::<WNDPROC, isize>(orig);
                SetWindowLongPtrW(hwnd, GWLP_WNDPROC, orig_addr);
                CallWindowProcW(orig, hwnd, msg, wparam, lparam)
            }
        }
        // SAFETY: Forwarding all other messages to original button WndProc.
        _ => unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) },
    }
}

fn paint_modern_button(hwnd: HWND, primary: bool, hovered: bool, pressed: bool) {
    let mut ps = PAINTSTRUCT::default();
    let mut rc = RECT::default();
    // SAFETY: Standard BeginPaint / EndPaint cycle on valid button HWND.
    unsafe {
        let dc = BeginPaint(hwnd, &mut ps);
        if GetClientRect(hwnd, &mut rc).is_ok() {
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            if let Some(mut dib) = OffscreenDib::new(dc, w, h) {
                let dpi = get_window_dpi(hwnd);
                let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
                let enabled = IsWindowEnabled(hwnd).as_bool();

                dib.fill_solid(BG_PAPER);

                let (fill_col, border_col, text_col) = if !enabled {
                    (BG_SIDEBAR, BORDER_SUBTLE, TEXT_MUTED)
                } else if primary {
                    let bg = if pressed || hovered {
                        ACCENT_HOVER
                    } else {
                        ACCENT
                    };
                    (bg, bg, TEXT_ON_ACCENT)
                } else if pressed {
                    (BG_ACTIVE_PILL, ACCENT, ACCENT_SOFT_TEXT)
                } else if hovered {
                    (BG_HOVER, BORDER_STRONG, TEXT_PRIMARY)
                } else {
                    (BG_SURFACE, BORDER_STRONG, TEXT_PRIMARY)
                };

                let radius = f(7.0).min((h as f32) * 0.45);
                let buf = dib.pixels_mut();
                fill_rounded_rect(
                    buf,
                    w,
                    h,
                    0.5,
                    0.5,
                    (w as f32) - 0.5,
                    (h as f32) - 0.5,
                    radius,
                    fill_col,
                    255,
                );
                if !primary || !enabled {
                    stroke_rounded_rect(
                        buf,
                        w,
                        h,
                        0.5,
                        0.5,
                        (w as f32) - 0.5,
                        (h as f32) - 0.5,
                        radius,
                        f(1.0),
                        border_col,
                        255,
                    );
                }

                let mut text_buf = [0u16; 128];
                let len = GetWindowTextW(hwnd, &mut text_buf) as usize;
                if len > 0 {
                    let raw = String::from_utf16_lossy(&text_buf[..len]);
                    let label = strip_btn_amp(&raw);
                    let font_px = f(12.0).min((h as f32) * 0.58).max(10.0);
                    let weight = if primary { 600 } else { 500 };
                    let text_rc = RECT {
                        left: scale_dpi(4, dpi),
                        top: 0,
                        right: (w - scale_dpi(4, dpi)).max(scale_dpi(6, dpi)),
                        bottom: h,
                    };
                    let _ = draw_text_dwrite_px(
                        dib.pixels_mut(),
                        w,
                        h,
                        UI_FONT_FAMILY,
                        font_px,
                        weight,
                        &label,
                        text_rc,
                        text_col,
                        TextHAlign::Center,
                    );
                }
                dib.blit(dc);
            }
        }
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn modern_groupbox_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let key = hwnd.0 as isize;
    let orig_proc = GROUPBOX_SUBS.with(|map| map.borrow().get(&key).map(|s| s.orig_proc));
    let Some(orig) = orig_proc else {
        // SAFETY: Fallback if subclass entry was already removed.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint_modern_groupbox(hwnd);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            GROUPBOX_SUBS.with(|map| {
                map.borrow_mut().remove(&key);
            });
            // SAFETY: Restoring original GroupBox WndProc on destroy.
            unsafe {
                let orig_addr = std::mem::transmute::<WNDPROC, isize>(orig);
                SetWindowLongPtrW(hwnd, GWLP_WNDPROC, orig_addr);
                CallWindowProcW(orig, hwnd, msg, wparam, lparam)
            }
        }
        // SAFETY: Forwarding all non-paint messages to original GroupBox WndProc.
        _ => unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) },
    }
}

fn paint_modern_groupbox(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let mut rc = RECT::default();
    // SAFETY: Stroking clean rounded border with NULL_BRUSH so sibling controls inside are untouched.
    unsafe {
        let dc = BeginPaint(hwnd, &mut ps);
        if GetClientRect(hwnd, &mut rc).is_ok() {
            let dpi = get_window_dpi(hwnd);
            let top_offset = scale_dpi(7, dpi);
            let corner = scale_dpi(12, dpi);
            let pen = CreatePen(PS_SOLID, 1, COLORREF(BORDER_SUBTLE));
            let old_pen = SelectObject(dc, pen);
            let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
            let _ = RoundRect(
                dc,
                rc.left,
                rc.top + top_offset,
                rc.right,
                rc.bottom,
                corner,
                corner,
            );
            SelectObject(dc, old_brush);
            SelectObject(dc, old_pen);
            let _ = DeleteObject(pen);

            let mut text_buf = [0u16; 128];
            let len = GetWindowTextW(hwnd, &mut text_buf) as usize;
            if len > 0 {
                let raw_font = SendMessageW(hwnd, WM_GETFONT, WPARAM(0), LPARAM(0)).0;
                let hfont = HFONT(raw_font as *mut c_void);
                let old_font = if !hfont.0.is_null() {
                    Some(SelectObject(dc, hfont))
                } else {
                    None
                };

                let mut label_w = Vec::with_capacity(len + 2);
                label_w.push(u16::from(b' '));
                label_w.extend_from_slice(&text_buf[..len]);
                label_w.push(u16::from(b' '));

                SetBkMode(dc, windows::Win32::Graphics::Gdi::OPAQUE);
                SetBkColor(dc, COLORREF(BG_PAPER));
                SetTextColor(dc, COLORREF(TEXT_SECONDARY));
                let mut tr = RECT {
                    left: rc.left + scale_dpi(10, dpi),
                    top: rc.top,
                    right: (rc.right - scale_dpi(10, dpi)).max(rc.left + scale_dpi(16, dpi)),
                    bottom: rc.top + scale_dpi(16, dpi),
                };
                let _ = DrawTextW(
                    dc,
                    &mut label_w,
                    &mut tr,
                    DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                );

                if let Some(of) = old_font {
                    SelectObject(dc, of);
                }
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
            160,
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
        map.borrow_mut().insert(
            hwnd.0 as isize,
            SidebarState {
                parent,
                items,
                active,
                hovered: None,
                tracking: false,
            },
        );
    });
    hwnd
}

pub fn set_sidebar_active(sidebar: HWND, active: usize) {
    if sidebar.0.is_null() {
        return;
    }
    SIDEBARS.with(|map| {
        if let Some(st) = map.borrow_mut().get_mut(&(sidebar.0 as isize)) {
            st.active = active.min(st.items.len().saturating_sub(1));
        }
    });
    // SAFETY: Triggering repaint of the sidebar after active tab changed.
    let _ = unsafe { InvalidateRect(sidebar, None, false) };
}

fn sidebar_hit_test(hwnd: HWND, y: i32, count: usize) -> Option<usize> {
    let dpi = get_window_dpi(hwnd);
    let top = scale_dpi(46, dpi);
    let item_h = scale_dpi(38, dpi);
    let gap = scale_dpi(4, dpi);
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
                if let Some(st) = map.borrow_mut().get_mut(&key) {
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
                if let Some(st) = map.borrow_mut().get_mut(&key) {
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
                let mut guard = map.borrow_mut();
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
                map.borrow_mut().remove(&key);
            });
            // SAFETY: Default cleanup.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        // SAFETY: Standard fallback window procedure.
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

                // Subtle 1px warm vertical divider on right edge
                {
                    let buf = dib.pixels_mut();
                    for py in 0..h {
                        let idx = ((py * w + (w - 1).max(0)) * 4) as usize;
                        if idx + 3 < buf.len() {
                            let (r, g, b) = split_colorref(BORDER_SUBTLE);
                            buf[idx] = b;
                            buf[idx + 1] = g;
                            buf[idx + 2] = r;
                            buf[idx + 3] = 255;
                        }
                    }
                }

                // Header label at top of rail
                let header_rc = RECT {
                    left: s(16),
                    top: s(14),
                    right: (w - s(12)).max(s(20)),
                    bottom: s(34),
                };
                let _ = draw_text_dwrite_px(
                    dib.pixels_mut(),
                    w,
                    h,
                    UI_FONT_FAMILY,
                    f(11.5),
                    600,
                    "选项设置",
                    header_rc,
                    TEXT_MUTED,
                    TextHAlign::Left,
                );
                draw_hline(
                    dib.pixels_mut(),
                    w,
                    h,
                    s(14),
                    (w - s(14)).max(s(20)),
                    s(38),
                    1,
                    BORDER_SUBTLE,
                    190,
                );

                SIDEBARS.with(|map| {
                    let guard = map.borrow();
                    let Some(st) = guard.get(&(hwnd.0 as isize)) else {
                        return;
                    };
                    let top_start = s(46);
                    let item_h = s(38);
                    let gap = s(4);
                    let pad_x = s(10);
                    let pill_r = f(8.0);

                    for (idx, title) in st.items.iter().enumerate() {
                        let y0 = top_start + (idx as i32) * (item_h + gap);
                        let y1 = y0 + item_h;
                        let is_active = idx == st.active;
                        let is_hovered = st.hovered == Some(idx);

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
                            // Crisp terracotta accent indicator bar on the left edge of the pill
                            fill_rounded_rect(
                                buf,
                                w,
                                h,
                                (pad_x + s(4)) as f32,
                                (y0 + s(9)) as f32,
                                (pad_x + s(7)) as f32,
                                (y1 - s(9)) as f32,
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

                        let text_col = if is_active {
                            ACCENT_SOFT_TEXT
                        } else {
                            TEXT_PRIMARY
                        };
                        let weight = if is_active { 600 } else { 400 };
                        let tr = RECT {
                            left: pad_x + s(16),
                            top: y0,
                            right: (w - pad_x - s(8)).max(pad_x + s(24)),
                            bottom: y1,
                        };
                        let _ = draw_text_dwrite_px(
                            dib.pixels_mut(),
                            w,
                            h,
                            UI_FONT_FAMILY,
                            f(13.0),
                            weight,
                            title,
                            tr,
                            text_col,
                            TextHAlign::Left,
                        );
                    }
                });

                dib.blit(dc);
            }
        }
        let _ = EndPaint(hwnd, &ps);
    }
}

/// Lightweight 32-bit top-down DIB helper for crisp anti-aliased control painting.
struct OffscreenDib {
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_obj: HGDIOBJ,
    pixels: *mut u8,
    width: i32,
    height: i32,
}

impl OffscreenDib {
    fn new(target_dc: HDC, width: i32, height: i32) -> Option<Self> {
        if width <= 0 || height <= 0 {
            return None;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: Creating top-down 32-bit BGRA DIB matched to `target_dc`.
        unsafe {
            let mem_dc = CreateCompatibleDC(target_dc);
            if mem_dc.is_invalid() {
                return None;
            }
            let Ok(bitmap) = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(mem_dc);
                return None;
            };
            if bitmap.is_invalid() || bits.is_null() {
                let _ = DeleteObject(bitmap);
                let _ = DeleteDC(mem_dc);
                return None;
            }
            let old_obj = SelectObject(mem_dc, bitmap);
            Some(Self {
                mem_dc,
                bitmap,
                old_obj,
                pixels: bits.cast::<u8>(),
                width,
                height,
            })
        }
    }

    fn pixels_mut(&mut self) -> &mut [u8] {
        let len = (self.width as usize)
            .saturating_mul(self.height as usize)
            .saturating_mul(4);
        // SAFETY: Valid DIB pixel buffer of `width * height * 4` bytes.
        unsafe { std::slice::from_raw_parts_mut(self.pixels, len) }
    }

    fn fill_solid(&mut self, colorref: u32) {
        let (r, g, b) = split_colorref(colorref);
        let px = [b, g, r, 255u8];
        let (chunks, _) = self.pixels_mut().as_chunks_mut::<4>();
        for dst in chunks {
            *dst = px;
        }
    }

    fn blit(&self, target_dc: HDC) {
        // SAFETY: Blitting completed DIB to target HDC.
        unsafe {
            let _ = BitBlt(
                target_dc,
                0,
                0,
                self.width,
                self.height,
                self.mem_dc,
                0,
                0,
                SRCCOPY,
            );
        }
    }
}

impl Drop for OffscreenDib {
    fn drop(&mut self) {
        // SAFETY: Releasing GDI handles owned by this OffscreenDib.
        unsafe {
            SelectObject(self.mem_dc, self.old_obj);
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.mem_dc);
        }
    }
}

fn strip_btn_amp(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if i + 3 < bytes.len()
            && bytes[i] == b'('
            && bytes[i + 1] == b'&'
            && bytes[i + 2].is_ascii_alphanumeric()
            && bytes[i + 3] == b')'
        {
            i += 4;
            continue;
        }
        if bytes[i] == b'&' {
            i += 1;
            continue;
        }
        if let Some(ch) = s[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}
