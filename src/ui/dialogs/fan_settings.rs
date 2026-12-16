//! Modern zero-scroll Warm Paper & Terracotta Fan Control dashboard embedded directly inside
//! TrafficMonitor's Options dialog (`IDD_FAN_SETTINGS_DIALOG`).

#[cfg(windows)]
mod win {
    use std::cell::RefCell;
    use std::ffi::c_void;

    use chrono::Local;
    use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, COLOR_BTNFACE, EndPaint, HBRUSH, HFONT, InvalidateRect, PAINTSTRUCT,
        SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
    };
    use windows::Win32::UI::Controls::{TBM_SETPOS, TBM_SETRANGE};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        EnableWindow, GetFocus, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT,
        TrackMouseEvent,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BS_PUSHBUTTON, CBN_SELCHANGE, CreateWindowExW, DefWindowProcW, DestroyWindow,
        DispatchMessageW, EN_KILLFOCUS, ES_AUTOHSCROLL, EnumChildWindows, GWL_STYLE, GetClientRect,
        GetDlgItem, GetMessageW, GetParent, GetWindowLongW, GetWindowRect, GetWindowTextW, HMENU,
        IDC_ARROW, IDC_HAND, KillTimer, LoadCursorW, MB_ICONQUESTION, MB_YESNO, MSG, MessageBoxW,
        MoveWindow, PostQuitMessage, RegisterClassW, SW_HIDE, SW_SHOW, SendDlgItemMessageW,
        SendMessageW, SetCursor, SetForegroundWindow, SetTimer, SetWindowLongW, ShowWindow,
        TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN,
        WM_CTLCOLORDLG, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY,
        WM_ERASEBKGND, WM_GETFONT, WM_HSCROLL, WM_INITDIALOG, WM_KEYDOWN, WM_LBUTTONDOWN,
        WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WM_SETFONT, WM_SHOWWINDOW, WM_SIZE,
        WM_TIMER, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CLIENTEDGE, WS_POPUP,
        WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    };
    use windows::core::PCWSTR;

    use crate::ecc::EccClient;
    use crate::ecc::config::is_builtin_preset;
    use crate::ecc::types::{
        CONTROL_MODE_CURVE, CONTROL_MODE_TARGET, CURVE_POINTS, Point, builtin_strategies,
    };
    use crate::resource::{
        IDC_FAN_MANUAL_SLIDER, IDC_FAN_PRESET_ADD_BTN, IDC_FAN_PRESET_AUX_BTN,
        IDC_FAN_PRESET_COMBO, IDC_FAN_PRESET_SAVE_BTN, IDC_FAN_PT_SPEED_1, IDC_FAN_PT_SPEED_2,
        IDC_FAN_PT_SPEED_3, IDC_FAN_PT_SPEED_4, IDC_FAN_PT_SPEED_5, IDC_FAN_PT_TEMP_1,
        IDC_FAN_PT_TEMP_2, IDC_FAN_PT_TEMP_3, IDC_FAN_PT_TEMP_4, IDC_FAN_PT_TEMP_5,
        IDC_FAN_RESET_CURVE_BTN, IDC_FAN_STRATEGY_COMBO, IDC_FAN_TARGET_HYST_EDIT,
        IDC_FAN_TARGET_KP_EDIT, IDC_FAN_TARGET_TEMP_EDIT,
    };
    use crate::ui::dialogs::fan_dashboard::{
        ChartTab, DashHit, DashSnapshot, FanDashLayout, FanMode, paint_fan_dashboard,
    };
    use crate::ui::dialogs::fan_plots::render::{paint_curve_plot, paint_history_plot};
    use crate::ui::dialogs::fan_plots::{
        clamp_dragged_point, curve_plot_rect, hit_test_curve_point, xy_to_temp_speed,
    };
    use crate::ui::dialogs::helpers::{
        combo_get_sel, combo_reset_and_fill, get_dlg_text, set_dlg_text,
    };
    use crate::ui::dialogs::modern_chrome::{
        apply_modern_dialog_theme, handle_warm_ctlcolor, style_dialog_children_on_surface,
    };
    use crate::ui::dialogs::options::with_draft;
    use crate::ui::theme::{BG_SURFACE, TEXT_PRIMARY, surface_brush};
    use crate::win32::{current_module, get_window_dpi, scale_dpi, to_wide};

    const FAN_REFRESH_TIMER_ID: usize = 77;
    const TBM_GETPOS: u32 = 0x0400;
    const WM_MOUSELEAVE: u32 = 0x02A3;

    const CURVE_PLOT_CLASS: &str = "TrafficMonitorEccCurvePlot";
    const HIST_PLOT_CLASS: &str = "TrafficMonitorEccHistPlot";

    const RANGE_MINUTES: [i32; 8] = [1, 5, 15, 30, 60, 120, 240, 480];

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
        dash_tracking: bool,
        hovered_dash: Option<DashHit>,
        mode: FanMode,
        manual_speed: i32,
        chart_tab: ChartTab,
        history_minutes: i32,
        syncing: bool,
    }

    thread_local! {
        static FAN_TAB: RefCell<Option<FanTabState>> = const { RefCell::new(None) };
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
        match msg {
            WM_INITDIALOG => {
                // Prevent background overpainting of child controls for flicker-free rendering.
                unsafe {
                    let st = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                    SetWindowLongW(hwnd, GWL_STYLE, (st | WS_CLIPCHILDREN.0) as i32);
                }
                hide_all_direct_children(hwnd);
                init_fan_tab(hwnd);
                style_dialog_children_on_surface(hwnd, &[IDC_FAN_PRESET_SAVE_BTN], BG_SURFACE);
                apply_dashboard_layout(hwnd);
                // SAFETY: Starting 1-second live telemetry & chart refresh timer.
                unsafe {
                    let _ = SetTimer(hwnd, FAN_REFRESH_TIMER_ID, 1000, None);
                }
                1
            }
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                paint_dashboard(hwnd);
                1
            }
            WM_SIZE | WM_SHOWWINDOW => {
                if msg == WM_SIZE || wparam.0 != 0 {
                    apply_dashboard_layout(hwnd);
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                }
                1
            }
            WM_TIMER if wparam.0 == FAN_REFRESH_TIMER_ID => {
                refresh_live_telemetry(hwnd);
                1
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                handle_dash_mouse_move(hwnd, x, y);
                1
            }
            WM_MOUSELEAVE => {
                let changed = FAN_TAB
                    .try_with(|c| {
                        if let Ok(mut g) = c.try_borrow_mut()
                            && let Some(st) = g.as_mut()
                        {
                            st.dash_tracking = false;
                            st.hovered_dash.take().is_some()
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                if changed {
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                }
                1
            }
            WM_SETCURSOR => {
                let has_hit = FAN_TAB
                    .try_with(|c| {
                        c.try_borrow()
                            .ok()
                            .and_then(|g| g.as_ref().map(|s| s.hovered_dash.is_some()))
                            .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if has_hit && let Ok(cur) = unsafe { LoadCursorW(None, IDC_HAND) } {
                    unsafe {
                        let _ = SetCursor(cur);
                    }
                    return 1;
                }
                0
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                handle_dash_click(hwnd, x, y);
                1
            }
            WM_HSCROLL => {
                handle_manual_slider(hwnd);
                1
            }
            WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT
            | WM_CTLCOLORLISTBOX => {
                let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut c_void);
                // SAFETY: All child controls inside Fan Control sit on pure-white rounded cards.
                unsafe {
                    if msg == WM_CTLCOLOREDIT || msg == WM_CTLCOLORLISTBOX {
                        SetBkColor(hdc, COLORREF(BG_SURFACE));
                    } else {
                        SetBkMode(hdc, TRANSPARENT);
                    }
                    SetTextColor(hdc, COLORREF(TEXT_PRIMARY));
                }
                surface_brush().0 as isize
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
                FAN_TAB.with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut() {
                        *g = None;
                    }
                });
                0
            }
            _ => 0,
        }
    }

    fn hide_all_direct_children(parent: HWND) {
        unsafe extern "system" fn hide_cb(child: HWND, lparam: LPARAM) -> BOOL {
            let expected = HWND(lparam.0 as *mut c_void);
            if unsafe { GetParent(child) }.ok() == Some(expected) {
                let _ = unsafe { ShowWindow(child, SW_HIDE) };
            }
            BOOL(1)
        }
        let _ = unsafe { EnumChildWindows(parent, Some(hide_cb), LPARAM(parent.0 as isize)) };
    }

    fn init_fan_tab(dlg: HWND) {
        let Some(client) = with_draft(|d| d.ecc_client.clone()) else {
            return;
        };

        // Configure manual trackbar range 0..100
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

        let state = client.panel_state(5);
        let history_minutes = state
            .config
            .time_entry
            .trim()
            .parse::<i32>()
            .unwrap_or(5)
            .clamp(1, 480);

        let curve_hwnd = create_plot_child(dlg, CURVE_PLOT_CLASS, curve_plot_wnd_proc);
        let hist_hwnd = create_plot_child(dlg, HIST_PLOT_CLASS, hist_plot_wnd_proc);

        let initial_mode = if state.config.manual_enabled {
            FanMode::Manual
        } else if state.config.control_mode == CONTROL_MODE_TARGET {
            FanMode::Target
        } else {
            FanMode::Curve
        };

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
            dash_tracking: false,
            hovered_dash: None,
            mode: initial_mode,
            manual_speed: state.config.manual_speed.clamp(0, 100),
            chart_tab: ChartTab::Curve,
            history_minutes,
            syncing: false,
        };
        sync_controls_from_ecc(dlg, &mut st);
        FAN_TAB.with(|c| *c.borrow_mut() = Some(st));
    }

    fn create_plot_child(
        dlg: HWND,
        class_name: &str,
        wnd_proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
    ) -> HWND {
        let hinst = current_module();
        let cls_w = to_wide(class_name);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            lpszClassName: PCWSTR(cls_w.as_ptr()),
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassW(&wc);
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls_w.as_ptr()),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                100,
                100,
                dlg,
                None,
                hinst,
                None,
            )
            .unwrap_or_default()
        }
    }

    fn apply_dashboard_layout(dlg: HWND) {
        let mut rc = RECT::default();
        if unsafe { GetClientRect(dlg, &mut rc) }.is_err() {
            return;
        }
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w < 100 || h < 100 {
            return;
        }
        let dpi = get_window_dpi(dlg);
        let layout = FanDashLayout::compute(w, h, dpi);

        let snap = FAN_TAB
            .try_with(|c| {
                c.try_borrow().ok().and_then(|g| {
                    g.as_ref()
                        .map(|s| (s.mode, s.chart_tab, s.curve_hwnd, s.hist_hwnd))
                })
            })
            .ok()
            .flatten();
        let Some((mode, chart_tab, curve_hwnd, hist_hwnd)) = snap else {
            return;
        };

        let drop_h = scale_dpi(220, dpi);
        let is_curve_mode = mode == FanMode::Curve;
        let is_target_mode = mode == FanMode::Target;
        let is_manual_mode = mode == FanMode::Manual;
        let is_curve_tab = chart_tab == ChartTab::Curve;

        // Curve mode controls
        place_combo(
            dlg,
            IDC_FAN_PRESET_COMBO,
            layout.preset_combo_rc,
            drop_h,
            is_curve_mode,
        );
        place_ctrl(
            dlg,
            IDC_FAN_PRESET_SAVE_BTN,
            layout.save_btn_rc,
            is_curve_mode,
        );
        place_ctrl(
            dlg,
            IDC_FAN_PRESET_ADD_BTN,
            layout.add_btn_rc,
            is_curve_mode,
        );
        place_ctrl(
            dlg,
            IDC_FAN_PRESET_AUX_BTN,
            layout.aux_btn_rc,
            is_curve_mode,
        );

        // Target mode controls
        place_ctrl(
            dlg,
            IDC_FAN_TARGET_TEMP_EDIT,
            layout.t_temp_edit_rc,
            is_target_mode,
        );
        place_ctrl(
            dlg,
            IDC_FAN_TARGET_HYST_EDIT,
            layout.t_hyst_edit_rc,
            is_target_mode,
        );
        place_ctrl(
            dlg,
            IDC_FAN_TARGET_KP_EDIT,
            layout.t_kp_edit_rc,
            is_target_mode,
        );

        // Strategy combo shared by Curve and Target modes
        let strat_rc = if is_curve_mode {
            layout.curve_strat_combo_rc
        } else {
            layout.target_strat_combo_rc
        };
        place_combo(
            dlg,
            IDC_FAN_STRATEGY_COMBO,
            strat_rc,
            drop_h,
            is_curve_mode || is_target_mode,
        );

        // Manual slider
        place_ctrl(
            dlg,
            IDC_FAN_MANUAL_SLIDER,
            layout.manual_slider_rc,
            is_manual_mode,
        );

        // Chart card controls
        place_ctrl(
            dlg,
            IDC_FAN_RESET_CURVE_BTN,
            layout.reset_curve_btn_rc,
            is_curve_tab,
        );
        for i in 0..CURVE_POINTS {
            place_ctrl(
                dlg,
                PT_TEMP_IDS[i],
                layout.curve_pt_rows[i].temp_rc,
                is_curve_tab,
            );
            place_ctrl(
                dlg,
                PT_SPEED_IDS[i],
                layout.curve_pt_rows[i].speed_rc,
                is_curve_tab,
            );
        }

        place_hwnd(curve_hwnd, layout.curve_canvas_rc, is_curve_tab);
        place_hwnd(hist_hwnd, layout.hist_canvas_rc, !is_curve_tab);
    }

    fn place_ctrl(dlg: HWND, id: u16, rc: RECT, visible: bool) {
        if let Ok(ctrl) = unsafe { GetDlgItem(dlg, i32::from(id)) } {
            place_hwnd(ctrl, rc, visible);
        }
    }

    fn place_combo(dlg: HWND, id: u16, rc: RECT, dropdown_h: i32, visible: bool) {
        if let Ok(ctrl) = unsafe { GetDlgItem(dlg, i32::from(id)) } {
            let expanded = RECT {
                left: rc.left,
                top: rc.top,
                right: rc.right,
                bottom: rc.top + dropdown_h.max(rc.bottom - rc.top),
            };
            place_hwnd(ctrl, expanded, visible);
        }
    }

    fn place_hwnd(ctrl: HWND, rc: RECT, visible: bool) {
        if ctrl.0.is_null() {
            return;
        }
        unsafe {
            if visible {
                let _ = MoveWindow(
                    ctrl,
                    rc.left,
                    rc.top,
                    (rc.right - rc.left).max(4),
                    (rc.bottom - rc.top).max(4),
                    true,
                );
                let _ = ShowWindow(ctrl, SW_SHOW);
            } else {
                let _ = ShowWindow(ctrl, SW_HIDE);
            }
        }
    }

    fn paint_dashboard(dlg: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let mut rc = RECT::default();
        let dc = unsafe {
            let _ = GetClientRect(dlg, &mut rc);
            BeginPaint(dlg, &mut ps)
        };
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        let dpi = get_window_dpi(dlg);
        let layout = FanDashLayout::compute(w, h, dpi);

        let snap = FAN_TAB
            .try_with(|c| {
                c.try_borrow()
                    .ok()
                    .and_then(|g| g.as_ref().map(build_dash_snapshot))
            })
            .ok()
            .flatten();

        if let Some(snap) = snap {
            paint_fan_dashboard(dc, w, h, dpi, &layout, &snap);
        }
        let _ = unsafe { EndPaint(dlg, &ps) };
    }

    fn build_dash_snapshot(st: &FanTabState) -> DashSnapshot {
        let state = st.client.panel_state(i64::from(st.history_minutes));
        let hw_status = if state.oem_released {
            "已释放交还原厂 EC 自动控制 (0xFF)".to_owned()
        } else if !state.hardware_ready {
            state
                .hardware_error
                .clone()
                .unwrap_or_else(|| "PawnIO 驱动未就绪".to_owned())
        } else {
            let ago = (Local::now() - state.latest.last_ec_write)
                .num_seconds()
                .max(0);
            format!("PawnIO 已就绪 (0x2C/0x2D) · 上次写入 {ago} 秒前")
        };

        let cpu_val = state.latest.cpu;
        let gpu_val = state.latest.gpu;
        let cpu_text = cpu_val.map_or_else(|| "--".to_owned(), |v| format!("{v:.0}°C"));
        let gpu_text = gpu_val.map_or_else(|| "--".to_owned(), |v| format!("{v:.0}°C"));
        let (duty_text, duty_accent) = if state.oem_released {
            ("原厂".to_owned(), false)
        } else if let Some(sp) = state.latest.speed {
            if sp >= 0xFF {
                ("保护".to_owned(), true)
            } else {
                (format!("{sp}%"), true)
            }
        } else {
            ("--".to_owned(), false)
        };
        let rpm_text = match (state.cpu_rpm, state.gpu_rpm) {
            (Some(a), Some(b)) => format!("{a} / {b}"),
            (Some(a), None) => format!("{a}"),
            (None, Some(b)) => format!("{b}"),
            (None, None) => "--".to_owned(),
        };
        let range_idx = RANGE_MINUTES
            .iter()
            .position(|&m| m == st.history_minutes)
            .unwrap_or(1);

        DashSnapshot {
            hw_ok: state.hardware_ready,
            hw_status,
            oem_released: state.oem_released,
            cpu_text,
            cpu_hot: cpu_val.is_some_and(|v| v >= 82.0),
            gpu_text,
            gpu_hot: gpu_val.is_some_and(|v| v >= 78.0),
            duty_text,
            duty_accent,
            rpm_text,
            mode: st.mode,
            manual_speed: st.manual_speed,
            chart_tab: st.chart_tab,
            range_idx,
            hovered: st.hovered_dash,
        }
    }

    fn handle_dash_mouse_move(dlg: HWND, x: i32, y: i32) {
        let mut rc = RECT::default();
        if unsafe { GetClientRect(dlg, &mut rc) }.is_err() {
            return;
        }
        let layout =
            FanDashLayout::compute(rc.right - rc.left, rc.bottom - rc.top, get_window_dpi(dlg));
        let (needs_track, changed) = FAN_TAB
            .try_with(|c| {
                if let Ok(mut g) = c.try_borrow_mut()
                    && let Some(st) = g.as_mut()
                {
                    let hit = layout.hit_test(x, y, st.mode, st.chart_tab);
                    let changed = hit != st.hovered_dash;
                    st.hovered_dash = hit;
                    let need = !st.dash_tracking;
                    st.dash_tracking = true;
                    (need, changed)
                } else {
                    (false, false)
                }
            })
            .unwrap_or((false, false));

        if needs_track {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: dlg,
                dwHoverTime: 0,
            };
            let _ = unsafe { TrackMouseEvent(&mut tme) };
        }
        if changed {
            let _ = unsafe { InvalidateRect(dlg, None, false) };
        }
    }

    fn handle_dash_click(dlg: HWND, x: i32, y: i32) {
        let mut rc = RECT::default();
        if unsafe { GetClientRect(dlg, &mut rc) }.is_err() {
            return;
        }
        let layout =
            FanDashLayout::compute(rc.right - rc.left, rc.bottom - rc.top, get_window_dpi(dlg));

        let hit = FAN_TAB
            .try_with(|c| {
                c.try_borrow().ok().and_then(|g| {
                    g.as_ref()
                        .and_then(|s| layout.hit_test(x, y, s.mode, s.chart_tab))
                })
            })
            .ok()
            .flatten();
        let Some(hit) = hit else {
            return;
        };

        let mut needs_relayout = false;
        let _ = FAN_TAB.try_with(|c| {
            if let Ok(mut g) = c.try_borrow_mut()
                && let Some(st) = g.as_mut()
            {
                match hit {
                    DashHit::OemToggle => {
                        let released = st.client.panel_state(1).oem_released;
                        if released {
                            st.client.reclaim_from_oem();
                        } else {
                            st.client.release_to_oem();
                        }
                        sync_controls_from_ecc(dlg, st);
                    }
                    DashHit::ModeSeg(target_mode) => {
                        if st.mode != target_mode {
                            match target_mode {
                                FanMode::Curve => {
                                    let _ = st.client.set_manual(false, st.manual_speed);
                                    let _ = st.client.set_control_mode(CONTROL_MODE_CURVE);
                                }
                                FanMode::Target => {
                                    let _ = st.client.set_manual(false, st.manual_speed);
                                    let _ = st.client.set_control_mode(CONTROL_MODE_TARGET);
                                }
                                FanMode::Manual => {
                                    let _ = st.client.set_manual(true, st.manual_speed);
                                }
                            }
                            sync_controls_from_ecc(dlg, st);
                            needs_relayout = true;
                        }
                    }
                    DashHit::ManualQuick(spd) => {
                        st.manual_speed = spd;
                        let _ = st.client.set_manual(true, spd);
                        sync_controls_from_ecc(dlg, st);
                    }
                    DashHit::ChartTab(tab) => {
                        if st.chart_tab != tab {
                            st.chart_tab = tab;
                            needs_relayout = true;
                        }
                    }
                    DashHit::HistoryRange(idx) => {
                        if let Some(&min) = RANGE_MINUTES.get(idx) {
                            st.history_minutes = min;
                            let _ = st.client.update_time_entry(min);
                            invalidate_plot(st.hist_hwnd);
                        }
                    }
                }
            }
        });

        if needs_relayout {
            apply_dashboard_layout(dlg);
        }
        let _ = unsafe { InvalidateRect(dlg, None, false) };
    }

    fn sync_controls_from_ecc(dlg: HWND, st: &mut FanTabState) {
        let state = st.client.panel_state(i64::from(st.history_minutes));
        let cfg = &state.config;
        st.syncing = true;

        st.mode = if cfg.manual_enabled {
            FanMode::Manual
        } else if cfg.control_mode == CONTROL_MODE_TARGET {
            FanMode::Target
        } else {
            FanMode::Curve
        };
        st.manual_speed = cfg.manual_speed.clamp(0, 100);

        // Update Win32 trackbar position
        unsafe {
            let _ = SendDlgItemMessageW(
                dlg,
                i32::from(IDC_FAN_MANUAL_SLIDER),
                TBM_SETPOS,
                WPARAM(1),
                LPARAM(st.manual_speed as isize),
            );
        }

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
        let _ = unsafe { InvalidateRect(dlg, None, false) };
    }

    fn refresh_live_telemetry(dlg: HWND) {
        let plots = FAN_TAB
            .try_with(|c| {
                c.try_borrow()
                    .ok()
                    .and_then(|g| g.as_ref().map(|st| (st.curve_hwnd, st.hist_hwnd)))
            })
            .ok()
            .flatten();
        if let Some((curve_hwnd, hist_hwnd)) = plots {
            let _ = unsafe { InvalidateRect(dlg, None, false) };
            invalidate_plot(curve_hwnd);
            invalidate_plot(hist_hwnd);
        }
    }

    fn handle_manual_slider(dlg: HWND) {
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
        let changed = FAN_TAB
            .try_with(|c| {
                if let Ok(mut g) = c.try_borrow_mut()
                    && let Some(st) = g.as_mut()
                {
                    if st.syncing {
                        return false;
                    }
                    st.manual_speed = spd;
                    if st.mode == FanMode::Manual {
                        let _ = st.client.set_manual(true, spd);
                    }
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
        if changed {
            let _ = unsafe { InvalidateRect(dlg, None, false) };
        }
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
                let dc = unsafe {
                    let _ = GetClientRect(hwnd, &mut rc);
                    BeginPaint(hwnd, &mut ps)
                };
                let dpi = get_window_dpi(hwnd);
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
                    unsafe {
                        if let Ok(cur) = LoadCursorW(None, IDC_HAND) {
                            let _ = SetCursor(cur);
                            return LRESULT(1);
                        }
                    }
                }
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_LBUTTONDOWN => {
                let mx = (lparam.0 & 0xFFFF) as i16 as i32;
                let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut rc = RECT::default();
                let _ = unsafe { GetClientRect(hwnd, &mut rc) };
                let dpi = get_window_dpi(hwnd);
                let captured = FAN_TAB
                    .try_with(|c| {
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
                            true
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                if captured {
                    unsafe {
                        let _ = SetCapture(hwnd);
                    }
                    invalidate_plot(hwnd);
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let mx = (lparam.0 & 0xFFFF) as i16 as i32;
                let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut rc = RECT::default();
                let _ = unsafe { GetClientRect(hwnd, &mut rc) };
                let w = rc.right - rc.left;
                let h = rc.bottom - rc.top;
                let dpi = get_window_dpi(hwnd);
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
                let dc = unsafe {
                    let _ = GetClientRect(hwnd, &mut rc);
                    BeginPaint(hwnd, &mut ps)
                };
                let dpi = get_window_dpi(hwnd);
                let _ = FAN_TAB.try_with(|c| {
                    if let Ok(g) = c.try_borrow()
                        && let Some(st) = g.as_ref()
                    {
                        let state = st.client.panel_state(i64::from(st.history_minutes));
                        let _ = paint_history_plot(
                            dc,
                            rc.right - rc.left,
                            rc.bottom - rc.top,
                            dpi,
                            &state.history,
                            st.history_minutes,
                            st.hist_hover_x,
                        );
                    }
                });
                let _ = unsafe { EndPaint(hwnd, &ps) };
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
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn invalidate_plot(hwnd: HWND) {
        if !hwnd.0.is_null() {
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
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        let w = s(320);
        let h = s(142);
        let mut owner_rc = RECT::default();
        let _ = unsafe { GetWindowRect(owner, &mut owner_rc) };
        let x = owner_rc.left + ((owner_rc.right - owner_rc.left) - w) / 2;
        let y = owner_rc.top + ((owner_rc.bottom - owner_rc.top) - h) / 2;

        let title_w = to_wide("新建自定义挡位");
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
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    #[cfg(test)]
    mod layout_tests {
        use crate::ui::dialogs::fan_dashboard::{ChartTab, FanDashLayout, FanMode};

        #[test]
        fn dashboard_layout_fits_inside_default_viewport_without_overlap() {
            let layout = FanDashLayout::compute(716, 560, 96);
            assert!(layout.kpi_cards[0].bottom < layout.mode_card.top);
            assert!(layout.mode_card.bottom < layout.chart_card.top);
            assert!(layout.chart_card.bottom <= 560);
            assert!(
                layout
                    .hit_test(
                        (layout.mode_segs[1].left + layout.mode_segs[1].right) / 2,
                        (layout.mode_segs[1].top + layout.mode_segs[1].bottom) / 2,
                        FanMode::Curve,
                        ChartTab::Curve,
                    )
                    .is_some()
            );
        }
    }
}

#[cfg(windows)]
pub use win::{fan_tab_proc, save_fan_tab};
