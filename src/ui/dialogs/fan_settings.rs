//! Native Win32 RC tab page `IDD_FAN_SETTINGS_DIALOG` ("风扇控制") embedded directly inside
//! TrafficMonitor's Options dialog (`IDD_OPTIONS_DIALOG`).

#[cfg(windows)]
mod win {
    use std::cell::RefCell;
    use std::ffi::c_void;

    use chrono::Local;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, COLOR_BTNFACE, CreateFontIndirectW, DeleteObject, EndPaint, GetObjectW, HBRUSH,
        HFONT, HGDIOBJ, InvalidateRect, LOGFONTW, PAINTSTRUCT, ScreenToClient,
    };
    use windows::Win32::UI::Controls::{TBM_SETPOS, TBM_SETRANGE};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        EnableWindow, GetFocus, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT,
        TrackMouseEvent,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BS_PUSHBUTTON, CBN_SELCHANGE, CreateWindowExW, DefWindowProcW, DestroyWindow,
        DispatchMessageW, EN_KILLFOCUS, ES_AUTOHSCROLL, EnumChildWindows, GetClientRect,
        GetDlgItem, GetMessageW, GetParent, GetWindowRect, GetWindowTextW, HMENU, IDC_ARROW,
        IDC_HAND, KillTimer, LoadCursorW, MB_ICONQUESTION, MB_YESNO, MSG, MessageBoxW,
        PostQuitMessage, RegisterClassW, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER,
        SendDlgItemMessageW, SendMessageW, SetCursor, SetForegroundWindow, SetTimer, SetWindowPos,
        ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_COMMAND,
        WM_CTLCOLORBTN, WM_CTLCOLORDLG, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC,
        WM_DESTROY, WM_ERASEBKGND, WM_GETFONT, WM_HSCROLL, WM_INITDIALOG, WM_KEYDOWN,
        WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SETCURSOR,
        WM_SETFONT, WM_SHOWWINDOW, WM_SIZE, WM_TIMER, WM_VSCROLL, WNDCLASSW, WS_CAPTION, WS_CHILD,
        WS_EX_CLIENTEDGE, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    };
    use windows::core::PCWSTR;

    use crate::ecc::EccClient;
    use crate::ecc::config::is_builtin_preset;
    use crate::ecc::types::{
        CONTROL_MODE_CURVE, CONTROL_MODE_TARGET, CURVE_POINTS, Point, builtin_strategies,
    };
    use crate::resource::{
        IDC_FAN_CURVE_CANVAS, IDC_FAN_HISTORY_CANVAS, IDC_FAN_HISTORY_HINT_STATIC,
        IDC_FAN_HISTORY_RANGE_COMBO, IDC_FAN_HW_STATUS_STATIC, IDC_FAN_MANUAL_CHECK,
        IDC_FAN_MANUAL_SLIDER, IDC_FAN_MANUAL_VALUE_STATIC, IDC_FAN_MODE_CURVE_RADIO,
        IDC_FAN_MODE_TARGET_RADIO, IDC_FAN_OEM_RELEASE_CHECK, IDC_FAN_PRESET_ADD_BTN,
        IDC_FAN_PRESET_AUX_BTN, IDC_FAN_PRESET_COMBO, IDC_FAN_PRESET_SAVE_BTN, IDC_FAN_PT_SPEED_1,
        IDC_FAN_PT_SPEED_2, IDC_FAN_PT_SPEED_3, IDC_FAN_PT_SPEED_4, IDC_FAN_PT_SPEED_5,
        IDC_FAN_PT_TEMP_1, IDC_FAN_PT_TEMP_2, IDC_FAN_PT_TEMP_3, IDC_FAN_PT_TEMP_4,
        IDC_FAN_PT_TEMP_5, IDC_FAN_RESET_CURVE_BTN, IDC_FAN_STRATEGY_COMBO,
        IDC_FAN_TARGET_HYST_EDIT, IDC_FAN_TARGET_KP_EDIT, IDC_FAN_TARGET_TEMP_EDIT,
        IDC_FAN_TELEMETRY_STATIC,
    };
    use crate::ui::dialogs::fan_plots::render::{paint_curve_plot, paint_history_plot};
    use crate::ui::dialogs::fan_plots::{
        clamp_dragged_point, curve_plot_rect, hit_test_curve_point, xy_to_temp_speed,
    };
    use crate::ui::dialogs::helpers::{
        combo_get_sel, combo_reset_and_fill, enable_dlg_item, get_check, get_dlg_text,
        handle_mousewheel_scroll, handle_vscroll, measure_dialog_content_height, set_check,
        set_dlg_text, sync_vertical_scroll,
    };
    use crate::ui::dialogs::modern_chrome::{
        apply_modern_dialog_theme, handle_warm_ctlcolor, style_dialog_children,
    };
    use crate::ui::dialogs::options::with_draft;
    use crate::win32::{current_module, get_window_dpi, scale_dpi, to_wide};

    const FAN_REFRESH_TIMER_ID: usize = 77;
    const TBM_GETPOS: u32 = 0x0400; // WM_USER
    const WM_MOUSELEAVE: u32 = 0x02A3;

    const CURVE_PLOT_CLASS: &str = "TrafficMonitorEccCurvePlot";
    const HIST_PLOT_CLASS: &str = "TrafficMonitorEccHistPlot";

    const RANGE_MINUTES: [i32; 8] = [1, 5, 15, 30, 60, 120, 240, 480];
    const RANGE_LABELS: [&str; 8] = [
        "1 分钟",
        "5 分钟",
        "15 分钟",
        "30 分钟",
        "1 小时",
        "2 小时",
        "4 小时",
        "8 小时",
    ];

    const PT_TEMP_IDS: [u16; CURVE_POINTS] = [
        IDC_FAN_PT_TEMP_1,
        IDC_FAN_PT_TEMP_2,
        IDC_FAN_PT_TEMP_3,
        IDC_FAN_PT_TEMP_4,
        IDC_FAN_PT_TEMP_5,
    ];
    const PT_SPEED_IDS: [u16; CURVE_POINTS] = [
        IDC_FAN_PT_SPEED_1,
        IDC_FAN_PT_SPEED_2,
        IDC_FAN_PT_SPEED_3,
        IDC_FAN_PT_SPEED_4,
        IDC_FAN_PT_SPEED_5,
    ];

    struct FanTabState {
        dlg: HWND,
        client: EccClient,
        curve_hwnd: HWND,
        hist_hwnd: HWND,
        preset_keys: Vec<String>,
        strategy_keys: Vec<String>,
        working_curve: Vec<Point>,
        dragging_pt: Option<usize>,
        hovered_pt: Option<usize>,
        hist_hover_x: Option<i32>,
        hist_tracking: bool,
        curve_tracking: bool,
        history_minutes: i32,
        syncing: bool,
    }

    struct FanControlLayout {
        hwnd: HWND,
        rect: RECT,
        font: HFONT,
    }

    struct FanLayoutState {
        controls: Vec<FanControlLayout>,
        base_view_width: Option<i32>,
        base_content_height: i32,
        scale: f32,
        scaled_fonts: Vec<HFONT>,
    }

    struct FanControlCapture<'a> {
        parent: HWND,
        controls: &'a mut Vec<FanControlLayout>,
    }

    thread_local! {
        static FAN_TAB: RefCell<Option<FanTabState>> = const { RefCell::new(None) };
        static FAN_SCROLL_Y: RefCell<i32> = const { RefCell::new(0) };
        static FAN_CONTENT_H: RefCell<i32> = const { RefCell::new(980) };
        static FAN_WHEEL_REMAINDER: RefCell<i32> = const { RefCell::new(0) };
        static FAN_LAYOUT: RefCell<Option<FanLayoutState>> = const { RefCell::new(None) };
    }

    pub fn save_fan_tab(dlg: HWND) {
        let _ = FAN_TAB.try_with(|c| {
            if let Ok(mut g) = c.try_borrow_mut()
                && let Some(st) = g.as_mut()
            {
                commit_target_edits(dlg, st);
                commit_curve_edits(dlg, st);
            }
        });
    }

    pub unsafe extern "system" fn fan_tab_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> isize {
        let content_h = FAN_CONTENT_H.with(|h| *h.borrow());
        match msg {
            WM_INITDIALOG => {
                let measured =
                    measure_dialog_content_height(hwnd, scale_dpi(14, get_window_dpi(hwnd)));
                FAN_CONTENT_H.with(|h| *h.borrow_mut() = measured);
                FAN_SCROLL_Y.with(|y| *y.borrow_mut() = 0);
                FAN_WHEEL_REMAINDER.with(|remainder| *remainder.borrow_mut() = 0);
                init_fan_tab(hwnd);
                style_dialog_children(hwnd, &[IDC_FAN_PRESET_SAVE_BTN]);
                capture_fan_layout(hwnd);
                // SAFETY: Starting 1-second live telemetry & chart refresh timer.
                unsafe {
                    let _ = SetTimer(hwnd, FAN_REFRESH_TIMER_ID, 1000, None);
                }
                1
            }
            WM_SIZE => {
                let mut scroll_y = FAN_SCROLL_Y.with(|y| *y.borrow());
                let measured_h = resize_fan_layout(hwnd, &mut scroll_y).unwrap_or(content_h);
                FAN_CONTENT_H.with(|height| *height.borrow_mut() = measured_h);
                sync_vertical_scroll(hwnd, &mut scroll_y, measured_h);
                FAN_SCROLL_Y.with(|y| *y.borrow_mut() = scroll_y);
                1
            }
            WM_SHOWWINDOW if wparam.0 != 0 => {
                let mut scroll_y = FAN_SCROLL_Y.with(|y| *y.borrow());
                sync_vertical_scroll(hwnd, &mut scroll_y, content_h);
                FAN_SCROLL_Y.with(|y| *y.borrow_mut() = scroll_y);
                1
            }
            WM_TIMER if wparam.0 == FAN_REFRESH_TIMER_ID => {
                refresh_live_telemetry(hwnd);
                1
            }
            WM_VSCROLL => {
                let mut scroll_y = FAN_SCROLL_Y.with(|y| *y.borrow());
                handle_vscroll(hwnd, wparam, &mut scroll_y, content_h);
                FAN_SCROLL_Y.with(|y| *y.borrow_mut() = scroll_y);
                1
            }
            WM_MOUSEWHEEL => {
                let mut scroll_y = FAN_SCROLL_Y.with(|y| *y.borrow());
                let mut wheel_remainder = FAN_WHEEL_REMAINDER.with(|r| *r.borrow());
                handle_mousewheel_scroll(
                    hwnd,
                    wparam,
                    &mut scroll_y,
                    content_h,
                    &mut wheel_remainder,
                );
                FAN_SCROLL_Y.with(|y| *y.borrow_mut() = scroll_y);
                FAN_WHEEL_REMAINDER.with(|r| *r.borrow_mut() = wheel_remainder);
                1
            }
            WM_HSCROLL => {
                handle_manual_slider(hwnd);
                1
            }
            WM_ERASEBKGND | WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN
            | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                handle_warm_ctlcolor(hwnd, msg, wparam).unwrap_or(0)
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as u16;
                let notify = ((wparam.0 >> 16) & 0xFFFF) as u16;
                if id == IDC_FAN_PRESET_ADD_BTN {
                    handle_preset_add_modal(hwnd);
                    return 1;
                }
                if id == IDC_FAN_PRESET_AUX_BTN {
                    handle_preset_aux_modal(hwnd);
                    return 1;
                }
                handle_fan_command(hwnd, id, notify);
                let _ = lparam;
                1
            }
            WM_DESTROY => {
                // SAFETY: Stopping refresh timer when Options dialog closes.
                unsafe {
                    let _ = KillTimer(hwnd, FAN_REFRESH_TIMER_ID);
                }
                release_fan_layout();
                FAN_TAB.with(|c| *c.borrow_mut() = None);
                0
            }
            _ => 0,
        }
    }

    unsafe extern "system" fn capture_fan_control(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: LPARAM points to the live capture context passed by `capture_fan_layout`.
        let capture = unsafe { &mut *(lparam.0 as *mut FanControlCapture<'_>) };
        if unsafe { GetParent(hwnd) }.ok() != Some(capture.parent) {
            return BOOL(1);
        }

        let mut screen_rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut screen_rect) }.is_err() {
            return BOOL(1);
        }
        let mut top_left = POINT {
            x: screen_rect.left,
            y: screen_rect.top,
        };
        let mut bottom_right = POINT {
            x: screen_rect.right,
            y: screen_rect.bottom,
        };
        unsafe {
            let _ = ScreenToClient(capture.parent, &mut top_left);
            let _ = ScreenToClient(capture.parent, &mut bottom_right);
        }
        let font =
            HFONT(unsafe { SendMessageW(hwnd, WM_GETFONT, WPARAM(0), LPARAM(0)) }.0 as *mut c_void);
        capture.controls.push(FanControlLayout {
            hwnd,
            rect: RECT {
                left: top_left.x,
                top: top_left.y,
                right: bottom_right.x,
                bottom: bottom_right.y,
            },
            font,
        });
        BOOL(1)
    }

    fn capture_fan_layout(hwnd: HWND) {
        let mut controls = Vec::new();
        let mut capture = FanControlCapture {
            parent: hwnd,
            controls: &mut controls,
        };
        // SAFETY: Enumerating page descendants and retaining only direct child controls.
        let _ = unsafe {
            EnumChildWindows(
                hwnd,
                Some(capture_fan_control),
                LPARAM((&mut capture as *mut FanControlCapture<'_>) as isize),
            )
        };
        let content_height = FAN_CONTENT_H.with(|height| *height.borrow());
        FAN_LAYOUT.with(|layout| {
            *layout.borrow_mut() = Some(FanLayoutState {
                controls,
                base_view_width: None,
                base_content_height: content_height,
                scale: 1.0,
                scaled_fonts: Vec::new(),
            });
        });
    }

    fn fan_layout_scale(base_width: i32, current_width: i32) -> f32 {
        let ratio = current_width.max(1) as f32 / base_width.max(1) as f32;
        ((ratio * 20.0).round() / 20.0).clamp(0.75, 1.6)
    }

    fn fan_effective_dpi(hwnd: HWND) -> i32 {
        let dpi = get_window_dpi(hwnd);
        FAN_LAYOUT.with(|layout| {
            layout
                .borrow()
                .as_ref()
                .map(|state| (dpi as f32 * state.scale).round() as i32)
                .unwrap_or(dpi)
        })
    }

    fn resize_fan_layout(hwnd: HWND, scroll_y: &mut i32) -> Option<i32> {
        let mut client_rect = RECT::default();
        // SAFETY: Reading current fan page client width for responsive scaling.
        if unsafe { GetClientRect(hwnd, &mut client_rect) }.is_err() {
            return None;
        }
        let current_width = client_rect.right - client_rect.left;
        FAN_LAYOUT.with(|cell| {
            let mut slot = cell.borrow_mut();
            let layout = slot.as_mut()?;
            let Some(base_width) = layout.base_view_width else {
                layout.base_view_width = Some(current_width.max(1));
                return Some(layout.base_content_height);
            };

            let next_scale = fan_layout_scale(base_width, current_width);
            let next_content_height =
                (layout.base_content_height as f32 * next_scale).round() as i32;
            if (next_scale - layout.scale).abs() < f32::EPSILON {
                return Some(next_content_height);
            }

            *scroll_y =
                ((*scroll_y as f32 * next_scale / layout.scale.max(0.01)).round() as i32).max(0);
            for control in &layout.controls {
                let left = (control.rect.left as f32 * next_scale).round() as i32;
                let top = (control.rect.top as f32 * next_scale).round() as i32 - *scroll_y;
                let width = ((control.rect.right - control.rect.left) as f32 * next_scale)
                    .round()
                    .max(1.0) as i32;
                let height = ((control.rect.bottom - control.rect.top) as f32 * next_scale)
                    .round()
                    .max(1.0) as i32;
                // SAFETY: Repositioning captured direct children within their fan page.
                let _ = unsafe {
                    SetWindowPos(
                        control.hwnd,
                        HWND::default(),
                        left,
                        top,
                        width,
                        height,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
            }
            apply_fan_font_scale(layout, next_scale);
            layout.scale = next_scale;
            Some(next_content_height)
        })
    }

    fn apply_fan_font_scale(layout: &mut FanLayoutState, scale: f32) {
        let previous_fonts = std::mem::take(&mut layout.scaled_fonts);
        let mut font_map: Vec<(HFONT, HFONT)> = Vec::new();
        for control in &layout.controls {
            if control.font.0.is_null() {
                continue;
            }
            let scaled_font = if let Some((_, scaled)) = font_map
                .iter()
                .find(|(original, _)| original.0 == control.font.0)
            {
                *scaled
            } else if (scale - 1.0).abs() < f32::EPSILON {
                control.font
            } else {
                let mut log_font = LOGFONTW::default();
                // SAFETY: Copying LOGFONTW metadata from the original dialog font handle.
                let copied = unsafe {
                    GetObjectW(
                        HGDIOBJ(control.font.0),
                        std::mem::size_of::<LOGFONTW>() as i32,
                        Some((&mut log_font as *mut LOGFONTW).cast()),
                    )
                };
                if copied == 0 {
                    control.font
                } else {
                    let height = (log_font.lfHeight as f32 * scale).round() as i32;
                    log_font.lfHeight = if log_font.lfHeight != 0 && height == 0 {
                        log_font.lfHeight.signum()
                    } else {
                        height
                    };
                    // SAFETY: Creating a temporary font with the scaled LOGFONTW dimensions.
                    let scaled = unsafe { CreateFontIndirectW(&log_font) };
                    if scaled.0.is_null() {
                        control.font
                    } else {
                        font_map.push((control.font, scaled));
                        scaled
                    }
                }
            };
            // SAFETY: Applying the selected font and asking the control to redraw.
            let _ = unsafe {
                SendMessageW(
                    control.hwnd,
                    WM_SETFONT,
                    WPARAM(scaled_font.0 as usize),
                    LPARAM(1),
                )
            };
        }
        layout.scaled_fonts = font_map.into_iter().map(|(_, font)| font).collect();
        for font in previous_fonts {
            // SAFETY: All controls now reference the new scaled fonts or their originals.
            let _ = unsafe { DeleteObject(HGDIOBJ(font.0)) };
        }
    }

    fn release_fan_layout() {
        FAN_LAYOUT.with(|cell| {
            if let Some(layout) = cell.borrow_mut().take() {
                for control in &layout.controls {
                    if !control.font.0.is_null() {
                        // SAFETY: Restoring each control's original dialog font before cleanup.
                        let _ = unsafe {
                            SendMessageW(
                                control.hwnd,
                                WM_SETFONT,
                                WPARAM(control.font.0 as usize),
                                LPARAM(0),
                            )
                        };
                    }
                }
                for font in layout.scaled_fonts {
                    // SAFETY: Releasing fonts owned by this fan page after restoring originals.
                    let _ = unsafe { DeleteObject(HGDIOBJ(font.0)) };
                }
            }
        });
    }

    fn init_fan_tab(dlg: HWND) {
        let Some(client) = with_draft(|d| d.ecc_client.clone()) else {
            return;
        };

        // Configure manual trackbar range 0..100
        // SAFETY: Standard Win32 trackbar range message.
        unsafe {
            let _ = SendDlgItemMessageW(
                dlg,
                i32::from(IDC_FAN_MANUAL_SLIDER),
                TBM_SETRANGE,
                WPARAM(1),
                LPARAM(100 << 16),
            );
        }

        // Populate strategy combobox
        let strats = builtin_strategies();
        let strat_labels: Vec<&str> = strats.iter().map(|s| s.label.as_str()).collect();
        combo_reset_and_fill(dlg, IDC_FAN_STRATEGY_COMBO, &strat_labels, 0);
        let strategy_keys: Vec<String> = strats.into_iter().map(|s| s.key).collect();

        // Populate history range combobox
        let state = client.panel_state(5);
        let history_minutes = state
            .config
            .time_entry
            .trim()
            .parse::<i32>()
            .unwrap_or(5)
            .clamp(1, 480);
        let range_idx = RANGE_MINUTES
            .iter()
            .position(|&m| m == history_minutes)
            .unwrap_or(1);
        combo_reset_and_fill(dlg, IDC_FAN_HISTORY_RANGE_COMBO, &RANGE_LABELS, range_idx);

        let curve_hwnd = create_plot_child(
            dlg,
            IDC_FAN_CURVE_CANVAS,
            CURVE_PLOT_CLASS,
            curve_plot_wnd_proc,
        );
        let hist_hwnd = create_plot_child(
            dlg,
            IDC_FAN_HISTORY_CANVAS,
            HIST_PLOT_CLASS,
            hist_plot_wnd_proc,
        );

        let mut st = FanTabState {
            dlg,
            client,
            curve_hwnd,
            hist_hwnd,
            preset_keys: Vec::new(),
            strategy_keys,
            working_curve: state.config.curve.clone(),
            dragging_pt: None,
            hovered_pt: None,
            hist_hover_x: None,
            hist_tracking: false,
            curve_tracking: false,
            history_minutes,
            syncing: false,
        };
        sync_controls_from_ecc(dlg, &mut st);
        FAN_TAB.with(|c| *c.borrow_mut() = Some(st));
        refresh_live_telemetry(dlg);
    }

    fn create_plot_child(
        dlg: HWND,
        placeholder_id: u16,
        class_name: &str,
        wnd_proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
    ) -> HWND {
        let hinst = current_module();
        let cls_w = to_wide(class_name);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst.into(),
            // SAFETY: Loading standard arrow cursor.
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            lpszClassName: PCWSTR(cls_w.as_ptr()),
            ..Default::default()
        };
        // SAFETY: Registering embedded child plot window class (idempotent).
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        let Ok(placeholder) = (unsafe { GetDlgItem(dlg, i32::from(placeholder_id)) }) else {
            return HWND::default();
        };
        let mut rc = RECT::default();
        // SAFETY: Converting placeholder screen rect into dialog client rect.
        unsafe {
            let _ = GetWindowRect(placeholder, &mut rc);
            let mut tl = POINT {
                x: rc.left,
                y: rc.top,
            };
            let mut br = POINT {
                x: rc.right,
                y: rc.bottom,
            };
            let _ = ScreenToClient(dlg, &mut tl);
            let _ = ScreenToClient(dlg, &mut br);
            let _ = ShowWindow(placeholder, SW_HIDE);
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls_w.as_ptr()),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE,
                tl.x,
                tl.y,
                (br.x - tl.x).max(40),
                (br.y - tl.y).max(40),
                dlg,
                None,
                hinst,
                None,
            )
            .unwrap_or_default()
        }
    }

    fn sync_controls_from_ecc(dlg: HWND, st: &mut FanTabState) {
        let state = st.client.panel_state(i64::from(st.history_minutes));
        let cfg = &state.config;
        st.syncing = true;

        set_check(dlg, IDC_FAN_OEM_RELEASE_CHECK, state.oem_released);

        let is_target = cfg.control_mode == CONTROL_MODE_TARGET;
        set_check(dlg, IDC_FAN_MODE_CURVE_RADIO, !is_target);
        set_check(dlg, IDC_FAN_MODE_TARGET_RADIO, is_target);
        set_check(dlg, IDC_FAN_MANUAL_CHECK, cfg.manual_enabled);

        enable_dlg_item(dlg, IDC_FAN_MANUAL_SLIDER, cfg.manual_enabled);
        // SAFETY: Updating Win32 trackbar position.
        unsafe {
            let _ = SendDlgItemMessageW(
                dlg,
                i32::from(IDC_FAN_MANUAL_SLIDER),
                TBM_SETPOS,
                WPARAM(1),
                LPARAM(cfg.manual_speed.clamp(0, 100) as isize),
            );
        }
        set_dlg_text(
            dlg,
            IDC_FAN_MANUAL_VALUE_STATIC,
            &format!("{}%", cfg.manual_speed.clamp(0, 100)),
        );

        if st.dragging_pt.is_none() {
            st.working_curve = cfg.curve.clone();
        }

        // Rebuild preset combobox
        let ordered = cfg.ordered_presets();
        let modified = is_preset_modified(cfg, &st.working_curve);
        let mut labels = Vec::with_capacity(ordered.len());
        let mut active_idx = 0usize;
        st.preset_keys.clear();
        for (i, (k, label)) in ordered.iter().enumerate() {
            st.preset_keys.push(k.clone());
            if k == &cfg.active_preset {
                active_idx = i;
                labels.push(if modified {
                    format!("{label} (已修改)")
                } else {
                    label.clone()
                });
            } else {
                labels.push(label.clone());
            }
        }
        let label_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        combo_reset_and_fill(dlg, IDC_FAN_PRESET_COMBO, &label_refs, active_idx);
        set_dlg_text(
            dlg,
            IDC_FAN_PRESET_AUX_BTN,
            if is_builtin_preset(&cfg.active_preset) {
                "恢复默认"
            } else {
                "删除挡位"
            },
        );

        // Strategy combobox
        if let Some(s_idx) = st.strategy_keys.iter().position(|k| k == &cfg.strategy) {
            let strats = builtin_strategies();
            let s_refs: Vec<&str> = strats.iter().map(|s| s.label.as_str()).collect();
            combo_reset_and_fill(dlg, IDC_FAN_STRATEGY_COMBO, &s_refs, s_idx);
        }

        // Target temperature edits
        enable_dlg_item(dlg, IDC_FAN_TARGET_TEMP_EDIT, is_target);
        enable_dlg_item(dlg, IDC_FAN_TARGET_HYST_EDIT, is_target);
        enable_dlg_item(dlg, IDC_FAN_TARGET_KP_EDIT, is_target);
        set_edit_if_unfocused(
            dlg,
            IDC_FAN_TARGET_TEMP_EDIT,
            &format!("{:.0}", cfg.target_temp),
        );
        set_edit_if_unfocused(
            dlg,
            IDC_FAN_TARGET_HYST_EDIT,
            &format!("{:.1}", cfg.target_hysteresis),
        );
        set_edit_if_unfocused(
            dlg,
            IDC_FAN_TARGET_KP_EDIT,
            &format!("{:.1}", cfg.target_kp),
        );

        // 5-point curve edits
        for i in 0..CURVE_POINTS {
            if let Some(&[t, s]) = st.working_curve.get(i) {
                set_edit_if_unfocused(dlg, PT_TEMP_IDS[i], &format!("{t:.0}"));
                set_edit_if_unfocused(dlg, PT_SPEED_IDS[i], &format!("{s:.0}"));
            }
        }

        st.syncing = false;
        invalidate_plot(st.curve_hwnd);
        invalidate_plot(st.hist_hwnd);
    }

    fn refresh_live_telemetry(dlg: HWND) {
        let _ = FAN_TAB.try_with(|c| {
            if let Ok(g) = c.try_borrow()
                && let Some(st) = g.as_ref()
            {
                let state = st.client.panel_state(i64::from(st.history_minutes));
                let hw_txt = if state.oem_released {
                    "状态: 已释放交还原厂 EC 自动控制（0xFF）".to_owned()
                } else if !state.hardware_ready {
                    format!(
                        "状态: {}",
                        state.hardware_error.as_deref().unwrap_or("PawnIO 未就绪")
                    )
                } else {
                    let ago = (Local::now() - state.latest.last_ec_write)
                        .num_seconds()
                        .max(0);
                    format!("状态: PawnIO 已就绪 (0x2C/0x2D) · 上次写入 {ago} 秒前")
                };
                set_dlg_text(dlg, IDC_FAN_HW_STATUS_STATIC, &hw_txt);

                let cpu_s = state
                    .latest
                    .cpu
                    .map_or_else(|| "--".to_owned(), |v| format!("{v:.0}°C"));
                let gpu_s = state
                    .latest
                    .gpu
                    .map_or_else(|| "--".to_owned(), |v| format!("{v:.0}°C"));
                let spd_s = if state.oem_released {
                    "原厂".to_owned()
                } else if let Some(sp) = state.latest.speed {
                    if sp >= 0xFF {
                        "高温保护".to_owned()
                    } else {
                        format!("{sp}%")
                    }
                } else {
                    "--".to_owned()
                };
                let rpm_s = match (state.cpu_rpm, state.gpu_rpm) {
                    (Some(a), Some(b)) => format!("{a} / {b} RPM"),
                    (Some(a), None) => format!("{a} RPM"),
                    (None, Some(b)) => format!("{b} RPM"),
                    (None, None) => "-- RPM".to_owned(),
                };
                set_dlg_text(
                    dlg,
                    IDC_FAN_TELEMETRY_STATIC,
                    &format!("CPU: {cpu_s}  |  GPU: {gpu_s}  |  占空比: {spd_s}  |  转速: {rpm_s}"),
                );
                invalidate_plot(st.curve_hwnd);
                invalidate_plot(st.hist_hwnd);
            }
        });
    }

    fn handle_manual_slider(dlg: HWND) {
        let _ = FAN_TAB.try_with(|c| {
            if let Ok(mut g) = c.try_borrow_mut()
                && let Some(st) = g.as_mut()
            {
                if st.syncing {
                    return;
                }
                // SAFETY: Reading Win32 trackbar current position.
                let pos = unsafe {
                    SendDlgItemMessageW(
                        dlg,
                        i32::from(IDC_FAN_MANUAL_SLIDER),
                        TBM_GETPOS,
                        WPARAM(0),
                        LPARAM(0),
                    )
                }
                .0 as i32;
                let spd = pos.clamp(0, 100);
                set_dlg_text(dlg, IDC_FAN_MANUAL_VALUE_STATIC, &format!("{spd}%"));
                if get_check(dlg, IDC_FAN_MANUAL_CHECK) {
                    let _ = st.client.set_manual(true, spd);
                }
            }
        });
    }

    fn handle_fan_command(dlg: HWND, id: u16, notify: u16) {
        let _ = FAN_TAB.try_with(|c| {
            if let Ok(mut g) = c.try_borrow_mut()
                && let Some(st) = g.as_mut()
            {
                if st.syncing {
                    return;
                }
                match id {
                    IDC_FAN_OEM_RELEASE_CHECK => {
                        if get_check(dlg, IDC_FAN_OEM_RELEASE_CHECK) {
                            st.client.release_to_oem();
                        } else {
                            st.client.reclaim_from_oem();
                        }
                        sync_controls_from_ecc(dlg, st);
                    }
                    IDC_FAN_MODE_CURVE_RADIO => {
                        let _ = st.client.set_control_mode(CONTROL_MODE_CURVE);
                        sync_controls_from_ecc(dlg, st);
                    }
                    IDC_FAN_MODE_TARGET_RADIO => {
                        let _ = st.client.set_control_mode(CONTROL_MODE_TARGET);
                        sync_controls_from_ecc(dlg, st);
                    }
                    IDC_FAN_MANUAL_CHECK => {
                        let on = get_check(dlg, IDC_FAN_MANUAL_CHECK);
                        // SAFETY: Reading Win32 trackbar position.
                        let spd = unsafe {
                            SendDlgItemMessageW(
                                dlg,
                                i32::from(IDC_FAN_MANUAL_SLIDER),
                                TBM_GETPOS,
                                WPARAM(0),
                                LPARAM(0),
                            )
                        }
                        .0 as i32;
                        let _ = st.client.set_manual(on, spd.clamp(0, 100));
                        sync_controls_from_ecc(dlg, st);
                    }
                    IDC_FAN_PRESET_COMBO if notify == CBN_SELCHANGE as u16 => {
                        let idx = combo_get_sel(dlg, IDC_FAN_PRESET_COMBO);
                        if let Some(key) = st.preset_keys.get(idx).cloned() {
                            let _ = st.client.apply_preset(&key);
                            sync_controls_from_ecc(dlg, st);
                        }
                    }
                    IDC_FAN_PRESET_SAVE_BTN => {
                        let key = st.client.ui_snapshot().active_preset_key;
                        let _ = st.client.save_preset(&key);
                        sync_controls_from_ecc(dlg, st);
                    }
                    IDC_FAN_STRATEGY_COMBO if notify == CBN_SELCHANGE as u16 => {
                        let idx = combo_get_sel(dlg, IDC_FAN_STRATEGY_COMBO);
                        if let Some(key) = st.strategy_keys.get(idx).cloned() {
                            let _ = st.client.update_strategy(&key);
                            sync_controls_from_ecc(dlg, st);
                        }
                    }
                    IDC_FAN_RESET_CURVE_BTN => {
                        let _ = st.client.reset_to_balanced_curve();
                        sync_controls_from_ecc(dlg, st);
                    }
                    IDC_FAN_TARGET_TEMP_EDIT
                    | IDC_FAN_TARGET_HYST_EDIT
                    | IDC_FAN_TARGET_KP_EDIT
                        if notify == EN_KILLFOCUS as u16 =>
                    {
                        commit_target_edits(dlg, st);
                    }
                    IDC_FAN_HISTORY_RANGE_COMBO if notify == CBN_SELCHANGE as u16 => {
                        let idx = combo_get_sel(dlg, IDC_FAN_HISTORY_RANGE_COMBO);
                        if let Some(&min) = RANGE_MINUTES.get(idx) {
                            st.history_minutes = min;
                            let _ = st.client.update_time_entry(min);
                            invalidate_plot(st.hist_hwnd);
                        }
                    }
                    x if (PT_TEMP_IDS.contains(&x) || PT_SPEED_IDS.contains(&x))
                        && notify == EN_KILLFOCUS as u16 =>
                    {
                        commit_curve_edits(dlg, st);
                    }
                    _ => {}
                }
            }
        });
    }

    fn commit_target_edits(dlg: HWND, st: &mut FanTabState) {
        let cur = st.client.panel_state(1).config;
        let t = get_dlg_text(dlg, IDC_FAN_TARGET_TEMP_EDIT)
            .trim()
            .parse::<f64>()
            .unwrap_or(cur.target_temp)
            .clamp(45.0, 90.0);
        let h = get_dlg_text(dlg, IDC_FAN_TARGET_HYST_EDIT)
            .trim()
            .parse::<f64>()
            .unwrap_or(cur.target_hysteresis)
            .clamp(0.5, 10.0);
        let k = get_dlg_text(dlg, IDC_FAN_TARGET_KP_EDIT)
            .trim()
            .parse::<f64>()
            .unwrap_or(cur.target_kp)
            .clamp(0.5, 20.0);
        if (t - cur.target_temp).abs() > 0.01
            || (h - cur.target_hysteresis).abs() > 0.01
            || (k - cur.target_kp).abs() > 0.01
        {
            let _ = st.client.update_target_params(t, h, k);
            sync_controls_from_ecc(dlg, st);
        }
    }

    fn commit_curve_edits(dlg: HWND, st: &mut FanTabState) {
        let mut edited = Vec::with_capacity(CURVE_POINTS);
        for i in 0..CURVE_POINTS {
            let def = st.working_curve.get(i).copied().unwrap_or([50.0, 40.0]);
            let t = get_dlg_text(dlg, PT_TEMP_IDS[i])
                .trim()
                .parse::<f64>()
                .unwrap_or(def[0]);
            let s = get_dlg_text(dlg, PT_SPEED_IDS[i])
                .trim()
                .parse::<f64>()
                .unwrap_or(def[1]);
            edited.push([t, s]);
        }
        if edited != st.working_curve
            && let Ok(cfg) = st.client.update_curve(edited)
        {
            st.working_curve = cfg.curve;
            sync_controls_from_ecc(dlg, st);
        }
    }

    fn handle_preset_add_modal(dlg: HWND) {
        let client = FAN_TAB
            .try_with(|c| {
                c.try_borrow()
                    .ok()
                    .and_then(|g| g.as_ref().map(|s| s.client.clone()))
            })
            .ok()
            .flatten();
        let Some(client) = client else {
            return;
        };
        // SAFETY: Querying parent dialog's exact native HFONT so the prompt matches seamlessly.
        let font =
            HFONT(unsafe { SendMessageW(dlg, WM_GETFONT, WPARAM(0), LPARAM(0)) }.0 as *mut c_void);
        if let Some(name) = prompt_new_preset_name(dlg, font, get_window_dpi(dlg)) {
            let _ = client.add_preset(&name);
            let _ = FAN_TAB.try_with(|c| {
                if let Ok(mut g) = c.try_borrow_mut()
                    && let Some(st) = g.as_mut()
                {
                    sync_controls_from_ecc(dlg, st);
                }
            });
        }
    }

    fn handle_preset_aux_modal(dlg: HWND) {
        let client = FAN_TAB
            .try_with(|c| {
                c.try_borrow()
                    .ok()
                    .and_then(|g| g.as_ref().map(|s| s.client.clone()))
            })
            .ok()
            .flatten();
        let Some(client) = client else {
            return;
        };
        let snap = client.ui_snapshot();
        let key = snap.active_preset_key;
        let label = snap.active_preset_label;
        let is_builtin = is_builtin_preset(&key);
        let msg = if is_builtin {
            format!("确认将内置挡位「{label}」恢复为出厂默认参数？")
        } else {
            format!("确认删除自定义挡位「{label}」？")
        };
        let m_w = to_wide(&msg);
        let t_w = to_wide("风扇挡位确认");
        // SAFETY: Showing native confirmation message box without holding FAN_TAB borrow.
        let ans = unsafe {
            MessageBoxW(
                dlg,
                PCWSTR(m_w.as_ptr()),
                PCWSTR(t_w.as_ptr()),
                MB_YESNO | MB_ICONQUESTION,
            )
        };
        if ans.0 == 6 {
            if is_builtin {
                let _ = client.restore_preset(&key);
            } else {
                let _ = client.delete_preset(&key);
            }
            let _ = FAN_TAB.try_with(|c| {
                if let Ok(mut g) = c.try_borrow_mut()
                    && let Some(st) = g.as_mut()
                {
                    sync_controls_from_ecc(dlg, st);
                }
            });
        }
    }

    // ---- Child Plot Window Procedures (Curve & History) ----

    unsafe extern "system" fn curve_plot_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let mut rc = RECT::default();
                // SAFETY: Standard BeginPaint/EndPaint on child curve plot HWND.
                let dc = unsafe {
                    let _ = GetClientRect(hwnd, &mut rc);
                    BeginPaint(hwnd, &mut ps)
                };
                let dpi = fan_effective_dpi(hwnd);
                let _ = FAN_TAB.try_with(|c| {
                    if let Ok(g) = c.try_borrow()
                        && let Some(st) = g.as_ref()
                    {
                        let state = st.client.panel_state(1);
                        paint_curve_plot(
                            dc,
                            rc.right - rc.left,
                            rc.bottom - rc.top,
                            dpi,
                            &st.working_curve,
                            state.latest.target_temp,
                            st.dragging_pt,
                            st.hovered_pt,
                        );
                    }
                });
                // SAFETY: Completing BeginPaint started above.
                let _ = unsafe { EndPaint(hwnd, &ps) };
                LRESULT(0)
            }
            WM_SETCURSOR => {
                let hand = FAN_TAB
                    .try_with(|c| {
                        c.try_borrow()
                            .ok()
                            .and_then(|g| {
                                g.as_ref()
                                    .map(|s| s.dragging_pt.is_some() || s.hovered_pt.is_some())
                            })
                            .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if hand {
                    // SAFETY: Setting hand cursor over draggable curve node.
                    unsafe {
                        if let Ok(cur) = LoadCursorW(None, IDC_HAND) {
                            let _ = SetCursor(cur);
                            return LRESULT(1);
                        }
                    }
                }
                // SAFETY: Default cursor handling.
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_LBUTTONDOWN => {
                let mx = (lparam.0 & 0xFFFF) as i16 as i32;
                let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut rc = RECT::default();
                // SAFETY: Querying child plot size.
                let _ = unsafe { GetClientRect(hwnd, &mut rc) };
                let dpi = fan_effective_dpi(hwnd);
                let _ = FAN_TAB.try_with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut()
                        && let Some(st) = g.as_mut()
                        && let Some(idx) = hit_test_curve_point(
                            rc.right - rc.left,
                            rc.bottom - rc.top,
                            dpi,
                            &st.working_curve,
                            mx,
                            my,
                        )
                    {
                        st.dragging_pt = Some(idx);
                        st.hovered_pt = Some(idx);
                        // SAFETY: Capturing mouse during drag.
                        unsafe {
                            let _ = SetCapture(hwnd);
                        }
                        invalidate_plot(hwnd);
                    }
                });
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let mx = (lparam.0 & 0xFFFF) as i16 as i32;
                let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut rc = RECT::default();
                // SAFETY: Querying child plot size.
                let _ = unsafe { GetClientRect(hwnd, &mut rc) };
                let w = rc.right - rc.left;
                let h = rc.bottom - rc.top;
                let dpi = fan_effective_dpi(hwnd);
                let _ = FAN_TAB.try_with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut()
                        && let Some(st) = g.as_mut()
                    {
                        if !st.curve_tracking {
                            let mut tme = TRACKMOUSEEVENT {
                                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: hwnd,
                                dwHoverTime: 0,
                            };
                            // SAFETY: Tracking mouse leave on curve plot.
                            if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
                                st.curve_tracking = true;
                            }
                        }
                        if let Some(idx) = st.dragging_pt {
                            let plot = curve_plot_rect(w, h, dpi);
                            let (rt, rs) = xy_to_temp_speed(plot, mx, my);
                            let clamped = clamp_dragged_point(&st.working_curve, idx, rt, rs);
                            if let Some(slot) = st.working_curve.get_mut(idx) {
                                *slot = clamped;
                            }
                            st.syncing = true;
                            set_dlg_text(st.dlg, PT_TEMP_IDS[idx], &format!("{:.0}", clamped[0]));
                            set_dlg_text(st.dlg, PT_SPEED_IDS[idx], &format!("{:.0}", clamped[1]));
                            st.syncing = false;
                            invalidate_plot(hwnd);
                        } else {
                            let hov = hit_test_curve_point(w, h, dpi, &st.working_curve, mx, my);
                            if hov != st.hovered_pt {
                                st.hovered_pt = hov;
                                invalidate_plot(hwnd);
                            }
                        }
                    }
                });
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let _ = FAN_TAB.try_with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut()
                        && let Some(st) = g.as_mut()
                        && st.dragging_pt.take().is_some()
                    {
                        // SAFETY: Releasing mouse capture at drag end.
                        let _ = unsafe { ReleaseCapture() };
                        if let Ok(cfg) = st.client.update_curve(st.working_curve.clone()) {
                            st.working_curve = cfg.curve;
                        }
                        let dlg = st.dlg;
                        sync_controls_from_ecc(dlg, st);
                    }
                });
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                // SAFETY: Forwarding mouse wheel to parent tab dialog for smooth page scrolling.
                if let Ok(parent) = unsafe { GetParent(hwnd) } {
                    let _ = unsafe { SendMessageW(parent, WM_MOUSEWHEEL, wparam, lparam) };
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                let _ = FAN_TAB.try_with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut()
                        && let Some(st) = g.as_mut()
                    {
                        st.curve_tracking = false;
                        if st.hovered_pt.take().is_some() {
                            invalidate_plot(hwnd);
                        }
                    }
                });
                LRESULT(0)
            }
            // SAFETY: Default child plot window procedure.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    unsafe extern "system" fn hist_plot_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let mut rc = RECT::default();
                // SAFETY: Standard BeginPaint/EndPaint on child history plot HWND.
                let dc = unsafe {
                    let _ = GetClientRect(hwnd, &mut rc);
                    BeginPaint(hwnd, &mut ps)
                };
                let dpi = fan_effective_dpi(hwnd);
                let mut hint_update: Option<(HWND, String)> = None;
                let _ = FAN_TAB.try_with(|c| {
                    if let Ok(g) = c.try_borrow()
                        && let Some(st) = g.as_ref()
                    {
                        let state = st.client.panel_state(i64::from(st.history_minutes));
                        if let Some(tip) = paint_history_plot(
                            dc,
                            rc.right - rc.left,
                            rc.bottom - rc.top,
                            dpi,
                            &state.history,
                            st.history_minutes,
                            st.hist_hover_x,
                        ) {
                            hint_update = Some((st.dlg, tip));
                        } else if st.hist_hover_x.is_none() {
                            hint_update = Some((
                                st.dlg,
                                format!("共 {} 条采样 · 悬停曲线查看详情", state.history.len()),
                            ));
                        }
                    }
                });
                // SAFETY: Completing BeginPaint started above.
                let _ = unsafe { EndPaint(hwnd, &ps) };
                if let Some((dlg, tip)) = hint_update {
                    set_dlg_text(dlg, IDC_FAN_HISTORY_HINT_STATIC, &tip);
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let mx = (lparam.0 & 0xFFFF) as i16 as i32;
                let _ = FAN_TAB.try_with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut()
                        && let Some(st) = g.as_mut()
                    {
                        if !st.hist_tracking {
                            let mut tme = TRACKMOUSEEVENT {
                                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: hwnd,
                                dwHoverTime: 0,
                            };
                            // SAFETY: Tracking mouse leave on history plot.
                            if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
                                st.hist_tracking = true;
                            }
                        }
                        if st.hist_hover_x != Some(mx) {
                            st.hist_hover_x = Some(mx);
                            invalidate_plot(hwnd);
                        }
                    }
                });
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                // SAFETY: Forwarding mouse wheel to parent tab dialog for smooth page scrolling.
                if let Ok(parent) = unsafe { GetParent(hwnd) } {
                    let _ = unsafe { SendMessageW(parent, WM_MOUSEWHEEL, wparam, lparam) };
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                let _ = FAN_TAB.try_with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut()
                        && let Some(st) = g.as_mut()
                    {
                        st.hist_tracking = false;
                        if st.hist_hover_x.take().is_some() {
                            invalidate_plot(hwnd);
                        }
                    }
                });
                LRESULT(0)
            }
            // SAFETY: Default child plot window procedure.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn invalidate_plot(hwnd: HWND) {
        if !hwnd.0.is_null() {
            // SAFETY: Requesting repaint of child plot window.
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
    }

    fn set_edit_if_unfocused(dlg: HWND, id: u16, text: &str) {
        if let Ok(ctrl) = unsafe { GetDlgItem(dlg, i32::from(id)) }
            && unsafe { GetFocus() } == ctrl
        {
            return;
        }
        set_dlg_text(dlg, id, text);
    }

    fn is_preset_modified(cfg: &crate::ecc::config::EccConfig, curve: &[Point]) -> bool {
        let Some(p) = cfg.presets.get(&cfg.active_preset) else {
            return false;
        };
        if p.strategy != cfg.strategy || p.curve.len() != curve.len() {
            return true;
        }
        p.curve
            .iter()
            .zip(curve.iter())
            .any(|(a, b)| (a[0] - b[0]).abs() > 0.25 || (a[1] - b[1]).abs() > 0.25)
    }

    // ---- Lightweight native modal input dialog for creating a custom preset ----

    const PROMPT_CLASS: &str = "TrafficMonitorEccPresetPrompt";
    const ID_PROMPT_EDIT: u16 = 7001;
    const ID_PROMPT_OK: u16 = 7002;
    const ID_PROMPT_CANCEL: u16 = 7003;

    struct PromptState {
        edit: HWND,
        result: Option<String>,
        done: bool,
    }

    thread_local! {
        static PROMPT: RefCell<Option<PromptState>> = const { RefCell::new(None) };
    }

    fn prompt_new_preset_name(owner: HWND, font: HFONT, dpi: i32) -> Option<String> {
        let s = |px: i32| scale_dpi(px, dpi);
        let cls_w = to_wide(PROMPT_CLASS);
        let hinst = current_module();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(prompt_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(cls_w.as_ptr()),
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as *mut c_void),
            ..Default::default()
        };
        // SAFETY: Registering modal prompt window class.
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        let w = s(320);
        let h = s(142);
        let mut owner_rc = RECT::default();
        // SAFETY: Querying owner rect to center prompt.
        let _ = unsafe { GetWindowRect(owner, &mut owner_rc) };
        let x = owner_rc.left + ((owner_rc.right - owner_rc.left) - w) / 2;
        let y = owner_rc.top + ((owner_rc.bottom - owner_rc.top) - h) / 2;

        let title_w = to_wide("新建自定义挡位");
        // SAFETY: Creating centered native modal popup.
        let Ok(dlg) = (unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                WS_POPUP | WS_CAPTION | WS_SYSMENU,
                x,
                y,
                w,
                h,
                owner,
                None,
                hinst,
                None,
            )
        }) else {
            return None;
        };

        let static_cls = to_wide("STATIC");
        let edit_cls = to_wide("EDIT");
        let btn_cls = to_wide("BUTTON");
        let lbl_txt = to_wide("请输入新挡位名称（保存当前曲线与策略）：");
        let ok_txt = to_wide("确定");
        let cancel_txt = to_wide("取消");

        // SAFETY: Creating child controls inside newly created prompt dialog.
        let edit = unsafe {
            let lbl = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(static_cls.as_ptr()),
                PCWSTR(lbl_txt.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                s(14),
                s(14),
                w - s(36),
                s(20),
                dlg,
                None,
                hinst,
                None,
            )
            .unwrap_or_default();
            let ed = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                PCWSTR(edit_cls.as_ptr()),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                s(14),
                s(38),
                w - s(36),
                s(24),
                dlg,
                HMENU(ID_PROMPT_EDIT as usize as *mut c_void),
                hinst,
                None,
            )
            .unwrap_or_default();
            let ok = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(ok_txt.as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                w - s(166),
                s(74),
                s(68),
                s(26),
                dlg,
                HMENU(ID_PROMPT_OK as usize as *mut c_void),
                hinst,
                None,
            )
            .unwrap_or_default();
            let cancel = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(cancel_txt.as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                w - s(90),
                s(74),
                s(68),
                s(26),
                dlg,
                HMENU(ID_PROMPT_CANCEL as usize as *mut c_void),
                hinst,
                None,
            )
            .unwrap_or_default();
            if !font.0.is_null() {
                for ctl in [lbl, ed, ok, cancel] {
                    let _ = SendMessageW(ctl, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
                }
            }
            ed
        };
        apply_modern_dialog_theme(dlg, &[ID_PROMPT_OK]);

        PROMPT.with(|c| {
            *c.borrow_mut() = Some(PromptState {
                edit,
                result: None,
                done: false,
            });
        });

        // SAFETY: Running nested modal message loop while disabling owner dialog.
        unsafe {
            let _ = EnableWindow(owner, BOOL(0));
            let _ = ShowWindow(dlg, SW_SHOW);
            let _ = SetFocus(edit);
            let mut msg = MSG::default();
            loop {
                let done = PROMPT.with(|c| c.borrow().as_ref().is_none_or(|p| p.done));
                if done {
                    break;
                }
                if !GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                    PostQuitMessage(msg.wParam.0 as i32);
                    break;
                }
                if msg.message == WM_KEYDOWN && msg.wParam.0 == 0x0D {
                    let _ = SendMessageW(
                        dlg,
                        WM_COMMAND,
                        WPARAM(usize::from(ID_PROMPT_OK)),
                        LPARAM(0),
                    );
                    continue;
                }
                if msg.message == WM_KEYDOWN && msg.wParam.0 == 0x1B {
                    let _ = SendMessageW(
                        dlg,
                        WM_COMMAND,
                        WPARAM(usize::from(ID_PROMPT_CANCEL)),
                        LPARAM(0),
                    );
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = EnableWindow(owner, BOOL(1));
            let _ = DestroyWindow(dlg);
            let _ = SetForegroundWindow(owner);
        }

        PROMPT.with(|c| c.borrow_mut().take().and_then(|p| p.result))
    }

    unsafe extern "system" fn prompt_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_ERASEBKGND | WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN
            | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                if let Some(res) = handle_warm_ctlcolor(hwnd, msg, wparam) {
                    return LRESULT(res);
                }
                // SAFETY: Fallback to DefWindowProcW.
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as u16;
                if id == ID_PROMPT_OK {
                    let _ = PROMPT.try_with(|c| {
                        if let Ok(mut g) = c.try_borrow_mut()
                            && let Some(p) = g.as_mut()
                        {
                            let mut buf = [0u16; 128];
                            // SAFETY: Reading prompt text into fixed buffer.
                            let len = unsafe { GetWindowTextW(p.edit, &mut buf) } as usize;
                            let txt = String::from_utf16_lossy(&buf[..len.min(buf.len())])
                                .trim()
                                .to_owned();
                            if !txt.is_empty() {
                                p.result = Some(txt);
                            }
                            p.done = true;
                        }
                    });
                    return LRESULT(0);
                }
                if id == ID_PROMPT_CANCEL {
                    let _ = PROMPT.try_with(|c| {
                        if let Ok(mut g) = c.try_borrow_mut()
                            && let Some(p) = g.as_mut()
                        {
                            p.done = true;
                        }
                    });
                    return LRESULT(0);
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = PROMPT.try_with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut()
                        && let Some(p) = g.as_mut()
                    {
                        p.done = true;
                    }
                });
                LRESULT(0)
            }
            // SAFETY: Default window procedure for modal prompt.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    #[cfg(test)]
    mod layout_tests {
        use super::fan_layout_scale;

        #[test]
        fn scales_down_with_a_smaller_window_and_keeps_readable_floor() {
            assert_eq!(fan_layout_scale(400, 320), 0.8);
            assert_eq!(fan_layout_scale(400, 100), 0.75);
        }

        #[test]
        fn scales_up_and_caps_extreme_window_sizes() {
            assert_eq!(fan_layout_scale(400, 500), 1.25);
            assert_eq!(fan_layout_scale(400, 1000), 1.6);
        }
    }
}

#[cfg(windows)]
pub use win::{fan_tab_proc, save_fan_tab};
