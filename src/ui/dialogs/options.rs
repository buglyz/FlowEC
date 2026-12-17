//! FlowEC 3-tab modern Options window (`IDD_OPTIONS_DIALOG`):
//! 0 = Fan Control (`IDD_FAN_SETTINGS_DIALOG`, zero-scroll dashboard, default)
//! 1 = Taskbar Settings (`IDD_TASKBAR_SETTINGS_DIALOG`)
//! 2 = General Settings (`IDD_GENERAL_SETTINGS_DIALOG`)

#[cfg(windows)]
mod win {
    use std::cell::RefCell;

    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::InvalidateRect;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateDialogParamW, DialogBoxParamW, EndDialog, GWL_STYLE, GetClientRect, GetDlgItem,
        GetWindowLongW, GetWindowRect, MINMAXINFO, MoveWindow, SW_HIDE, SW_SHOW, SWP_NOMOVE,
        SWP_NOZORDER, SetWindowLongW, SetWindowPos, ShowWindow, WM_COMMAND, WM_CTLCOLORBTN,
        WM_CTLCOLORDLG, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_ERASEBKGND,
        WM_GETMINMAXINFO, WM_INITDIALOG, WM_MOUSEWHEEL, WM_PAINT, WM_SHOWWINDOW, WM_SIZE,
        WM_VSCROLL, WS_VSCROLL,
    };
    use windows::core::PCWSTR;

    use crate::config::{AppConfig, HI_CPU, HI_GPU, HI_HDD, HI_MBD, autostart};
    use crate::ecc::EccClient;
    use crate::i18n::{available_languages, load_text, translate_dialog};
    use crate::resource::{
        IDC_APPLY_BUTTON, IDC_AUTO_RUN_CHECK, IDC_AUTO_RUN_METHOD_REGESTRY_RADIO,
        IDC_AUTO_RUN_METHOD_TASK_SCHEDULE_RADIO, IDC_CHECK_NOW_BUTTON, IDC_CHECK_UPDATE_CHECK,
        IDC_CPU_CHECK, IDC_CPU_TEMP_STATIC, IDC_CPU_TEMP_TIP_CHECK, IDC_CPU_TEMP_TIP_EDIT,
        IDC_GITEE_RADIO, IDC_GITHUB_RADIO, IDC_GPU_CHECK, IDC_GPU_TEMP_STATIC,
        IDC_GPU_TEMP_TIP_CHECK, IDC_GPU_TEMP_TIP_EDIT, IDC_HDD_CHECK, IDC_HDD_STATIC,
        IDC_HDD_TEMP_TIP_CHECK, IDC_HDD_TIP_EDIT, IDC_LANGUAGE_COMBO, IDC_LANGUAGE_STATIC,
        IDC_MBD_CHECK, IDC_MBD_TEMP_STATIC, IDC_MBD_TEMP_TIP_CHECK, IDC_MBD_TEMP_TIP_EDIT,
        IDC_MEMORY_USAGE_BACK_STATIC, IDC_MEMORY_USAGE_TIP_CHECK, IDC_MEMORY_USAGE_TIP_EDIT,
        IDC_MILLISECONDS_STATIC, IDC_MONITOR_INTERVAL_STATIC, IDC_MONITOR_SPAN_EDIT,
        IDC_OPEN_CONFIG_PATH_BUTTON, IDC_PLUGIN_MANAGE_BUTTON, IDC_RESET_AUTO_RUN_BUTTON,
        IDC_RESTORE_DEFAULT_TIME_SPAN_BUTTON, IDC_SAVE_TO_APPDATA_RADIO,
        IDC_SAVE_TO_PROGRAM_DIR_RADIO, IDC_SELECT_CONNECTIONS_BUTTON, IDC_SELECT_CPU_COMBO,
        IDC_SELECT_CPU_STATIC, IDC_SELECT_HARD_DISK_COMBO, IDC_SELECT_HDD_STATIC,
        IDC_SHOW_ALL_CONNECTION_CHECK, IDC_SHOW_NOTIFY_ICON_CHECK, IDC_TAB1,
        IDC_TODAY_TRAFFIC_BACK_STATIC, IDC_TODAY_TRAFFIC_TIP_CHECK, IDC_TODAY_TRAFFIC_TIP_COMBO,
        IDC_TODAY_TRAFFIC_TIP_EDIT, IDC_UPDATE_SORUCE_STATIC, IDC_USE_CPU_TIME_RADIO,
        IDC_USE_PDH_RADIO, IDCANCEL, IDD_FAN_SETTINGS_DIALOG, IDD_GENERAL_SETTINGS_DIALOG,
        IDD_OPTIONS_DIALOG, IDD_TASKBAR_SETTINGS_DIALOG, IDOK,
    };
    use crate::ui::dialogs::fan_settings;
    use crate::ui::dialogs::helpers::{
        COL_C0, COL_L1, COL_L2, COL_L3, COL_L4, combo_get_sel, combo_reset_and_fill, get_check,
        get_dlg_i32, get_dlg_text, handle_mousewheel_scroll, handle_vscroll, init_rc_dialog,
        measure_dialog_content_height, reposition_text_based_controls, set_check, set_dlg_text,
        sync_vertical_scroll,
    };
    use crate::ui::dialogs::modern_chrome::{
        WM_SIDEBAR_SELECT, create_options_sidebar, handle_warm_ctlcolor,
        handle_warm_ctlcolor_cards, paint_options_chrome, set_sidebar_active,
        style_dialog_children, style_dialog_children_on_surface,
    };
    use crate::ui::dialogs::sub_dialogs::show_select_connections_dialog;
    use crate::ui::dialogs::taskbar_settings;
    use crate::ui::theme::BG_SURFACE;
    use crate::win32::{current_module, get_window_dpi, open_url_or_file, scale_dpi};

    const SIDEBAR_WIDTH_96: i32 = 184;
    const HEADER_HEIGHT_96: i32 = 54;
    const FOOTER_HEIGHT_96: i32 = 52;

    pub struct OptionsDraft {
        pub cfg: AppConfig,
        pub ecc_client: EccClient,
        pub initial_tab: usize,
        pub active_tab: usize,
        pub tab_titles: Vec<String>,
        pub adapter_names: Vec<String>,
        pub applied: bool,
        pub pages: [HWND; 3],
        pub sidebar: HWND,
    }

    thread_local! {
        static DRAFT: RefCell<Option<OptionsDraft>> = const { RefCell::new(None) };
        static GEN_SCROLL_Y: RefCell<i32> = const { RefCell::new(0) };
        static GEN_CONTENT_H: RefCell<i32> = const { RefCell::new(820) };
        static GEN_WHEEL_REMAINDER: RefCell<i32> = const { RefCell::new(0) };
        static OPTIONS_BASE_PAGE_WIDTH: RefCell<i32> = const { RefCell::new(0) };
    }

    pub fn with_draft<R>(f: impl FnOnce(&OptionsDraft) -> R) -> Option<R> {
        DRAFT.with(|cell| cell.try_borrow().ok()?.as_ref().map(f))
    }

    pub fn with_draft_mut<R>(f: impl FnOnce(&mut OptionsDraft) -> R) -> Option<R> {
        DRAFT.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
    }

    /// Show FlowEC Options dialog (`IDD_OPTIONS_DIALOG`) at `initial_tab`
    /// (0=Fan Control, 1=Taskbar Settings, 2=General Settings).
    pub fn show_options_dialog(
        owner: HWND,
        cfg: &mut AppConfig,
        ecc_client: EccClient,
        adapter_names: &[String],
        initial_tab: usize,
    ) -> bool {
        OPTIONS_BASE_PAGE_WIDTH.with(|width| *width.borrow_mut() = 0);
        DRAFT.with(|cell| {
            *cell.borrow_mut() = Some(OptionsDraft {
                cfg: cfg.clone(),
                ecc_client,
                initial_tab: initial_tab.min(2),
                active_tab: initial_tab.min(2),
                tab_titles: Vec::new(),
                adapter_names: adapter_names.to_vec(),
                applied: false,
                pages: [HWND::default(); 3],
                sidebar: HWND::default(),
            });
        });

        // SAFETY: Opening compiled RC modal dialog `IDD_OPTIONS_DIALOG`.
        let ret = unsafe {
            DialogBoxParamW(
                current_module(),
                PCWSTR(usize::from(IDD_OPTIONS_DIALOG) as *const u16),
                owner,
                Some(options_dlg_proc),
                LPARAM(0),
            )
        };

        let result = DRAFT.with(|cell| cell.borrow_mut().take());
        if let Some(draft) = result
            && (ret == IDOK as isize || draft.applied)
        {
            *cfg = draft.cfg;
            cfg.sanitize();
            true
        } else {
            false
        }
    }

    unsafe extern "system" fn options_dlg_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> isize {
        match msg {
            WM_INITDIALOG => {
                init_rc_dialog(hwnd);
                // Ensure footer buttons use clean localized Chinese labels and blend into white footer.
                if get_dlg_text(hwnd, IDOK).eq_ignore_ascii_case("OK") {
                    set_dlg_text(hwnd, IDOK, "确定");
                }
                if get_dlg_text(hwnd, IDCANCEL).eq_ignore_ascii_case("Cancel") {
                    set_dlg_text(hwnd, IDCANCEL, "取消");
                }
                style_dialog_children_on_surface(hwnd, &[IDOK], BG_SURFACE);

                if let Ok(tab) = unsafe { GetDlgItem(hwnd, i32::from(IDC_TAB1)) } {
                    // Hide legacy top tab strip; replaced by Warm Paper left navigation sidebar.
                    let _ = unsafe { ShowWindow(tab, SW_HIDE) };
                }

                let titles = vec![
                    "风扇控制".to_owned(),
                    load_text("IDS_TASKBAR_WINDOW_SETTINGS"),
                    load_text("IDS_GENERAL_SETTINGS"),
                ];

                let hinst = current_module();
                let p0 = unsafe {
                    CreateDialogParamW(
                        hinst,
                        PCWSTR(usize::from(IDD_FAN_SETTINGS_DIALOG) as *const u16),
                        hwnd,
                        Some(fan_settings::fan_tab_proc),
                        LPARAM(0),
                    )
                }
                .unwrap_or_default();
                let p1 = unsafe {
                    CreateDialogParamW(
                        hinst,
                        PCWSTR(usize::from(IDD_TASKBAR_SETTINGS_DIALOG) as *const u16),
                        hwnd,
                        Some(taskbar_settings::taskbar_tab_proc),
                        LPARAM(0),
                    )
                }
                .unwrap_or_default();
                let p2 = unsafe {
                    CreateDialogParamW(
                        hinst,
                        PCWSTR(usize::from(IDD_GENERAL_SETTINGS_DIALOG) as *const u16),
                        hwnd,
                        Some(general_tab_proc),
                        LPARAM(0),
                    )
                }
                .unwrap_or_default();

                if !p0.0.is_null() {
                    let mut page_rect = RECT::default();
                    if unsafe { GetClientRect(p0, &mut page_rect) }.is_ok() {
                        OPTIONS_BASE_PAGE_WIDTH.with(|width| {
                            *width.borrow_mut() = page_rect.right - page_rect.left;
                        });
                    }
                }

                // Enable vertical scrollbar ONLY on tall legacy tabs (Taskbar & General).
                // Fan Control uses a zero-scroll responsive single-screen dashboard.
                for p in [p1, p2] {
                    if !p.0.is_null() {
                        unsafe {
                            let st = GetWindowLongW(p, GWL_STYLE) as u32;
                            SetWindowLongW(p, GWL_STYLE, (st | WS_VSCROLL.0) as i32);
                        }
                    }
                }

                let init_tab = with_draft(|d| d.initial_tab).unwrap_or(0);
                let sidebar = create_options_sidebar(hwnd, titles.clone(), init_tab);
                with_draft_mut(|d| {
                    d.pages = [p0, p1, p2];
                    d.sidebar = sidebar;
                    d.tab_titles = titles;
                    d.active_tab = init_tab;
                });

                // Spacious modern default dimensions so Fan Control fits cleanly without scrolling.
                let dpi = get_window_dpi(hwnd);
                let target_w = scale_dpi(900, dpi);
                let target_h = scale_dpi(668, dpi);
                let mut wr = RECT::default();
                if unsafe { GetWindowRect(hwnd, &mut wr) }.is_ok() {
                    let new_w = (wr.right - wr.left).max(target_w);
                    let new_h = (wr.bottom - wr.top).max(target_h);
                    let _ = unsafe {
                        SetWindowPos(
                            hwnd,
                            HWND::default(),
                            0,
                            0,
                            new_w,
                            new_h,
                            SWP_NOMOVE | SWP_NOZORDER,
                        )
                    };
                }

                layout_options_dialog(hwnd);
                switch_visible_page(hwnd, init_tab);
                1
            }
            WM_SIZE => {
                layout_options_dialog(hwnd);
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                1
            }
            WM_GETMINMAXINFO => {
                set_options_minimum_size(hwnd, lparam);
                0
            }
            WM_SIDEBAR_SELECT => {
                let sel = wparam.0.min(2);
                switch_visible_page(hwnd, sel);
                1
            }
            WM_PAINT => {
                paint_options_header_and_footer(hwnd);
                1
            }
            WM_ERASEBKGND | WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN
            | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                handle_warm_ctlcolor(hwnd, msg, wparam).unwrap_or(0)
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as u16;
                match id {
                    IDC_APPLY_BUTTON => {
                        collect_all_tabs();
                        with_draft_mut(|d| d.applied = true);
                        1
                    }
                    IDOK => {
                        collect_all_tabs();
                        with_draft_mut(|d| d.applied = true);
                        let _ = unsafe { EndDialog(hwnd, IDOK as isize) };
                        1
                    }
                    IDCANCEL => {
                        let _ = unsafe { EndDialog(hwnd, IDCANCEL as isize) };
                        1
                    }
                    _ => 0,
                }
            }
            _ => 0,
        }
    }

    fn page_subtitle(idx: usize) -> &'static str {
        match idx {
            0 => "实时监控 CPU/GPU 温度与双风扇转速，调整温控模式与阶梯曲线",
            1 => "配置 Windows 任务栏嵌入监控条布局、配色与显示项",
            _ => "管理语言、硬件传感器、告警阈值与开机自启策略",
        }
    }

    fn paint_options_header_and_footer(hwnd: HWND) {
        let dpi = get_window_dpi(hwnd);
        let sidebar_w = scale_dpi(SIDEBAR_WIDTH_96, dpi);
        let header_h = scale_dpi(HEADER_HEIGHT_96, dpi);
        let footer_h = scale_dpi(FOOTER_HEIGHT_96, dpi);
        let (idx, title) = with_draft(|d| {
            let t = d
                .tab_titles
                .get(d.active_tab)
                .cloned()
                .unwrap_or_else(|| "选项设置".to_owned());
            (d.active_tab, t)
        })
        .unwrap_or((0, "选项设置".to_owned()));
        paint_options_chrome(
            hwnd,
            sidebar_w,
            header_h,
            footer_h,
            &title,
            page_subtitle(idx),
        );
    }

    fn layout_options_dialog(hwnd: HWND) {
        let mut rc = RECT::default();
        // SAFETY: Querying Options dialog client area for dynamic resize layout.
        if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
            return;
        }
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;
        let dpi = get_window_dpi(hwnd);
        let (min_width, min_height) = minimum_options_client_size(dpi);
        if cw < min_width || ch < min_height {
            return;
        }
        let sidebar_w = scale_dpi(SIDEBAR_WIDTH_96, dpi);
        let header_h = scale_dpi(HEADER_HEIGHT_96, dpi);
        let footer_h = scale_dpi(FOOTER_HEIGHT_96, dpi);
        let m = scale_dpi(16, dpi);
        let gap = scale_dpi(8, dpi);
        let content_cw = (cw - sidebar_w).max(160);
        let bw = options_button_width(content_cw, dpi);
        let bh = scale_dpi(30, dpi);
        let btn_y = ch - footer_h + (footer_h - bh) / 2;
        let apply_x = cw - m - bw;
        let cancel_x = apply_x - gap - bw;
        let ok_x = cancel_x - gap - bw;

        let handles = with_draft(|d| (d.sidebar, d.pages));
        // SAFETY: Repositioning left sidebar, footer buttons, and all 3 child tab pages.
        unsafe {
            if let Ok(b) = GetDlgItem(hwnd, i32::from(IDOK)) {
                let _ = MoveWindow(b, ok_x, btn_y, bw, bh, true);
            }
            if let Ok(b) = GetDlgItem(hwnd, i32::from(IDCANCEL)) {
                let _ = MoveWindow(b, cancel_x, btn_y, bw, bh, true);
            }
            if let Ok(b) = GetDlgItem(hwnd, i32::from(IDC_APPLY_BUTTON)) {
                let _ = MoveWindow(b, apply_x, btn_y, bw, bh, true);
            }
            let page_x = sidebar_w;
            let page_y = header_h;
            let pw = (cw - sidebar_w).max(160);
            let ph = (ch - header_h - footer_h).max(120);
            if let Some((sidebar, pages)) = handles {
                if !sidebar.0.is_null() {
                    let _ = MoveWindow(sidebar, 0, 0, sidebar_w, ch, true);
                }
                for p in pages {
                    if !p.0.is_null() {
                        let _ = MoveWindow(p, page_x, page_y, pw, ph, true);
                    }
                }
            }
        }
    }

    fn minimum_options_client_size(dpi: i32) -> (i32, i32) {
        let sidebar_w = scale_dpi(SIDEBAR_WIDTH_96, dpi);
        let margin = scale_dpi(10, dpi);
        let button_gap = scale_dpi(8, dpi);
        let button_width = scale_dpi(76, dpi);
        let button_row = sidebar_w + margin * 2 + button_width * 3 + button_gap * 2;
        let page_width = OPTIONS_BASE_PAGE_WIDTH.with(|width| *width.borrow());
        let page_min_width = if page_width > 0 {
            sidebar_w + (page_width * 3 / 4) + margin * 2 + scale_dpi(28, dpi)
        } else {
            sidebar_w + scale_dpi(340, dpi)
        };
        (page_min_width.max(button_row), scale_dpi(220, dpi))
    }

    fn options_button_width(client_width: i32, dpi: i32) -> i32 {
        let margin = scale_dpi(10, dpi);
        let gap = scale_dpi(8, dpi);
        let preferred = scale_dpi(76, dpi);
        let minimum = scale_dpi(44, dpi);
        let available = ((client_width - margin * 2 - gap * 2) / 3).max(minimum);
        preferred.min(available)
    }

    fn set_options_minimum_size(hwnd: HWND, lparam: LPARAM) {
        if lparam.0 == 0 {
            return;
        }
        let dpi = get_window_dpi(hwnd);
        let (client_min_width, client_min_height) = minimum_options_client_size(dpi);
        let mut window_rect = RECT::default();
        let mut client_rect = RECT::default();
        // SAFETY: Measuring dialog frame dimensions to convert client minimums to track size.
        let (frame_width, frame_height) = unsafe {
            let window_ok = GetWindowRect(hwnd, &mut window_rect).is_ok();
            let client_ok = GetClientRect(hwnd, &mut client_rect).is_ok();
            if window_ok && client_ok {
                (
                    (window_rect.right - window_rect.left) - (client_rect.right - client_rect.left),
                    (window_rect.bottom - window_rect.top) - (client_rect.bottom - client_rect.top),
                )
            } else {
                (scale_dpi(16, dpi), scale_dpi(39, dpi))
            }
        };
        // SAFETY: WM_GETMINMAXINFO supplies a writable MINMAXINFO pointer in LPARAM.
        let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
        info.ptMinTrackSize = POINT {
            x: client_min_width + frame_width.max(0),
            y: client_min_height + frame_height.max(0),
        };
    }

    fn switch_visible_page(parent: HWND, active: usize) {
        let handles = with_draft_mut(|d| {
            d.active_tab = active;
            (d.sidebar, d.pages)
        });
        if let Some((sidebar, pages)) = handles {
            set_sidebar_active(sidebar, active);
            for (i, p) in pages.iter().copied().enumerate() {
                if !p.0.is_null() {
                    // SAFETY: Showing active child tab page and hiding others.
                    let _ = unsafe { ShowWindow(p, if i == active { SW_SHOW } else { SW_HIDE }) };
                }
            }
        }
        // SAFETY: Repainting page header title/subtitle for newly active tab.
        let _ = unsafe { InvalidateRect(parent, None, false) };
    }

    fn collect_all_tabs() {
        let Some(pages) = with_draft(|d| d.pages) else {
            return;
        };
        if !pages[0].0.is_null() {
            fan_settings::save_fan_tab(pages[0]);
        }
        with_draft_mut(|d| {
            if !pages[1].0.is_null() {
                taskbar_settings::save_controls(pages[1], &mut d.cfg);
            }
            if !pages[2].0.is_null() {
                save_general_tab(pages[2], &mut d.cfg);
            }
        });
    }

    // --- Tab 2: IDD_GENERAL_SETTINGS_DIALOG ---

    fn load_general_tab(hwnd: HWND, cfg: &AppConfig) {
        let g = &cfg.general;
        set_check(hwnd, IDC_CHECK_UPDATE_CHECK, g.check_update_when_start);
        set_check(hwnd, IDC_GITHUB_RADIO, g.update_source == 0);
        set_check(hwnd, IDC_GITEE_RADIO, g.update_source != 0);
        set_check(hwnd, IDC_AUTO_RUN_CHECK, g.auto_start);
        set_check(
            hwnd,
            IDC_AUTO_RUN_METHOD_REGESTRY_RADIO,
            !g.auto_run_by_task_scheduler,
        );
        set_check(
            hwnd,
            IDC_AUTO_RUN_METHOD_TASK_SCHEDULE_RADIO,
            g.auto_run_by_task_scheduler,
        );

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

        set_check(hwnd, IDC_SAVE_TO_APPDATA_RADIO, !g.portable_mode);
        set_check(hwnd, IDC_SAVE_TO_PROGRAM_DIR_RADIO, g.portable_mode);
        set_check(hwnd, IDC_SHOW_NOTIFY_ICON_CHECK, g.show_notify_icon);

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

        set_check(hwnd, IDC_CPU_CHECK, g.is_hardware_enabled(HI_CPU));
        set_check(hwnd, IDC_GPU_CHECK, g.is_hardware_enabled(HI_GPU));
        set_check(hwnd, IDC_HDD_CHECK, g.is_hardware_enabled(HI_HDD));
        set_check(hwnd, IDC_MBD_CHECK, g.is_hardware_enabled(HI_MBD));

        set_check(hwnd, IDC_SHOW_ALL_CONNECTION_CHECK, g.show_all_interface);
        set_check(hwnd, IDC_USE_CPU_TIME_RADIO, !g.cpu_usage_by_pdh);
        set_check(hwnd, IDC_USE_PDH_RADIO, g.cpu_usage_by_pdh);
        set_dlg_text(
            hwnd,
            IDC_MONITOR_SPAN_EDIT,
            &g.refresh_interval_ms.to_string(),
        );
    }

    fn save_general_tab(hwnd: HWND, cfg: &mut AppConfig) {
        let g = &mut cfg.general;
        g.check_update_when_start = get_check(hwnd, IDC_CHECK_UPDATE_CHECK);
        g.update_source = u8::from(get_check(hwnd, IDC_GITEE_RADIO));
        g.auto_start = get_check(hwnd, IDC_AUTO_RUN_CHECK);
        g.auto_run_by_task_scheduler = get_check(hwnd, IDC_AUTO_RUN_METHOD_TASK_SCHEDULE_RADIO);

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

        g.portable_mode = get_check(hwnd, IDC_SAVE_TO_PROGRAM_DIR_RADIO);
        g.show_notify_icon = get_check(hwnd, IDC_SHOW_NOTIFY_ICON_CHECK);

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

        g.show_all_interface = get_check(hwnd, IDC_SHOW_ALL_CONNECTION_CHECK);
        g.cpu_usage_by_pdh = get_check(hwnd, IDC_USE_PDH_RADIO);
        g.refresh_interval_ms =
            get_dlg_i32(hwnd, IDC_MONITOR_SPAN_EDIT, 1000).clamp(200, 30_000) as u32;
    }

    unsafe extern "system" fn general_tab_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> isize {
        let content_h = GEN_CONTENT_H.with(|h| *h.borrow());
        match msg {
            WM_INITDIALOG => {
                translate_dialog(hwnd);
                reposition_general_controls(hwnd);
                if let Ok(btn) = unsafe { GetDlgItem(hwnd, i32::from(IDC_PLUGIN_MANAGE_BUTTON)) } {
                    let _ = unsafe { ShowWindow(btn, SW_HIDE) };
                }
                style_dialog_children(hwnd, &[]);
                let measured =
                    measure_dialog_content_height(hwnd, scale_dpi(12, get_window_dpi(hwnd)));
                GEN_CONTENT_H.with(|h| *h.borrow_mut() = measured);
                GEN_SCROLL_Y.with(|y| *y.borrow_mut() = 0);
                with_draft(|d| load_general_tab(hwnd, &d.cfg));
                1
            }
            WM_ERASEBKGND | WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN
            | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                handle_warm_ctlcolor_cards(hwnd, msg, wparam, lparam).unwrap_or(0)
            }
            WM_SIZE => {
                let mut scroll_y = GEN_SCROLL_Y.with(|y| *y.borrow());
                sync_vertical_scroll(hwnd, &mut scroll_y, content_h);
                GEN_SCROLL_Y.with(|y| *y.borrow_mut() = scroll_y);
                1
            }
            WM_SHOWWINDOW if wparam.0 != 0 => {
                let mut scroll_y = GEN_SCROLL_Y.with(|y| *y.borrow());
                sync_vertical_scroll(hwnd, &mut scroll_y, content_h);
                GEN_SCROLL_Y.with(|y| *y.borrow_mut() = scroll_y);
                1
            }
            WM_VSCROLL => {
                let mut scroll_y = GEN_SCROLL_Y.with(|y| *y.borrow());
                handle_vscroll(hwnd, wparam, &mut scroll_y, content_h);
                GEN_SCROLL_Y.with(|y| *y.borrow_mut() = scroll_y);
                1
            }
            WM_MOUSEWHEEL => {
                let mut scroll_y = GEN_SCROLL_Y.with(|y| *y.borrow());
                let mut wheel_rem = GEN_WHEEL_REMAINDER.with(|r| *r.borrow());
                handle_mousewheel_scroll(hwnd, wparam, &mut scroll_y, content_h, &mut wheel_rem);
                GEN_SCROLL_Y.with(|y| *y.borrow_mut() = scroll_y);
                GEN_WHEEL_REMAINDER.with(|r| *r.borrow_mut() = wheel_rem);
                1
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as u16;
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
                        set_dlg_text(hwnd, IDC_MONITOR_SPAN_EDIT, "1000");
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
                    _ => 0,
                }
            }
            _ => 0,
        }
    }

    /// Direct port of `CGeneralSettingsDlg::InitializeControls` (`GeneralSettingsDlg.cpp:69-134`).
    fn reposition_general_controls(hwnd: HWND) {
        reposition_text_based_controls(hwnd, &[(COL_L4, IDC_CHECK_NOW_BUTTON, 16)]);
        reposition_text_based_controls(
            hwnd,
            &[
                (COL_L4, IDC_UPDATE_SORUCE_STATIC, 0),
                (COL_L3, IDC_GITHUB_RADIO, 0),
                (COL_L2, IDC_GITEE_RADIO, 0),
            ],
        );
        reposition_text_based_controls(hwnd, &[(COL_L4, IDC_RESET_AUTO_RUN_BUTTON, 16)]);
        reposition_text_based_controls(
            hwnd,
            &[
                (COL_L4, IDC_LANGUAGE_STATIC, 0),
                (COL_L3, IDC_LANGUAGE_COMBO, 0),
            ],
        );
        reposition_text_based_controls(
            hwnd,
            &[
                (COL_L4, IDC_TODAY_TRAFFIC_TIP_CHECK, 24),
                (COL_L3, IDC_TODAY_TRAFFIC_TIP_EDIT, 0),
                (COL_L2, IDC_TODAY_TRAFFIC_TIP_COMBO, 0),
                (COL_L1, IDC_TODAY_TRAFFIC_BACK_STATIC, 0),
            ],
        );
        reposition_text_based_controls(
            hwnd,
            &[
                (COL_L4, IDC_MEMORY_USAGE_TIP_CHECK, 24),
                (COL_L3, IDC_MEMORY_USAGE_TIP_EDIT, 0),
                (COL_L2, IDC_MEMORY_USAGE_BACK_STATIC, 0),
                (COL_L4, IDC_CPU_TEMP_TIP_CHECK, 24),
                (COL_L3, IDC_CPU_TEMP_TIP_EDIT, 0),
                (COL_L2, IDC_CPU_TEMP_STATIC, 0),
                (COL_L4, IDC_GPU_TEMP_TIP_CHECK, 24),
                (COL_L3, IDC_GPU_TEMP_TIP_EDIT, 0),
                (COL_L2, IDC_GPU_TEMP_STATIC, 0),
                (COL_L4, IDC_HDD_TEMP_TIP_CHECK, 24),
                (COL_L3, IDC_HDD_TIP_EDIT, 0),
                (COL_L2, IDC_HDD_STATIC, 0),
                (COL_L4, IDC_MBD_TEMP_TIP_CHECK, 24),
                (COL_L3, IDC_MBD_TEMP_TIP_EDIT, 0),
                (COL_L2, IDC_MBD_TEMP_STATIC, 0),
            ],
        );
        reposition_text_based_controls(
            hwnd,
            &[
                (COL_L1, IDC_SELECT_HDD_STATIC, 0),
                (COL_C0, IDC_SELECT_HARD_DISK_COMBO, 0),
                (COL_L1, IDC_SELECT_CPU_STATIC, 0),
                (COL_C0, IDC_SELECT_CPU_COMBO, 0),
            ],
        );
        reposition_text_based_controls(hwnd, &[(COL_L4, IDC_SELECT_CONNECTIONS_BUTTON, 32)]);
        reposition_text_based_controls(
            hwnd,
            &[
                (COL_L4, IDC_MONITOR_INTERVAL_STATIC, 0),
                (COL_L3, IDC_MONITOR_SPAN_EDIT, 0),
                (COL_L2, IDC_MILLISECONDS_STATIC, 0),
                (COL_L1, IDC_RESTORE_DEFAULT_TIME_SPAN_BUTTON, 16),
            ],
        );
    }

    #[cfg(test)]
    mod layout_tests {
        use super::{OPTIONS_BASE_PAGE_WIDTH, minimum_options_client_size, options_button_width};

        #[test]
        fn button_row_stays_inside_a_narrow_client_area() {
            let client_width = 200;
            let margin = 10;
            let gap = 8;
            let button_width = options_button_width(client_width, 96);
            let first_button_x = client_width - margin - button_width * 3 - gap * 2;

            assert_eq!(button_width, 54);
            assert!(first_button_x >= margin);
        }

        #[test]
        fn minimum_width_fits_the_preferred_button_row() {
            let (width, _) = minimum_options_client_size(96);
            assert!(width >= 10 * 2 + 76 * 3 + 8 * 2);
        }

        #[test]
        fn minimum_width_keeps_the_fan_page_above_its_scale_floor() {
            OPTIONS_BASE_PAGE_WIDTH.with(|page_width| *page_width.borrow_mut() = 400);
            let (width, _) = minimum_options_client_size(96);

            assert!(width >= 400 * 3 / 4 + 10 * 2 + 28);
        }
    }
}

#[cfg(windows)]
pub use win::{show_options_dialog, with_draft, with_draft_mut};
