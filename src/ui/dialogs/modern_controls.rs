//! Anti-aliased 32-bit BGRA + DirectWrite Win32 control subclasses for the Warm Paper & Terracotta
//! design system: push buttons, checkboxes, radio buttons, pill sliders, and clean card headers.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint, HBITMAP, HDC, HGDIOBJ, InvalidateRect,
    PAINTSTRUCT, SRCCOPY, SelectObject, UpdateWindow,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    IsWindowEnabled, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, CallWindowProcW, DefWindowProcW, GWLP_WNDPROC, GetClientRect,
    GetWindowTextW, SetWindowLongPtrW, WM_ENABLE, WM_ERASEBKGND, WM_KEYUP, WM_KILLFOCUS,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT,
    WM_SETFOCUS, WM_SETTEXT, WNDPROC,
};

use crate::ui::d2d_text::{TextHAlign, draw_text_dwrite_px};
use crate::ui::surface_draw::{
    draw_checkmark, draw_hline, fill_circle, fill_rounded_rect, stroke_circle, stroke_rounded_rect,
};
use crate::ui::theme::{
    ACCENT, ACCENT_HOVER, ACCENT_SOFT_TEXT, BG_ACTIVE_PILL, BG_HOVER, BG_SIDEBAR, BG_SURFACE,
    BORDER_STRONG, BORDER_SUBTLE, DIVIDER, SHADOW_TINT, TEXT_MUTED, TEXT_ON_ACCENT, TEXT_PRIMARY,
    TRACK_INACTIVE, UI_FONT_FAMILY, split_colorref,
};
use crate::win32::{get_window_dpi, scale_dpi};

const WM_MOUSELEAVE: u32 = 0x02A3;
const BM_SETSTATE_MSG: u32 = 0x00F3;
const WM_UPDATEUISTATE_MSG: u32 = 0x0128;
const TBM_GETPOS_MSG: u32 = 0x0400;
const TBM_GETRANGEMIN_MSG: u32 = 0x0401;
const TBM_GETRANGEMAX_MSG: u32 = 0x0402;
const TBM_SETPOS_MSG: u32 = 0x0405;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ControlKind {
    PushButton { primary: bool },
    CheckBox,
    RadioButton,
}

struct CtrlSubState {
    orig_proc: WNDPROC,
    kind: ControlKind,
    bg_color: u32,
    hovered: bool,
    pressed: bool,
    tracking: bool,
}

struct SimpleSubState {
    orig_proc: WNDPROC,
    bg_color: u32,
    hovered: bool,
    tracking: bool,
}

thread_local! {
    static CTRL_SUBS: RefCell<HashMap<isize, CtrlSubState>> = RefCell::new(HashMap::new());
    static GROUPBOX_SUBS: RefCell<HashMap<isize, SimpleSubState>> = RefCell::new(HashMap::new());
    static TRACKBAR_SUBS: RefCell<HashMap<isize, SimpleSubState>> = RefCell::new(HashMap::new());
}

pub fn install_button_subclass(ctrl: HWND, primary: bool, bg_color: u32) {
    install_ctrl_subclass(ctrl, ControlKind::PushButton { primary }, bg_color);
}

pub fn install_checkbox_subclass(ctrl: HWND, bg_color: u32) {
    install_ctrl_subclass(ctrl, ControlKind::CheckBox, bg_color);
}

pub fn install_radio_subclass(ctrl: HWND, bg_color: u32) {
    install_ctrl_subclass(ctrl, ControlKind::RadioButton, bg_color);
}

fn install_ctrl_subclass(ctrl: HWND, kind: ControlKind, bg_color: u32) {
    let key = ctrl.0 as isize;
    let updated = CTRL_SUBS.with(|map| {
        if let Ok(mut guard) = map.try_borrow_mut()
            && let Some(st) = guard.get_mut(&key)
        {
            st.kind = kind;
            st.bg_color = bg_color;
            return true;
        }
        false
    });
    if updated {
        let _ = unsafe { InvalidateRect(ctrl, None, false) };
        return;
    }
    // SAFETY: Replacing Win32 Button WndProc with our anti-aliased Warm Paper control proc.
    let prev =
        unsafe { SetWindowLongPtrW(ctrl, GWLP_WNDPROC, modern_ctrl_proc as *const () as isize) };
    if prev == 0 {
        return;
    }
    // SAFETY: `prev` is the valid previous WNDPROC returned by SetWindowLongPtrW.
    let orig_proc = unsafe { std::mem::transmute::<isize, WNDPROC>(prev) };
    CTRL_SUBS.with(|map| {
        if let Ok(mut guard) = map.try_borrow_mut() {
            guard.insert(
                key,
                CtrlSubState {
                    orig_proc,
                    kind,
                    bg_color,
                    hovered: false,
                    pressed: false,
                    tracking: false,
                },
            );
        }
    });
}

