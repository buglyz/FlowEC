//! Layered modal cascading popup window manager with hover delay, edge-clamping, and keyboard navigation.

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN,
    VK_RIGHT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, IDC_ARROW,
    KillTimer, LoadCursorW, MSG, PostQuitMessage, RegisterClassW, SW_SHOW, SW_SHOWNOACTIVATE,
    SetForegroundWindow, SetTimer, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_ACTIVATE,
    WM_ACTIVATEAPP, WM_CANCELMODE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
    WM_MOUSEMOVE, WM_NCLBUTTONDOWN, WM_NCRBUTTONDOWN, WM_QUIT, WM_RBUTTONDOWN, WM_TIMER, WNDCLASSW,
    WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::PCWSTR;

use crate::ui::render::LayeredSurface;
use crate::win32::{current_module, get_window_dpi, scale_dpi, to_wide};

use super::model::{MenuAction, MenuItem};
use super::renderer::{MenuLayout, render_menu_surface};

const MENU_CLASS_NAME: &str = "TrafficMonitorWarmPaperMenu";
const WM_MOUSELEAVE: u32 = 0x02A3;
const WA_INACTIVE_U16: u16 = 0;
const TIMER_SUBMENU_OPEN: usize = 101;
const TIMER_SUBMENU_CLOSE: usize = 102;
const HOVER_OPEN_MS: u32 = 120;
const HOVER_CLOSE_MS: u32 = 180;

struct PopupLevel {
    hwnd: HWND,
    items: Vec<MenuItem>,
    layout: MenuLayout,
    surface: LayeredSurface,
    origin_x: i32,
    origin_y: i32,
    hovered: Option<usize>,
    open_submenu_row: Option<usize>,
    tracking_mouse: bool,
}

impl PopupLevel {
    fn repaint(&mut self) {
        render_menu_surface(
            &mut self.surface,
            &self.layout,
            &self.items,
            self.hovered,
            self.open_submenu_row,
        );
        let _ = self.surface.present(self.hwnd, 255);
    }

    fn card_screen_rect(&self) -> RECT {
        RECT {
            left: self.origin_x + self.layout.card_rect.left,
            top: self.origin_y + self.layout.card_rect.top,
            right: self.origin_x + self.layout.card_rect.right,
            bottom: self.origin_y + self.layout.card_rect.bottom,
        }
    }
}

struct MenuSession {
    levels: Vec<PopupLevel>,
    dpi: i32,
    selected_cmd: Option<u32>,
    finished: bool,
    pending_open: Option<(usize, usize)>,
    pending_close_after: Option<usize>,
}

impl MenuSession {
    fn find_level(&self, hwnd: HWND) -> Option<usize> {
        self.levels.iter().position(|lvl| lvl.hwnd == hwnd)
    }

    fn is_menu_hwnd(&self, hwnd: HWND) -> bool {
        self.levels.iter().any(|lvl| lvl.hwnd == hwnd)
    }

    fn cancel_timers(&mut self) {
        if let Some(root) = self.levels.first() {
            // SAFETY: Clearing hover timers owned by the root popup window.
            unsafe {
                let _ = KillTimer(root.hwnd, TIMER_SUBMENU_OPEN);
                let _ = KillTimer(root.hwnd, TIMER_SUBMENU_CLOSE);
            }
        }
        self.pending_open = None;
        self.pending_close_after = None;
    }

    fn close_levels_after(&mut self, keep_idx: usize) {
        while self.levels.len() > keep_idx + 1 {
            if let Some(lvl) = self.levels.pop() {
                // SAFETY: Destroying child submenu popup window.
                let _ = unsafe { DestroyWindow(lvl.hwnd) };
            }
        }
        if let Some(lvl) = self.levels.get_mut(keep_idx)
            && lvl.open_submenu_row.is_some()
        {
            lvl.open_submenu_row = None;
            lvl.repaint();
        }
    }

