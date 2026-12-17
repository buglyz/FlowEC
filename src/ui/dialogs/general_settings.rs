//! Modern zero-scroll Warm Paper & Terracotta General Settings page (`IDD_GENERAL_SETTINGS_DIALOG`).

#[cfg(windows)]
mod win {
    use std::cell::RefCell;
    use std::ffi::c_void;

    use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, EndPaint, HDC, InvalidateRect, PAINTSTRUCT, SetBkColor, SetBkMode,
        SetTextColor, TRANSPARENT,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        EnableWindow, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EN_CHANGE, EnumChildWindows, GWL_STYLE, GetClientRect, GetDlgItem, GetParent,
        GetWindowLongW, IDC_HAND, LoadCursorW, MoveWindow, SW_HIDE, SW_SHOW, SetCursor,
        SetWindowLongW, ShowWindow, WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLORDLG, WM_CTLCOLOREDIT,
        WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_INITDIALOG, WM_LBUTTONDOWN,
        WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WM_SHOWWINDOW, WM_SIZE, WS_CLIPCHILDREN,
    };

    use crate::config::{AppConfig, HI_CPU, HI_GPU, HI_HDD, HI_MBD, TemperatureUnit, autostart};
    use crate::i18n::{available_languages, load_text, translate_dialog};
    use crate::resource::{
        IDC_AUTO_RUN_CHECK, IDC_CHECK_NOW_BUTTON, IDC_CPU_CHECK, IDC_CPU_TEMP_TIP_CHECK,
        IDC_CPU_TEMP_TIP_EDIT, IDC_GPU_CHECK, IDC_GPU_TEMP_TIP_CHECK, IDC_GPU_TEMP_TIP_EDIT,
        IDC_HDD_CHECK, IDC_HDD_TEMP_TIP_CHECK, IDC_HDD_TIP_EDIT, IDC_LANGUAGE_COMBO, IDC_MBD_CHECK,
        IDC_MBD_TEMP_TIP_CHECK, IDC_MBD_TEMP_TIP_EDIT, IDC_MEMORY_USAGE_TIP_CHECK,
        IDC_MEMORY_USAGE_TIP_EDIT, IDC_MONITOR_SPAN_EDIT, IDC_OPEN_CONFIG_PATH_BUTTON,
        IDC_RESET_AUTO_RUN_BUTTON, IDC_RESTORE_DEFAULT_TIME_SPAN_BUTTON,
        IDC_SELECT_CONNECTIONS_BUTTON, IDC_SHOW_ALL_CONNECTION_CHECK, IDC_SHOW_NOTIFY_ICON_CHECK,
        IDC_TODAY_TRAFFIC_TIP_CHECK, IDC_TODAY_TRAFFIC_TIP_COMBO, IDC_TODAY_TRAFFIC_TIP_EDIT,
    };
    use crate::ui::dialogs::general_dashboard::{
        GeneralDashLayout, GeneralDashSnapshot, GeneralHit, paint_general_dashboard,
    };
    use crate::ui::dialogs::helpers::{
        combo_get_sel, combo_reset_and_fill, get_check, get_dlg_i32, set_check, set_dlg_text,
    };
    use crate::ui::dialogs::modern_chrome::style_dialog_children_on_surface;
    use crate::ui::dialogs::options::{with_draft, with_draft_mut};
    use crate::ui::dialogs::sub_dialogs::show_select_connections_dialog;
    use crate::ui::theme::{BG_SURFACE, TEXT_PRIMARY, surface_brush};
    use crate::win32::{get_window_dpi, open_url_or_file, scale_dpi};

    const WM_MOUSELEAVE: u32 = 0x02A3;

    const ALERT_ROW_IDS: [(u16, u16); 6] = [
        (IDC_TODAY_TRAFFIC_TIP_CHECK, IDC_TODAY_TRAFFIC_TIP_EDIT),
        (IDC_MEMORY_USAGE_TIP_CHECK, IDC_MEMORY_USAGE_TIP_EDIT),
        (IDC_CPU_TEMP_TIP_CHECK, IDC_CPU_TEMP_TIP_EDIT),
        (IDC_GPU_TEMP_TIP_CHECK, IDC_GPU_TEMP_TIP_EDIT),
        (IDC_HDD_TEMP_TIP_CHECK, IDC_HDD_TIP_EDIT),
        (IDC_MBD_TEMP_TIP_CHECK, IDC_MBD_TEMP_TIP_EDIT),
    ];

    struct GeneralUiState {
        temp_unit: TemperatureUnit,
        cpu_by_pdh: bool,
        refresh_interval_ms: u32,
        hovered: Option<GeneralHit>,
        tracking: bool,
        syncing: bool,
    }

    thread_local! {
        static GEN_UI: RefCell<GeneralUiState> = const {
            RefCell::new(GeneralUiState {
                temp_unit: TemperatureUnit::Celsius,
                cpu_by_pdh: false,
                refresh_interval_ms: 1000,
                hovered: None,
                tracking: false,
                syncing: false,
            })
        };
    }

    pub fn load_controls(hwnd: HWND, cfg: &AppConfig) {
        let g = &cfg.general;
        let _ = GEN_UI.try_with(|u| {
            if let Ok(mut st) = u.try_borrow_mut() {
                st.syncing = true;
                st.temp_unit = g.temperature_unit;
                st.cpu_by_pdh = g.cpu_usage_by_pdh;
                st.refresh_interval_ms = g.refresh_interval_ms;
            }
        });

        set_check(hwnd, IDC_AUTO_RUN_CHECK, g.auto_start);
        set_check(hwnd, IDC_SHOW_NOTIFY_ICON_CHECK, g.show_notify_icon);

        let langs = available_languages();
        let mut lang_labels = vec![load_text("IDS_FOLLOWING_SYSTEM")];
        let mut lang_sel = 0usize;
        for (i, l) in langs.iter().enumerate() {
            lang_labels.push(l.display_name.clone());
            if !g.language_bcp47.is_empty() && l.bcp_47.eq_ignore_ascii_case(&g.language_bcp47) {
                lang_sel = i + 1;
            }
        }
        let lang_refs: Vec<&str> = lang_labels.iter().map(String::as_str).collect();
        combo_reset_and_fill(hwnd, IDC_LANGUAGE_COMBO, &lang_refs, lang_sel);

        let n = &g.notifications;
        set_check(hwnd, IDC_TODAY_TRAFFIC_TIP_CHECK, n.traffic_tip_enable);
        set_dlg_text(
            hwnd,
            IDC_TODAY_TRAFFIC_TIP_EDIT,
            &n.traffic_tip_value.to_string(),
        );
        combo_reset_and_fill(
            hwnd,
            IDC_TODAY_TRAFFIC_TIP_COMBO,
            &["MB", "GB"],
            usize::from(n.traffic_tip_unit.min(1)),
        );
        set_check(hwnd, IDC_MEMORY_USAGE_TIP_CHECK, n.memory_tip_enable);
        set_dlg_text(
            hwnd,
            IDC_MEMORY_USAGE_TIP_EDIT,
            &n.memory_tip_percent.to_string(),
        );
        set_check(hwnd, IDC_CPU_TEMP_TIP_CHECK, n.cpu_temp_tip_enable);
        set_dlg_text(
            hwnd,
            IDC_CPU_TEMP_TIP_EDIT,
            &n.cpu_temp_tip_celsius.to_string(),
        );
        set_check(hwnd, IDC_GPU_TEMP_TIP_CHECK, n.gpu_temp_tip_enable);
        set_dlg_text(
            hwnd,
            IDC_GPU_TEMP_TIP_EDIT,
            &n.gpu_temp_tip_celsius.to_string(),
        );
        set_check(hwnd, IDC_HDD_TEMP_TIP_CHECK, n.hdd_temp_tip_enable);
        set_dlg_text(hwnd, IDC_HDD_TIP_EDIT, &n.hdd_temp_tip_celsius.to_string());
        set_check(hwnd, IDC_MBD_TEMP_TIP_CHECK, n.mainboard_temp_tip_enable);
        set_dlg_text(
            hwnd,
            IDC_MBD_TEMP_TIP_EDIT,
            &n.mainboard_temp_tip_celsius.to_string(),
        );
        sync_alert_rows_enabled(hwnd);

        set_check(hwnd, IDC_CPU_CHECK, g.is_hardware_enabled(HI_CPU));
        set_check(hwnd, IDC_GPU_CHECK, g.is_hardware_enabled(HI_GPU));
        set_check(hwnd, IDC_HDD_CHECK, g.is_hardware_enabled(HI_HDD));
        set_check(hwnd, IDC_MBD_CHECK, g.is_hardware_enabled(HI_MBD));

        set_check(hwnd, IDC_SHOW_ALL_CONNECTION_CHECK, g.show_all_interface);
        set_dlg_text(
            hwnd,
            IDC_MONITOR_SPAN_EDIT,
            &g.refresh_interval_ms.to_string(),
        );

        let _ = GEN_UI.try_with(|u| {
            if let Ok(mut st) = u.try_borrow_mut() {
                st.syncing = false;
            }
        });
        let _ = unsafe { InvalidateRect(hwnd, None, false) };
    }

    pub fn save_controls(hwnd: HWND, cfg: &mut AppConfig) {
        let (temp_unit, cpu_by_pdh) = GEN_UI
            .try_with(|u| {
                u.try_borrow()
                    .map(|st| (st.temp_unit, st.cpu_by_pdh))
                    .unwrap_or((TemperatureUnit::Celsius, false))
            })
            .unwrap_or((TemperatureUnit::Celsius, false));

        let g = &mut cfg.general;
        g.auto_start = get_check(hwnd, IDC_AUTO_RUN_CHECK);
        g.auto_run_by_task_scheduler = true;
        g.show_notify_icon = get_check(hwnd, IDC_SHOW_NOTIFY_ICON_CHECK);

        let lang_sel = combo_get_sel(hwnd, IDC_LANGUAGE_COMBO);
        let langs = available_languages();
        g.language_bcp47 = if lang_sel == 0 {
            String::new()
        } else {
            langs
                .get(lang_sel - 1)
                .map(|l| l.bcp_47.clone())
                .unwrap_or_default()
        };

        g.notifications.traffic_tip_enable = get_check(hwnd, IDC_TODAY_TRAFFIC_TIP_CHECK);
        g.notifications.traffic_tip_value =
            get_dlg_i32(hwnd, IDC_TODAY_TRAFFIC_TIP_EDIT, 200).max(1) as u64;
        g.notifications.traffic_tip_unit =
            combo_get_sel(hwnd, IDC_TODAY_TRAFFIC_TIP_COMBO).min(1) as u8;
        g.notifications.memory_tip_enable = get_check(hwnd, IDC_MEMORY_USAGE_TIP_CHECK);
        g.notifications.memory_tip_percent =
            get_dlg_i32(hwnd, IDC_MEMORY_USAGE_TIP_EDIT, 80).clamp(1, 100) as u8;
        g.notifications.cpu_temp_tip_enable = get_check(hwnd, IDC_CPU_TEMP_TIP_CHECK);
        g.notifications.cpu_temp_tip_celsius =
            get_dlg_i32(hwnd, IDC_CPU_TEMP_TIP_EDIT, 80).clamp(30, 120) as u8;
        g.notifications.gpu_temp_tip_enable = get_check(hwnd, IDC_GPU_TEMP_TIP_CHECK);
        g.notifications.gpu_temp_tip_celsius =
            get_dlg_i32(hwnd, IDC_GPU_TEMP_TIP_EDIT, 80).clamp(30, 120) as u8;
        g.notifications.hdd_temp_tip_enable = get_check(hwnd, IDC_HDD_TEMP_TIP_CHECK);
        g.notifications.hdd_temp_tip_celsius =
            get_dlg_i32(hwnd, IDC_HDD_TIP_EDIT, 80).clamp(30, 120) as u8;
        g.notifications.mainboard_temp_tip_enable = get_check(hwnd, IDC_MBD_TEMP_TIP_CHECK);
        g.notifications.mainboard_temp_tip_celsius =
            get_dlg_i32(hwnd, IDC_MBD_TEMP_TIP_EDIT, 80).clamp(30, 120) as u8;

        g.set_hardware_enabled(HI_CPU, get_check(hwnd, IDC_CPU_CHECK));
        g.set_hardware_enabled(HI_GPU, get_check(hwnd, IDC_GPU_CHECK));
        g.set_hardware_enabled(HI_HDD, get_check(hwnd, IDC_HDD_CHECK));
        g.set_hardware_enabled(HI_MBD, get_check(hwnd, IDC_MBD_CHECK));
        g.temperature_unit = temp_unit;
        g.cpu_usage_by_pdh = cpu_by_pdh;

        g.show_all_interface = get_check(hwnd, IDC_SHOW_ALL_CONNECTION_CHECK);
        g.refresh_interval_ms =
            get_dlg_i32(hwnd, IDC_MONITOR_SPAN_EDIT, 1000).clamp(200, 30_000) as u32;
    }

    pub unsafe extern "system" fn general_tab_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> isize {
        match msg {
            WM_INITDIALOG => {
                // SAFETY: Prevent child controls from flickering during parent OffscreenDib paint.
                unsafe {
                    let st = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                    SetWindowLongW(hwnd, GWL_STYLE, (st | WS_CLIPCHILDREN.0) as i32);
                }
                translate_dialog(hwnd);
                polish_control_labels(hwnd);
                hide_all_direct_children(hwnd);
                style_dialog_children_on_surface(hwnd, &[], BG_SURFACE);
                if let Some(cfg) = with_draft(|d| d.cfg.clone()) {
                    load_controls(hwnd, &cfg);
                }
                apply_layout(hwnd);
                1
            }
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                paint_dashboard(hwnd);
                1
            }
            WM_SIZE | WM_SHOWWINDOW => {
                if msg == WM_SIZE || wparam.0 != 0 {
                    apply_layout(hwnd);
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                }
                1
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                handle_mouse_move(hwnd, x, y);
                1
            }
            WM_MOUSELEAVE => {
                let changed = GEN_UI
                    .try_with(|u| {
                        if let Ok(mut st) = u.try_borrow_mut() {
                            st.tracking = false;
                            st.hovered.take().is_some()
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
                let has_hit = GEN_UI
                    .try_with(|u| u.try_borrow().ok().is_some_and(|st| st.hovered.is_some()))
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
                handle_dashboard_click(hwnd, x, y);
                1
            }
            WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT
            | WM_CTLCOLORLISTBOX => {
                let hdc = HDC(wparam.0 as *mut c_void);
                // SAFETY: All visible child controls sit inside pure-white rounded cards.
                unsafe {
                    SetBkMode(hdc, TRANSPARENT);
                    SetBkColor(hdc, COLORREF(BG_SURFACE));
                    SetTextColor(hdc, COLORREF(TEXT_PRIMARY));
                }
                surface_brush().0 as isize
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as u16;
                let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
                handle_command(hwnd, id, code)
            }
            _ => 0,
        }
    }

    fn handle_command(hwnd: HWND, id: u16, code: u32) -> isize {
        match id {
            IDC_CHECK_NOW_BUTTON => {
                open_url_or_file("https://github.com/buglyz/FlowEC/releases");
                1
            }
            IDC_RESET_AUTO_RUN_BUTTON => {
                let _ = autostart::set_auto_start(get_check(hwnd, IDC_AUTO_RUN_CHECK));
                1
            }
            IDC_OPEN_CONFIG_PATH_BUTTON => {
                let dir = AppConfig::data_dir().to_string_lossy().into_owned();
                open_url_or_file(&dir);
                1
            }
            IDC_RESTORE_DEFAULT_TIME_SPAN_BUTTON => {
                set_interval_value(hwnd, 1000);
                1
            }
            IDC_MONITOR_SPAN_EDIT if code == EN_CHANGE => {
                let syncing = GEN_UI
                    .try_with(|u| u.try_borrow().map(|st| st.syncing).unwrap_or(false))
                    .unwrap_or(false);
                if !syncing {
                    let val = get_dlg_i32(hwnd, IDC_MONITOR_SPAN_EDIT, 1000).max(0) as u32;
                    let _ = GEN_UI.try_with(|u| {
                        if let Ok(mut st) = u.try_borrow_mut() {
                            st.refresh_interval_ms = val;
                        }
                    });
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                }
                1
            }
            IDC_SELECT_CONNECTIONS_BUTTON => {
                if let Some((all, mut hidden)) = with_draft(|d| {
                    (
                        d.adapter_names.clone(),
                        d.cfg.general.connections_hide.clone(),
                    )
                }) && show_select_connections_dialog(hwnd, &all, &mut hidden)
                {
                    with_draft_mut(|d| d.cfg.general.connections_hide = hidden);
                }
                1
            }
            IDC_TODAY_TRAFFIC_TIP_CHECK
            | IDC_MEMORY_USAGE_TIP_CHECK
            | IDC_CPU_TEMP_TIP_CHECK
            | IDC_GPU_TEMP_TIP_CHECK
            | IDC_HDD_TEMP_TIP_CHECK
            | IDC_MBD_TEMP_TIP_CHECK => {
                sync_alert_rows_enabled(hwnd);
                1
            }
            _ => 0,
        }
    }

    fn handle_mouse_move(hwnd: HWND, x: i32, y: i32) {
        let mut rc = RECT::default();
        if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
            return;
        }
        let layout = GeneralDashLayout::compute(
            rc.right - rc.left,
            rc.bottom - rc.top,
            get_window_dpi(hwnd),
        );
        let hit = layout.hit_test(x, y);
        let (need_track, changed) = GEN_UI
            .try_with(|u| {
                if let Ok(mut st) = u.try_borrow_mut() {
                    let c = st.hovered != hit;
                    st.hovered = hit;
                    let nt = !st.tracking;
                    st.tracking = true;
                    (nt, c)
                } else {
                    (false, false)
                }
            })
            .unwrap_or((false, false));
        if need_track {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = unsafe { TrackMouseEvent(&mut tme) };
        }
        if changed {
            let _ = unsafe { InvalidateRect(hwnd, None, false) };
        }
    }

    fn handle_dashboard_click(hwnd: HWND, x: i32, y: i32) {
        let mut rc = RECT::default();
        if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
            return;
        }
        let layout = GeneralDashLayout::compute(
            rc.right - rc.left,
            rc.bottom - rc.top,
            get_window_dpi(hwnd),
        );
        let Some(hit) = layout.hit_test(x, y) else {
            return;
        };
        match hit {
            GeneralHit::TempUnit(unit) => {
                let _ = GEN_UI.try_with(|u| {
                    if let Ok(mut st) = u.try_borrow_mut() {
                        st.temp_unit = unit;
                    }
                });
                with_draft_mut(|d| d.cfg.general.temperature_unit = unit);
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
            }
            GeneralHit::CpuByPdh(pdh) => {
                let _ = GEN_UI.try_with(|u| {
                    if let Ok(mut st) = u.try_borrow_mut() {
                        st.cpu_by_pdh = pdh;
                    }
                });
                with_draft_mut(|d| d.cfg.general.cpu_usage_by_pdh = pdh);
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
            }
            GeneralHit::IntervalPreset(ms) => {
                set_interval_value(hwnd, ms);
            }
        }
    }

    fn set_interval_value(hwnd: HWND, ms: u32) {
        let _ = GEN_UI.try_with(|u| {
            if let Ok(mut st) = u.try_borrow_mut() {
                st.syncing = true;
                st.refresh_interval_ms = ms;
            }
        });
        set_dlg_text(hwnd, IDC_MONITOR_SPAN_EDIT, &ms.to_string());
        let _ = GEN_UI.try_with(|u| {
            if let Ok(mut st) = u.try_borrow_mut() {
                st.syncing = false;
            }
        });
        let _ = unsafe { InvalidateRect(hwnd, None, false) };
    }

    fn sync_alert_rows_enabled(hwnd: HWND) {
        for (idx, &(chk_id, edit_id)) in ALERT_ROW_IDS.iter().enumerate() {
            let on = get_check(hwnd, chk_id);
            if let Ok(ctrl) = unsafe { GetDlgItem(hwnd, i32::from(edit_id)) } {
                let _ = unsafe { EnableWindow(ctrl, on) };
            }
            if idx == 0
                && let Ok(combo) =
                    unsafe { GetDlgItem(hwnd, i32::from(IDC_TODAY_TRAFFIC_TIP_COMBO)) }
            {
                let _ = unsafe { EnableWindow(combo, on) };
            }
        }
    }

    fn polish_control_labels(hwnd: HWND) {
        let overrides = [
            (IDC_OPEN_CONFIG_PATH_BUTTON, "打开配置目录"),
            (IDC_CHECK_NOW_BUTTON, "检查更新"),
            (IDC_AUTO_RUN_CHECK, "开机自动启动（计划任务 · 免 UAC 弹窗）"),
            (IDC_RESET_AUTO_RUN_BUTTON, "重新注册"),
            (IDC_SHOW_NOTIFY_ICON_CHECK, "显示系统托盘图标"),
            (IDC_TODAY_TRAFFIC_TIP_CHECK, "今日流量达到"),
            (IDC_MEMORY_USAGE_TIP_CHECK, "内存占用达到"),
            (IDC_CPU_TEMP_TIP_CHECK, "CPU 温度达到"),
            (IDC_GPU_TEMP_TIP_CHECK, "GPU 温度达到"),
            (IDC_HDD_TEMP_TIP_CHECK, "硬盘温度达到"),
            (IDC_MBD_TEMP_TIP_CHECK, "主板温度达到"),
            (IDC_CPU_CHECK, "CPU 温度"),
            (IDC_GPU_CHECK, "GPU 温度"),
            (IDC_HDD_CHECK, "硬盘温度"),
            (IDC_MBD_CHECK, "主板温度"),
            (IDC_SELECT_CONNECTIONS_BUTTON, "隐藏网络连接..."),
            (IDC_RESTORE_DEFAULT_TIME_SPAN_BUTTON, "恢复默认"),
            (
                IDC_SHOW_ALL_CONNECTION_CHECK,
                "允许在菜单中「选择全部网络连接」合并统计总网速",
            ),
        ];
        for (id, label) in overrides {
            set_dlg_text(hwnd, id, label);
        }
    }

    fn apply_layout(hwnd: HWND) {
        let mut rc = RECT::default();
        if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
            return;
        }
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w <= 0 || h <= 0 {
            return;
        }
        let dpi = get_window_dpi(hwnd);
        let l = GeneralDashLayout::compute(w, h, dpi);
        let drop_h = scale_dpi(190, dpi);

        // Card 1: Application & Autostart
        place_ctrl(hwnd, IDC_OPEN_CONFIG_PATH_BUTTON, l.open_cfg_btn);
        place_ctrl(hwnd, IDC_CHECK_NOW_BUTTON, l.check_update_btn);
        place_ctrl(hwnd, IDC_AUTO_RUN_CHECK, l.auto_run_chk);
        place_ctrl(hwnd, IDC_RESET_AUTO_RUN_BUTTON, l.reset_auto_run_btn);
        place_ctrl(hwnd, IDC_SHOW_NOTIFY_ICON_CHECK, l.show_tray_chk);
        place_combo(hwnd, IDC_LANGUAGE_COMBO, l.lang_combo, drop_h);

        // Card 2: Alert Notification Threshold Table
        for (i, &(chk_id, edit_id)) in ALERT_ROW_IDS.iter().enumerate() {
            place_ctrl(hwnd, chk_id, l.alert_rows[i].check_rc);
            place_ctrl(hwnd, edit_id, l.alert_rows[i].edit_rc);
        }
        place_combo(
            hwnd,
            IDC_TODAY_TRAFFIC_TIP_COMBO,
            l.alert_rows[0].unit_rc,
            drop_h,
        );

        // Card 3: Hardware Sensors
        place_ctrl(hwnd, IDC_CPU_CHECK, l.cpu_chk);
        place_ctrl(hwnd, IDC_GPU_CHECK, l.gpu_chk);
        place_ctrl(hwnd, IDC_HDD_CHECK, l.hdd_chk);
        place_ctrl(hwnd, IDC_MBD_CHECK, l.mbd_chk);

        // Card 4: Network & Refresh Interval
        place_ctrl(hwnd, IDC_SELECT_CONNECTIONS_BUTTON, l.select_conn_btn);
        place_ctrl(hwnd, IDC_MONITOR_SPAN_EDIT, l.interval_edit);
        place_ctrl(
            hwnd,
            IDC_RESTORE_DEFAULT_TIME_SPAN_BUTTON,
            l.restore_interval_btn,
        );
        place_ctrl(hwnd, IDC_SHOW_ALL_CONNECTION_CHECK, l.show_all_conn_chk);
    }

    fn paint_dashboard(hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let mut rc = RECT::default();
        // SAFETY: Standard BeginPaint / EndPaint cycle on the General Settings page.
        let dc = unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
            BeginPaint(hwnd, &mut ps)
        };
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        let dpi = get_window_dpi(hwnd);
        let layout = GeneralDashLayout::compute(w, h, dpi);
        let snap = GEN_UI
            .try_with(|u| {
                u.try_borrow().ok().map(|st| GeneralDashSnapshot {
                    temp_unit: st.temp_unit,
                    cpu_by_pdh: st.cpu_by_pdh,
                    refresh_interval_ms: st.refresh_interval_ms,
                    hovered: st.hovered,
                })
            })
            .ok()
            .flatten()
            .unwrap_or(GeneralDashSnapshot {
                temp_unit: TemperatureUnit::Celsius,
                cpu_by_pdh: false,
                refresh_interval_ms: 1000,
                hovered: None,
            });
        paint_general_dashboard(dc, w, h, dpi, &layout, &snap);
        unsafe {
            let _ = EndPaint(hwnd, &ps);
        }
    }

    fn place_ctrl(dlg: HWND, id: u16, rc: RECT) {
        if let Ok(ctrl) = unsafe { GetDlgItem(dlg, i32::from(id)) } {
            place_hwnd(ctrl, rc);
        }
    }

    fn place_combo(dlg: HWND, id: u16, rc: RECT, dropdown_h: i32) {
        if let Ok(ctrl) = unsafe { GetDlgItem(dlg, i32::from(id)) } {
            let expanded = RECT {
                left: rc.left,
                top: rc.top,
                right: rc.right,
                bottom: rc.top + dropdown_h.max(rc.bottom - rc.top),
            };
            place_hwnd(ctrl, expanded);
        }
    }

    fn place_hwnd(ctrl: HWND, rc: RECT) {
        if ctrl.0.is_null() {
            return;
        }
        // SAFETY: Repositioning and revealing active dialog child control.
        unsafe {
            let _ = MoveWindow(
                ctrl,
                rc.left,
                rc.top,
                (rc.right - rc.left).max(4),
                (rc.bottom - rc.top).max(4),
                true,
            );
            let _ = ShowWindow(ctrl, SW_SHOW);
        }
    }

    fn hide_all_direct_children(parent: HWND) {
        unsafe extern "system" fn hide_cb(child: HWND, lparam: LPARAM) -> BOOL {
            let parent = HWND(lparam.0 as *mut c_void);
            if unsafe { GetParent(child) }.ok() == Some(parent) {
                let _ = unsafe { ShowWindow(child, SW_HIDE) };
            }
            BOOL(1)
        }
        // SAFETY: Enumerating and hiding legacy RC child controls before custom placement.
        let _ = unsafe { EnumChildWindows(parent, Some(hide_cb), LPARAM(parent.0 as isize)) };
    }
}

#[cfg(windows)]
pub use win::{general_tab_proc, save_controls};