pub fn install_groupbox_subclass(ctrl: HWND, bg_color: u32) {
    let key = ctrl.0 as isize;
    let already = GROUPBOX_SUBS.with(|map| {
        if let Ok(mut guard) = map.try_borrow_mut()
            && let Some(st) = guard.get_mut(&key)
        {
            st.bg_color = bg_color;
            return true;
        }
        false
    });
    if already {
        return;
    }
    // SAFETY: Replacing GroupBox WndProc with our clean card section header proc.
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
    // SAFETY: `prev` is the valid previous WNDPROC returned by SetWindowLongPtrW.
    let orig_proc = unsafe { std::mem::transmute::<isize, WNDPROC>(prev) };
    GROUPBOX_SUBS.with(|map| {
        if let Ok(mut guard) = map.try_borrow_mut() {
            guard.insert(
                key,
                SimpleSubState {
                    orig_proc,
                    bg_color,
                    hovered: false,
                    tracking: false,
                },
            );
        }
    });
}

pub fn install_trackbar_subclass(ctrl: HWND, bg_color: u32) {
    let key = ctrl.0 as isize;
    let already = TRACKBAR_SUBS.with(|map| {
        if let Ok(mut guard) = map.try_borrow_mut()
            && let Some(st) = guard.get_mut(&key)
        {
            st.bg_color = bg_color;
            return true;
        }
        false
    });
    if already {
        return;
    }
    // SAFETY: Replacing trackbar WndProc with our anti-aliased terracotta pill slider proc.
    let prev = unsafe {
        SetWindowLongPtrW(
            ctrl,
            GWLP_WNDPROC,
            modern_trackbar_proc as *const () as isize,
        )
    };
    if prev == 0 {
        return;
    }
    // SAFETY: `prev` is the valid previous WNDPROC returned by SetWindowLongPtrW.
    let orig_proc = unsafe { std::mem::transmute::<isize, WNDPROC>(prev) };
    TRACKBAR_SUBS.with(|map| {
        if let Ok(mut guard) = map.try_borrow_mut() {
            guard.insert(
                key,
                SimpleSubState {
                    orig_proc,
                    bg_color,
                    hovered: false,
                    tracking: false,
                },
            );
        }
    });
}