    fn open_submenu_for(&mut self, level_idx: usize, row_idx: usize, focus_first: bool) {
        let Some(parent) = self.levels.get(level_idx) else {
            return;
        };
        if parent.open_submenu_row == Some(row_idx) && self.levels.len() > level_idx + 1 {
            if focus_first && let Some(child) = self.levels.get_mut(level_idx + 1) {
                child.hovered = first_interactive_row(&child.items);
                child.repaint();
            }
            return;
        }
        let Some(sub_items) = parent
            .items
            .get(row_idx)
            .and_then(MenuItem::submenu_items)
            .map(ToOwned::to_owned)
        else {
            return;
        };
        if sub_items.is_empty() {
            return;
        }

        let parent_card = parent.card_screen_rect();
        let row_top_screen = parent.origin_y + parent.layout.rows[row_idx].top;
        let dpi = self.dpi;

        self.close_levels_after(level_idx);

        let sub_layout = MenuLayout::compute(&sub_items, dpi);
        let monitor_rc = monitor_work_rect(POINT {
            x: parent_card.right,
            y: row_top_screen,
        });
        let (ox, oy) = position_submenu(&sub_layout, parent_card, row_top_screen, monitor_rc, dpi);

        if let Some(mut child) = create_popup_level(sub_items, sub_layout, ox, oy, false) {
            if focus_first {
                child.hovered = first_interactive_row(&child.items);
                child.repaint();
            }
            if let Some(parent_mut) = self.levels.get_mut(level_idx) {
                parent_mut.open_submenu_row = Some(row_idx);
                parent_mut.hovered = Some(row_idx);
                parent_mut.repaint();
            }
            // SAFETY: Showing non-activating child submenu window so root keeps keyboard focus.
            let _ = unsafe { ShowWindow(child.hwnd, SW_SHOWNOACTIVATE) };
            self.levels.push(child);
        }
    }

    fn activate_row(&mut self, level_idx: usize, row_idx: usize) {
        let action = self
            .levels
            .get(level_idx)
            .and_then(|lvl| lvl.items.get(row_idx))
            .filter(|item| item.is_interactive())
            .map(|item| match item.action {
                MenuAction::Command(id) => (Some(id), false),
                MenuAction::Submenu(_) => (None, true),
                MenuAction::Header | MenuAction::Separator => (None, false),
            });

        if let Some((Some(cmd), _)) = action {
            self.selected_cmd = Some(cmd);
            self.finished = true;
        } else if let Some((_, true)) = action {
            self.cancel_timers();
            self.open_submenu_for(level_idx, row_idx, true);
        }
    }

    fn handle_mouse_move(&mut self, level_idx: usize, local_x: i32, local_y: i32) {
        let (hwnd, needs_track, hit, prev_hover, is_submenu, open_row) = {
            let Some(lvl) = self.levels.get_mut(level_idx) else {
                return;
            };
            let hit = lvl
                .layout
                .hit_test_row(local_x, local_y)
                .filter(|&r| lvl.items.get(r).is_some_and(MenuItem::is_interactive));
            let prev = lvl.hovered;
            let needs_track = !lvl.tracking_mouse;
            lvl.tracking_mouse = true;
            let is_sub = hit.is_some_and(|r| lvl.items[r].has_submenu());
            let open_row = lvl.open_submenu_row;
            (lvl.hwnd, needs_track, hit, prev, is_sub, open_row)
        };

        if needs_track {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: Requesting WM_MOUSELEAVE for this popup window.
            let _ = unsafe { TrackMouseEvent(&mut tme) };
        }

        // Entering a child submenu cancels any pending close timer from the parent.
        if self
            .pending_close_after
            .is_some_and(|parent_idx| level_idx > parent_idx)
        {
            self.pending_close_after = None;
            if let Some(root) = self.levels.first() {
                let _ = unsafe { KillTimer(root.hwnd, TIMER_SUBMENU_CLOSE) };
            }
        }

        if hit != prev_hover {
            if let Some(lvl) = self.levels.get_mut(level_idx) {
                lvl.hovered = hit;
                lvl.repaint();
            }
            if let Some(root) = self.levels.first() {
                let root_hwnd = root.hwnd;
                let _ = unsafe { KillTimer(root_hwnd, TIMER_SUBMENU_OPEN) };
                self.pending_open = None;

                if let Some(row) = hit {
                    if is_submenu {
                        self.pending_close_after = None;
                        let _ = unsafe { KillTimer(root_hwnd, TIMER_SUBMENU_CLOSE) };
                        if open_row != Some(row) {
                            self.pending_open = Some((level_idx, row));
                            let _ = unsafe {
                                SetTimer(root_hwnd, TIMER_SUBMENU_OPEN, HOVER_OPEN_MS, None)
                            };
                        }
                    } else if self.levels.len() > level_idx + 1 {
                        self.pending_close_after = Some(level_idx);
                        let _ = unsafe {
                            SetTimer(root_hwnd, TIMER_SUBMENU_CLOSE, HOVER_CLOSE_MS, None)
                        };
                    }
                }
            }
        }
    }

    fn handle_mouse_leave(&mut self, level_idx: usize) {
        if let Some(lvl) = self.levels.get_mut(level_idx) {
            lvl.tracking_mouse = false;
            if lvl.hovered != lvl.open_submenu_row {
                lvl.hovered = lvl.open_submenu_row;
                lvl.repaint();
            }
        }
    }

    fn handle_timer(&mut self, timer_id: usize) {
        if let Some(root) = self.levels.first() {
            let _ = unsafe { KillTimer(root.hwnd, timer_id) };
        }
        if timer_id == TIMER_SUBMENU_OPEN {
            if let Some((lvl_idx, row_idx)) = self.pending_open.take() {
                self.open_submenu_for(lvl_idx, row_idx, false);
            }
        } else if timer_id == TIMER_SUBMENU_CLOSE
            && let Some(keep_idx) = self.pending_close_after.take()
        {
            self.close_levels_after(keep_idx);
        }
    }

    fn handle_key_down(&mut self, vk: u16) {
        let active_idx = self.levels.len().saturating_sub(1);
        if vk == VK_ESCAPE.0 {
            self.finished = true;
            return;
        }
        if vk == VK_LEFT.0 {
            if active_idx > 0 {
                self.cancel_timers();
                self.close_levels_after(active_idx - 1);
            } else {
                self.finished = true;
            }
            return;
        }
        if vk == VK_UP.0 || vk == VK_DOWN.0 {
            self.cancel_timers();
            let forward = vk == VK_DOWN.0;
            if let Some(lvl) = self.levels.get_mut(active_idx) {
                lvl.hovered = step_interactive_row(&lvl.items, lvl.hovered, forward);
                lvl.repaint();
            }
            return;
        }
        if vk == VK_RIGHT.0 {
            if let Some(row) = self.levels.get(active_idx).and_then(|l| l.hovered) {
                let is_sub = self.levels[active_idx]
                    .items
                    .get(row)
                    .is_some_and(MenuItem::has_submenu);
                if is_sub {
                    self.cancel_timers();
                    self.open_submenu_for(active_idx, row, true);
                }
            }
            return;
        }
        if (vk == VK_RETURN.0 || vk == VK_SPACE.0)
            && let Some(row) = self.levels.get(active_idx).and_then(|l| l.hovered)
        {
            self.activate_row(active_idx, row);
        }
    }
}

thread_local! {
    static SESSION: RefCell<Option<MenuSession>> = const { RefCell::new(None) };
}