unsafe extern "system" fn modern_ctrl_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let key = hwnd.0 as isize;
    let orig_proc = CTRL_SUBS.with(|map| {
        map.try_borrow()
            .ok()
            .and_then(|g| g.get(&key).map(|s| s.orig_proc))
    });
    let Some(orig) = orig_proc else {
        // SAFETY: Fallback to DefWindowProcW if subclass entry was already removed.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let (needs_track, changed) = CTRL_SUBS.with(|map| {
                if let Ok(mut guard) = map.try_borrow_mut()
                    && let Some(st) = guard.get_mut(&key)
                {
                    let changed = !st.hovered;
                    st.hovered = true;
                    let need = !st.tracking;
                    st.tracking = true;
                    (need, changed)
                } else {
                    (false, false)
                }
            });
            if needs_track {
                track_mouse_leave(hwnd);
            }
            let res = unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) };
            if changed {
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
            }
            res
        }
        WM_MOUSELEAVE => {
            CTRL_SUBS.with(|map| {
                if let Ok(mut guard) = map.try_borrow_mut()
                    && let Some(st) = guard.get_mut(&key)
                {
                    st.hovered = false;
                    st.pressed = false;
                    st.tracking = false;
                }
            });
            let _ = unsafe { InvalidateRect(hwnd, None, false) };
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            CTRL_SUBS.with(|map| {
                if let Ok(mut guard) = map.try_borrow_mut()
                    && let Some(st) = guard.get_mut(&key)
                {
                    st.pressed = true;
                }
            });
            let res = unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) };
            repaint_now(hwnd);
            res
        }
        WM_LBUTTONUP => {
            CTRL_SUBS.with(|map| {
                if let Ok(mut guard) = map.try_borrow_mut()
                    && let Some(st) = guard.get_mut(&key)
                {
                    st.pressed = false;
                }
            });
            let res = unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) };
            repaint_now(hwnd);
            res
        }
        BM_SETCHECK | BM_SETSTATE_MSG | WM_ENABLE | WM_SETFOCUS | WM_KILLFOCUS | WM_KEYUP
        | WM_SETTEXT | WM_UPDATEUISTATE_MSG => {
            let res = unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) };
            repaint_now(hwnd);
            res
        }
        WM_PAINT => {
            let snap = CTRL_SUBS.with(|map| {
                map.try_borrow().ok().and_then(|g| {
                    g.get(&key)
                        .map(|s| (s.kind, s.bg_color, s.hovered, s.pressed))
                })
            });
            if let Some((kind, bg_color, hovered, pressed)) = snap {
                match kind {
                    ControlKind::PushButton { primary } => {
                        paint_modern_button(hwnd, primary, bg_color, hovered, pressed);
                    }
                    ControlKind::CheckBox => {
                        let checked = unsafe {
                            CallWindowProcW(orig, hwnd, BM_GETCHECK, WPARAM(0), LPARAM(0))
                        }
                        .0 == 1;
                        paint_modern_checkbox(hwnd, bg_color, checked, hovered);
                    }
                    ControlKind::RadioButton => {
                        let checked = unsafe {
                            CallWindowProcW(orig, hwnd, BM_GETCHECK, WPARAM(0), LPARAM(0))
                        }
                        .0 == 1;
                        paint_modern_radio(hwnd, bg_color, checked, hovered);
                    }
                }
            }
            LRESULT(0)
        }
        WM_NCDESTROY => {
            CTRL_SUBS.with(|map| {
                if let Ok(mut guard) = map.try_borrow_mut() {
                    guard.remove(&key);
                }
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

fn repaint_now(hwnd: HWND) {
    // SAFETY: Invalidating and immediately painting custom subclassed control to suppress Win32 blue redraws.
    unsafe {
        let _ = InvalidateRect(hwnd, None, false);
        let _ = UpdateWindow(hwnd);
    }
}

fn track_mouse_leave(hwnd: HWND) {
    let mut tme = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    // SAFETY: Registering WM_MOUSELEAVE notification for hover transitions.
    let _ = unsafe { TrackMouseEvent(&mut tme) };
}

fn paint_modern_button(hwnd: HWND, primary: bool, bg_color: u32, hovered: bool, pressed: bool) {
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

                dib.fill_solid(bg_color);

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

                let label = read_clean_window_text(hwnd);
                if !label.is_empty() {
                    let font_px = f(12.2).min((h as f32) * 0.58).max(10.0);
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

fn paint_modern_checkbox(hwnd: HWND, bg_color: u32, checked: bool, hovered: bool) {
    let mut ps = PAINTSTRUCT::default();
    let mut rc = RECT::default();
    // SAFETY: Standard BeginPaint / EndPaint cycle on valid checkbox HWND.
    unsafe {
        let dc = BeginPaint(hwnd, &mut ps);
        if GetClientRect(hwnd, &mut rc).is_ok() {
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            if let Some(mut dib) = OffscreenDib::new(dc, w, h) {
                let dpi = get_window_dpi(hwnd);
                let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
                let enabled = IsWindowEnabled(hwnd).as_bool();

                dib.fill_solid(bg_color);

                let box_sz = f(15.0).min((h as f32) - 2.0).max(11.0);
                let bx0 = f(1.0);
                let by0 = ((h as f32) - box_sz) * 0.5;
                let bx1 = bx0 + box_sz;
                let by1 = by0 + box_sz;
                let br = f(4.0);

                let buf = dib.pixels_mut();
                if checked {
                    let fill = if !enabled {
                        BORDER_STRONG
                    } else if hovered {
                        ACCENT_HOVER
                    } else {
                        ACCENT
                    };
                    fill_rounded_rect(buf, w, h, bx0, by0, bx1, by1, br, fill, 255);
                    draw_checkmark(
                        buf,
                        w,
                        h,
                        (bx0 + bx1) * 0.5,
                        (by0 + by1) * 0.5,
                        box_sz * 0.62,
                        f(1.8),
                        TEXT_ON_ACCENT,
                    );
                } else {
                    let fill = if !enabled {
                        BG_SIDEBAR
                    } else if hovered {
                        BG_HOVER
                    } else {
                        BG_SURFACE
                    };
                    let border = if !enabled {
                        BORDER_SUBTLE
                    } else if hovered {
                        ACCENT
                    } else {
                        BORDER_STRONG
                    };
                    fill_rounded_rect(buf, w, h, bx0, by0, bx1, by1, br, fill, 255);
                    stroke_rounded_rect(buf, w, h, bx0, by0, bx1, by1, br, f(1.25), border, 255);
                }

                let label = read_clean_window_text(hwnd);
                if !label.is_empty() {
                    let text_col = if enabled { TEXT_PRIMARY } else { TEXT_MUTED };
                    let text_rc = RECT {
                        left: (bx1 + f(7.0)).round() as i32,
                        top: 0,
                        right: w,
                        bottom: h,
                    };
                    let _ = draw_text_dwrite_px(
                        dib.pixels_mut(),
                        w,
                        h,
                        UI_FONT_FAMILY,
                        f(12.2),
                        400,
                        &label,
                        text_rc,
                        text_col,
                        TextHAlign::Left,
                    );
                }
                dib.blit(dc);
            }
        }
        let _ = EndPaint(hwnd, &ps);
    }
}

fn paint_modern_radio(hwnd: HWND, bg_color: u32, checked: bool, hovered: bool) {
    let mut ps = PAINTSTRUCT::default();
    let mut rc = RECT::default();
    // SAFETY: Standard BeginPaint / EndPaint cycle on valid radio button HWND.
    unsafe {
        let dc = BeginPaint(hwnd, &mut ps);
        if GetClientRect(hwnd, &mut rc).is_ok() {
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            if let Some(mut dib) = OffscreenDib::new(dc, w, h) {
                let dpi = get_window_dpi(hwnd);
                let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
                let enabled = IsWindowEnabled(hwnd).as_bool();

                dib.fill_solid(bg_color);

                let r = f(7.2).min((h as f32) * 0.42).max(5.0);
                let cx = f(1.5) + r;
                let cy = (h as f32) * 0.5;
                let buf = dib.pixels_mut();

                let fill = if !enabled { BG_SIDEBAR } else { BG_SURFACE };
                fill_circle(buf, w, h, cx, cy, r, fill, 255);
                if checked {
                    let ring = if !enabled {
                        BORDER_STRONG
                    } else if hovered {
                        ACCENT_HOVER
                    } else {
                        ACCENT
                    };
                    stroke_circle(buf, w, h, cx, cy, r, f(1.75), ring, 255);
                    fill_circle(buf, w, h, cx, cy, r * 0.48, ring, 255);
                } else {
                    let ring = if !enabled {
                        BORDER_SUBTLE
                    } else if hovered {
                        ACCENT
                    } else {
                        BORDER_STRONG
                    };
                    stroke_circle(buf, w, h, cx, cy, r, f(1.35), ring, 255);
                }

                let label = read_clean_window_text(hwnd);
                if !label.is_empty() {
                    let text_col = if enabled { TEXT_PRIMARY } else { TEXT_MUTED };
                    let text_rc = RECT {
                        left: (cx + r + f(7.0)).round() as i32,
                        top: 0,
                        right: w,
                        bottom: h,
                    };
                    let _ = draw_text_dwrite_px(
                        dib.pixels_mut(),
                        w,
                        h,
                        UI_FONT_FAMILY,
                        f(12.2),
                        if checked { 600 } else { 400 },
                        &label,
                        text_rc,
                        text_col,
                        TextHAlign::Left,
                    );
                }
                dib.blit(dc);
            }
        }
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn modern_trackbar_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let key = hwnd.0 as isize;
    let orig_proc = TRACKBAR_SUBS.with(|map| {
        map.try_borrow()
            .ok()
            .and_then(|g| g.get(&key).map(|s| s.orig_proc))
    });
    let Some(orig) = orig_proc else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let (needs_track, changed) = TRACKBAR_SUBS.with(|map| {
                if let Ok(mut guard) = map.try_borrow_mut()
                    && let Some(st) = guard.get_mut(&key)
                {
                    let c = !st.hovered;
                    st.hovered = true;
                    let n = !st.tracking;
                    st.tracking = true;
                    (n, c)
                } else {
                    (false, false)
                }
            });
            if needs_track {
                track_mouse_leave(hwnd);
            }
            let res = unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) };
            if changed {
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
            }
            res
        }
        WM_MOUSELEAVE => {
            TRACKBAR_SUBS.with(|map| {
                if let Ok(mut guard) = map.try_borrow_mut()
                    && let Some(st) = guard.get_mut(&key)
                {
                    st.hovered = false;
                    st.tracking = false;
                }
            });
            let _ = unsafe { InvalidateRect(hwnd, None, false) };
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | TBM_SETPOS_MSG | WM_ENABLE => {
            let res = unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) };
            repaint_now(hwnd);
            res
        }
        WM_PAINT => {
            let (bg_color, hovered) = TRACKBAR_SUBS
                .with(|map| {
                    map.try_borrow()
                        .ok()
                        .and_then(|g| g.get(&key).map(|s| (s.bg_color, s.hovered)))
                })
                .unwrap_or((BG_SURFACE, false));
            let (min_v, max_v, pos) = unsafe {
                let mn =
                    CallWindowProcW(orig, hwnd, TBM_GETRANGEMIN_MSG, WPARAM(0), LPARAM(0)).0 as i32;
                let mx =
                    CallWindowProcW(orig, hwnd, TBM_GETRANGEMAX_MSG, WPARAM(0), LPARAM(0)).0 as i32;
                let p = CallWindowProcW(orig, hwnd, TBM_GETPOS_MSG, WPARAM(0), LPARAM(0)).0 as i32;
                (mn, mx.max(mn + 1), p)
            };
            paint_modern_trackbar(hwnd, bg_color, hovered, min_v, max_v, pos);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            TRACKBAR_SUBS.with(|map| {
                if let Ok(mut guard) = map.try_borrow_mut() {
                    guard.remove(&key);
                }
            });
            unsafe {
                let orig_addr = std::mem::transmute::<WNDPROC, isize>(orig);
                SetWindowLongPtrW(hwnd, GWLP_WNDPROC, orig_addr);
                CallWindowProcW(orig, hwnd, msg, wparam, lparam)
            }
        }
        _ => unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) },
    }
}