/// Show a Warm Paper & Terracotta layered cascading popup menu at `anchor` and return the selected
/// command ID if the user chose an item.
pub fn show_modern_popup_menu(owner: HWND, anchor: POINT, items: Vec<MenuItem>) -> Option<u32> {
    if items.is_empty() {
        return None;
    }
    register_menu_class();

    let dpi = get_window_dpi(owner);
    let root_layout = MenuLayout::compute(&items, dpi);
    let monitor_rc = monitor_work_rect(anchor);
    let (rx, ry) = position_root(&root_layout, anchor, monitor_rc);
    let root = create_popup_level(items, root_layout, rx, ry, true)?;
    let root_hwnd = root.hwnd;

    SESSION.with(|cell| {
        *cell.borrow_mut() = Some(MenuSession {
            levels: vec![root],
            dpi,
            selected_cmd: None,
            finished: false,
            pending_open: None,
            pending_close_after: None,
        });
    });

    // SAFETY: Activating the root popup so clicks outside trigger WM_ACTIVATE(WA_INACTIVE)
    // and keyboard navigation works immediately.
    unsafe {
        let _ = ShowWindow(root_hwnd, SW_SHOW);
        let _ = SetForegroundWindow(root_hwnd);
        let _ = SetFocus(root_hwnd);
    }

    let mut msg = MSG::default();
    let mut saw_quit: Option<i32> = None;
    loop {
        let is_done = SESSION.with(|c| c.borrow().as_ref().is_none_or(|s| s.finished));
        if is_done {
            break;
        }
        // SAFETY: Modal popup message loop on the UI thread.
        let ret = unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) };
        if ret.0 <= 0 {
            if msg.message == WM_QUIT {
                saw_quit = Some(msg.wParam.0 as i32);
            }
            break;
        }

        let is_click_outside = matches!(
            msg.message,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN
        ) && SESSION.with(|c| {
            c.borrow()
                .as_ref()
                .is_some_and(|s| !s.is_menu_hwnd(msg.hwnd))
        });

        if is_click_outside {
            SESSION.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    s.finished = true;
                }
            });
            break;
        }

        // SAFETY: Dispatching normal messages to menu windows and background timers.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    let selected = SESSION.with(|cell| {
        if let Some(mut session) = cell.borrow_mut().take() {
            session.cancel_timers();
            while let Some(lvl) = session.levels.pop() {
                // SAFETY: Destroying all remaining popup windows cleanly.
                let _ = unsafe { DestroyWindow(lvl.hwnd) };
            }
            session.selected_cmd
        } else {
            None
        }
    });

    if let Some(code) = saw_quit {
        // SAFETY: Preserving WM_QUIT for the outer application loop.
        unsafe { PostQuitMessage(code) };
    }

    selected
}

fn register_menu_class() {
    let hinst = current_module();
    let cls_w = to_wide(MENU_CLASS_NAME);
    let wc = WNDCLASSW {
        lpfnWndProc: Some(menu_wnd_proc),
        hInstance: hinst.into(),
        // SAFETY: Loading standard arrow cursor.
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: PCWSTR(cls_w.as_ptr()),
        ..Default::default()
    };
    // SAFETY: Registering popup window class (idempotent if already registered).
    unsafe {
        let _ = RegisterClassW(&wc);
    }
}

fn create_popup_level(
    items: Vec<MenuItem>,
    layout: MenuLayout,
    x: i32,
    y: i32,
    activatable: bool,
) -> Option<PopupLevel> {
    let hinst = current_module();
    let cls_w = to_wide(MENU_CLASS_NAME);
    let mut ex_style: WINDOW_EX_STYLE = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
    if !activatable {
        ex_style |= WS_EX_NOACTIVATE;
    }

    // SAFETY: Creating layered topmost popup window for this menu level.
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            PCWSTR(cls_w.as_ptr()),
            PCWSTR::null(),
            WS_POPUP | WS_CLIPSIBLINGS,
            x,
            y,
            layout.surface_w,
            layout.surface_h,
            None,
            None,
            hinst,
            None,
        )
    }
    .ok()?;

    let surface = LayeredSurface::new(layout.surface_w, layout.surface_h)?;
    let mut level = PopupLevel {
        hwnd,
        items,
        layout,
        surface,
        origin_x: x,
        origin_y: y,
        hovered: None,
        open_submenu_row: None,
        tracking_mouse: false,
    };
    level.repaint();
    Some(level)
}