fn paint_modern_trackbar(
    hwnd: HWND,
    bg_color: u32,
    hovered: bool,
    min_v: i32,
    max_v: i32,
    pos: i32,
) {
    let mut ps = PAINTSTRUCT::default();
    let mut rc = RECT::default();
    // SAFETY: Painting crisp anti-aliased pill trackbar slider.
    unsafe {
        let dc = BeginPaint(hwnd, &mut ps);
        if GetClientRect(hwnd, &mut rc).is_ok() {
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            if let Some(mut dib) = OffscreenDib::new(dc, w, h) {
                let dpi = get_window_dpi(hwnd);
                let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
                let enabled = IsWindowEnabled(hwnd).as_bool();

                dib.fill_solid(bg_color);

                let thumb_r = f(7.8).min((h as f32) * 0.42).max(5.5);
                let track_h = f(5.5).max(4.0);
                let x0 = thumb_r + f(2.0);
                let x1 = ((w as f32) - thumb_r - f(2.0)).max(x0 + 4.0);
                let cy = (h as f32) * 0.5;
                let ty0 = cy - track_h * 0.5;
                let ty1 = cy + track_h * 0.5;
                let ratio = ((pos - min_v) as f32 / (max_v - min_v).max(1) as f32).clamp(0.0, 1.0);
                let tx = x0 + (x1 - x0) * ratio;

                let buf = dib.pixels_mut();
                fill_rounded_rect(
                    buf,
                    w,
                    h,
                    x0,
                    ty0,
                    x1,
                    ty1,
                    track_h * 0.5,
                    TRACK_INACTIVE,
                    255,
                );
                let active_col = if !enabled {
                    BORDER_STRONG
                } else if hovered {
                    ACCENT_HOVER
                } else {
                    ACCENT
                };
                if tx > x0 + 1.0 {
                    fill_rounded_rect(buf, w, h, x0, ty0, tx, ty1, track_h * 0.5, active_col, 255);
                }

                // Soft shadow + white circular knob + terracotta accent ring
                fill_circle(
                    buf,
                    w,
                    h,
                    tx,
                    cy + f(1.0),
                    thumb_r + f(1.0),
                    SHADOW_TINT,
                    34,
                );
                fill_circle(buf, w, h, tx, cy, thumb_r, BG_SURFACE, 255);
                stroke_circle(buf, w, h, tx, cy, thumb_r, f(2.0), active_col, 255);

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
    let orig_proc = GROUPBOX_SUBS.with(|map| {
        map.try_borrow()
            .ok()
            .and_then(|g| g.get(&key).map(|s| s.orig_proc))
    });
    let Some(orig) = orig_proc else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let bg_color = GROUPBOX_SUBS
                .with(|map| {
                    map.try_borrow()
                        .ok()
                        .and_then(|g| g.get(&key).map(|s| s.bg_color))
                })
                .unwrap_or(BG_SURFACE);
            paint_clean_group_header(hwnd, bg_color);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            GROUPBOX_SUBS.with(|map| {
                if let Ok(mut guard) = map.try_borrow_mut() {
                    guard.remove(&key);
                }
            });
            unsafe {
                let orig_addr = std::mem::transmute::<WNDPROC, isize>(orig);
                SetWindowLongPtrW(hwnd, GWLP_WNDPROC, orig_addr);
                CallWindowProcW(orig, hwnd, msg, wparam, lparam)
            }
        }
        _ => unsafe { CallWindowProcW(orig, hwnd, msg, wparam, lparam) },
    }
}

fn paint_clean_group_header(hwnd: HWND, bg_color: u32) {
    let mut ps = PAINTSTRUCT::default();
    let mut rc = RECT::default();
    // SAFETY: Painting ONLY the inset top header strip inside the rounded card so the card's
    // rounded corners and sibling child controls inside are never overpainted.
    unsafe {
        let dc = BeginPaint(hwnd, &mut ps);
        if GetClientRect(hwnd, &mut rc).is_ok() {
            let dpi = get_window_dpi(hwnd);
            let inset_x = scale_dpi(10, dpi);
            let inset_y = scale_dpi(3, dpi);
            let inner_w = (rc.right - rc.left) - inset_x * 2;
            let hdr_h = scale_dpi(16, dpi).min((rc.bottom - rc.top) - inset_y);
            let label = read_clean_window_text(hwnd);
            if !label.is_empty()
                && inner_w > 12
                && hdr_h > 8
                && let Some(mut dib) = OffscreenDib::new(dc, inner_w, hdr_h)
            {
                let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
                dib.fill_solid(bg_color);
                let text_rc = RECT {
                    left: scale_dpi(2, dpi),
                    top: 0,
                    right: inner_w,
                    bottom: hdr_h - scale_dpi(1, dpi),
                };
                let _ = draw_text_dwrite_px(
                    dib.pixels_mut(),
                    inner_w,
                    hdr_h,
                    UI_FONT_FAMILY,
                    f(11.8),
                    600,
                    &label,
                    text_rc,
                    TEXT_PRIMARY,
                    TextHAlign::Left,
                );
                draw_hline(
                    dib.pixels_mut(),
                    inner_w,
                    hdr_h,
                    scale_dpi(2, dpi),
                    (inner_w - scale_dpi(2, dpi)).max(4),
                    hdr_h - 1,
                    1,
                    DIVIDER,
                    210,
                );
                dib.blit_at(dc, inset_x, inset_y);
            }
        }
        let _ = EndPaint(hwnd, &ps);
    }
}

pub(super) fn read_clean_window_text(hwnd: HWND) -> String {
    let mut text_buf = [0u16; 160];
    // SAFETY: Reading control caption text into stack buffer.
    let len = unsafe { GetWindowTextW(hwnd, &mut text_buf) } as usize;
    if len == 0 {
        return String::new();
    }
    let raw = String::from_utf16_lossy(&text_buf[..len.min(text_buf.len())]);
    strip_btn_amp(&raw)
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

/// Lightweight 32-bit top-down DIB helper for crisp anti-aliased control & panel painting.
pub(super) struct OffscreenDib {
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_obj: HGDIOBJ,
    pixels: *mut u8,
    width: i32,
    height: i32,
}

impl OffscreenDib {
    pub fn new(target_dc: HDC, width: i32, height: i32) -> Option<Self> {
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

    pub fn pixels_mut(&mut self) -> &mut [u8] {
        let len = (self.width as usize)
            .saturating_mul(self.height as usize)
            .saturating_mul(4);
        // SAFETY: Valid DIB pixel buffer of `width * height * 4` bytes.
        unsafe { std::slice::from_raw_parts_mut(self.pixels, len) }
    }

    pub fn fill_solid(&mut self, colorref: u32) {
        let (r, g, b) = split_colorref(colorref);
        let px = [b, g, r, 255u8];
        let (chunks, _) = self.pixels_mut().as_chunks_mut::<4>();
        for dst in chunks {
            *dst = px;
        }
    }

    pub fn blit(&self, target_dc: HDC) {
        self.blit_at(target_dc, 0, 0);
    }

    pub fn blit_at(&self, target_dc: HDC, dst_x: i32, dst_y: i32) {
        // SAFETY: Blitting completed DIB to target HDC at `(dst_x, dst_y)`.
        unsafe {
            let _ = BitBlt(
                target_dc,
                dst_x,
                dst_y,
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