unsafe extern "system" fn menu_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            SESSION.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut()
                    && let Some(idx) = s.find_level(hwnd)
                {
                    s.handle_mouse_move(idx, x, y);
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            SESSION.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut()
                    && let Some(idx) = s.find_level(hwnd)
                {
                    s.handle_mouse_leave(idx);
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            SESSION.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut()
                    && let Some(idx) = s.find_level(hwnd)
                    && let Some(row) = s.levels[idx].layout.hit_test_row(x, y)
                {
                    s.activate_row(idx, row);
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            SESSION.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut()
                    && let Some(idx) = s.find_level(hwnd)
                    && s.levels[idx].layout.hit_test_row(x, y).is_none()
                {
                    s.finished = true;
                }
            });
            LRESULT(0)
        }
        WM_TIMER => {
            SESSION.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    s.handle_timer(wparam.0);
                }
            });
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = (wparam.0 & 0xFFFF) as u16;
            SESSION.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    s.handle_key_down(vk);
                }
            });
            LRESULT(0)
        }
        WM_ACTIVATE => {
            let state = (wparam.0 & 0xFFFF) as u16;
            if state == WA_INACTIVE_U16 {
                let other = HWND(lparam.0 as *mut _);
                SESSION.with(|c| {
                    if let Some(s) = c.borrow_mut().as_mut()
                        && !s.is_menu_hwnd(other)
                    {
                        s.finished = true;
                    }
                });
            }
            LRESULT(0)
        }
        WM_ACTIVATEAPP if wparam.0 == 0 => {
            SESSION.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    s.finished = true;
                }
            });
            LRESULT(0)
        }
        WM_CANCELMODE => {
            SESSION.with(|c| {
                if let Some(s) = c.borrow_mut().as_mut() {
                    s.finished = true;
                }
            });
            LRESULT(0)
        }
        // SAFETY: Standard default window procedure for unhandled messages.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn monitor_work_rect(pt: POINT) -> RECT {
    // SAFETY: Querying monitor work area around popup anchor.
    unsafe {
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            mi.rcMonitor
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        }
    }
}

fn position_root(layout: &MenuLayout, anchor: POINT, bounds: RECT) -> (i32, i32) {
    let card_w = layout.card_rect.right - layout.card_rect.left;
    let card_h = layout.card_rect.bottom - layout.card_rect.top;
    let margin = 6;

    let mut card_x = anchor.x;
    if card_x + card_w > bounds.right - margin {
        card_x = anchor.x - card_w;
    }
    card_x = card_x.clamp(
        bounds.left + margin,
        (bounds.right - margin - card_w).max(bounds.left + margin),
    );

    let mut card_y = anchor.y;
    if card_y + card_h > bounds.bottom - margin {
        card_y = anchor.y - card_h;
    }
    card_y = card_y.clamp(
        bounds.top + margin,
        (bounds.bottom - margin - card_h).max(bounds.top + margin),
    );

    (card_x - layout.shadow_left, card_y - layout.shadow_top)
}

fn position_submenu(
    layout: &MenuLayout,
    parent_card: RECT,
    row_top_screen: i32,
    bounds: RECT,
    dpi: i32,
) -> (i32, i32) {
    let card_w = layout.card_rect.right - layout.card_rect.left;
    let card_h = layout.card_rect.bottom - layout.card_rect.top;
    let gap = scale_dpi(4, dpi);
    let pad_y = scale_dpi(6, dpi);
    let margin = 6;

    let mut card_x = parent_card.right + gap;
    if card_x + card_w > bounds.right - margin {
        card_x = parent_card.left - gap - card_w;
    }
    card_x = card_x.clamp(
        bounds.left + margin,
        (bounds.right - margin - card_w).max(bounds.left + margin),
    );

    let mut card_y = row_top_screen - pad_y;
    if card_y + card_h > bounds.bottom - margin {
        card_y = bounds.bottom - margin - card_h;
    }
    card_y = card_y.clamp(
        bounds.top + margin,
        (bounds.bottom - margin - card_h).max(bounds.top + margin),
    );

    (card_x - layout.shadow_left, card_y - layout.shadow_top)
}

fn first_interactive_row(items: &[MenuItem]) -> Option<usize> {
    items.iter().position(MenuItem::is_interactive)
}

fn step_interactive_row(
    items: &[MenuItem],
    current: Option<usize>,
    forward: bool,
) -> Option<usize> {
    let len = items.len();
    if len == 0 {
        return None;
    }
    let start = match current {
        Some(idx) => idx,
        None => {
            return if forward {
                first_interactive_row(items)
            } else {
                items.iter().rposition(MenuItem::is_interactive)
            };
        }
    };
    for step in 1..=len {
        let idx = if forward {
            (start + step) % len
        } else {
            (start + len - step) % len
        };
        if items[idx].is_interactive() {
            return Some(idx);
        }
    }
    None
}
