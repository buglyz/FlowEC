//! Direct binding for upstream `IDD_OPTIONS_DIALOG`, `IDD_MAIN_WND_SETTINGS_DIALOG`,
//! and `IDD_GENERAL_SETTINGS_DIALOG` (`OptionsDlg.cpp`, `MainWndSettingsDlg.cpp`, `GeneralSettingsDlg.cpp`).

#[cfg(windows)]
mod win {
    use std::cell::RefCell;

    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{DeleteObject, HBRUSH, InvalidateRect};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateDialogParamW, DialogBoxParamW, EndDialog, GWL_STYLE, GetClientRect, GetDlgItem,
        GetWindowLongW, GetWindowRect, MINMAXINFO, MoveWindow, SW_HIDE, SW_SHOW, SWP_NOMOVE,
        SWP_NOZORDER, SetWindowLongW, SetWindowPos, ShowWindow, WM_COMMAND, WM_CTLCOLORBTN,
        WM_CTLCOLORDLG, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY,
        WM_ERASEBKGND, WM_GETMINMAXINFO, WM_INITDIALOG, WM_MOUSEWHEEL, WM_PAINT, WM_SHOWWINDOW,
        WM_SIZE, WM_VSCROLL, WS_VSCROLL,
    };
    use windows::core::PCWSTR;

    use crate::config::{
        AppConfig, DoubleClickAction, HI_CPU, HI_GPU, HI_HDD, HI_MBD, MemoryDisplayMode,
        SpeedUnitSelect,
    };
    use crate::ecc::EccClient;
    use crate::i18n::{available_languages, load_text, translate_dialog};
    use crate::resource::{
        IDC_ALOW_OUT_OF_BORDER_CHECK, IDC_ALWAYS_ON_TOP_CHECK, IDC_APPLY_BUTTON,
        IDC_AUTO_RUN_CHECK, IDC_AUTO_RUN_METHOD_REGESTRY_RADIO,
        IDC_AUTO_RUN_METHOD_TASK_SCHEDULE_RADIO, IDC_BROWSE_BUTTON, IDC_CHECK_NOW_BUTTON,
        IDC_CHECK_UPDATE_CHECK, IDC_CPU_CHECK, IDC_CPU_TEMP_STATIC, IDC_CPU_TEMP_TIP_CHECK,
        IDC_CPU_TEMP_TIP_EDIT, IDC_DISPLAY_TEXT_SETTING_BUTTON, IDC_DOUBLE_CLICK_ACTION_STATIC,
        IDC_DOUBLE_CLICK_COMBO, IDC_EXE_PATH_EDIT, IDC_EXE_PATH_STATIC, IDC_FONT_NAME_EDIT,
        IDC_FONT_SIZE_EDIT, IDC_FONT_SIZE_STATIC, IDC_FONT_STATIC, IDC_FULLSCREEN_HIDE_CHECK,
        IDC_GITEE_RADIO, IDC_GITHUB_RADIO, IDC_GPU_CHECK, IDC_GPU_TEMP_STATIC,
        IDC_GPU_TEMP_TIP_CHECK, IDC_GPU_TEMP_TIP_EDIT, IDC_HDD_CHECK, IDC_HDD_STATIC,
        IDC_HDD_TEMP_TIP_CHECK, IDC_HDD_TIP_EDIT, IDC_HIDE_PERCENTAGE_CHECK, IDC_HIDE_UNIT_CHECK,
        IDC_LANGUAGE_COMBO, IDC_LANGUAGE_STATIC, IDC_LOCK_WINDOW_POS_CHECK, IDC_MBD_CHECK,
        IDC_MBD_TEMP_STATIC, IDC_MBD_TEMP_TIP_CHECK, IDC_MBD_TEMP_TIP_EDIT,
        IDC_MEMORY_DISPLAY_COMBO, IDC_MEMORY_DISPLAY_MODE_STATIC, IDC_MEMORY_USAGE_BACK_STATIC,
        IDC_MEMORY_USAGE_TIP_CHECK, IDC_MEMORY_USAGE_TIP_EDIT, IDC_MILLISECONDS_STATIC,
        IDC_MONITOR_INTERVAL_STATIC, IDC_MONITOR_SPAN_EDIT, IDC_MOUSE_PENETRATE_CHECK,
        IDC_OPEN_CONFIG_PATH_BUTTON, IDC_PLUGIN_MANAGE_BUTTON, IDC_RESET_AUTO_RUN_BUTTON,
        IDC_RESOTRE_SKIN_DEFAULT_BUTTON, IDC_RESTORE_DEFAULT_TIME_SPAN_BUTTON,
        IDC_SAVE_TO_APPDATA_RADIO, IDC_SAVE_TO_PROGRAM_DIR_RADIO, IDC_SELECT_CONNECTIONS_BUTTON,
        IDC_SELECT_CPU_COMBO, IDC_SELECT_CPU_STATIC, IDC_SELECT_HARD_DISK_COMBO,
        IDC_SELECT_HDD_STATIC, IDC_SEPARATE_VALUE_UNIT_CHECK, IDC_SET_FONT_BUTTON,
        IDC_SHOW_ALL_CONNECTION_CHECK, IDC_SHOW_NOTIFY_ICON_CHECK, IDC_SHOW_TOOL_TIP_CHK,
        IDC_SPECIFY_EACH_ITEM_COLOR_CHECK, IDC_SPEED_SHORT_MODE_CHECK2, IDC_SWITCH_UP_DOWN_CHECK,
        IDC_TAB1, IDC_TEXT_COLOR_STATIC, IDC_TODAY_TRAFFIC_BACK_STATIC,
        IDC_TODAY_TRAFFIC_TIP_CHECK, IDC_TODAY_TRAFFIC_TIP_COMBO, IDC_TODAY_TRAFFIC_TIP_EDIT,
        IDC_TXT_COLOR_LABEL_STATIC, IDC_UNIT_BIT_RADIO, IDC_UNIT_BYTE_RADIO, IDC_UNIT_COMBO,
        IDC_UPDATE_SORUCE_STATIC, IDC_USE_CPU_TIME_RADIO, IDC_USE_PDH_RADIO, IDCANCEL,
        IDD_FAN_SETTINGS_DIALOG, IDD_GENERAL_SETTINGS_DIALOG, IDD_MAIN_WND_SETTINGS_DIALOG,
        IDD_OPTIONS_DIALOG, IDD_TASKBAR_SETTINGS_DIALOG, IDOK,
    };
    use crate::skin::SkinFile;
    use crate::ui::dialogs::fan_settings;
    use crate::ui::dialogs::helpers::{
        COL_C0, COL_L1, COL_L2, COL_L3, COL_L4, COL_R1, COL_R2, COL_R3, combo_get_sel,
        combo_reset_and_fill, get_check, get_dlg_i32, get_dlg_text, handle_mousewheel_scroll,
        handle_vscroll, init_rc_dialog, invalidate_dlg_item, make_static_clickable,
        measure_dialog_content_height, replace_color_brush, reposition_text_based_controls,
        set_check, set_dlg_text, sync_vertical_scroll,
    };
    use crate::ui::dialogs::modern_chrome::{
        WM_SIDEBAR_SELECT, create_options_sidebar, handle_warm_ctlcolor,
        handle_warm_ctlcolor_cards, paint_options_chrome, set_sidebar_active,
        style_dialog_children, style_dialog_children_on_surface,
    };
    use crate::ui::dialogs::sub_dialogs::{
        show_display_text_dialog, show_main_color_dialog, show_select_connections_dialog,
    };
    use crate::ui::dialogs::taskbar_settings;
    use crate::ui::theme::BG_SURFACE;
    use crate::win32::{
        current_module, get_window_dpi, open_url_or_file, pick_color_dialog, pick_font_dialog,
        scale_dpi,
    };

    const SIDEBAR_WIDTH_96: i32 = 184;
    const HEADER_HEIGHT_96: i32 = 54;
    const FOOTER_HEIGHT_96: i32 = 52;

    pub struct OptionsDraft {
        pub cfg: AppConfig,
        pub ecc_client: EccClient,
        pub initial_tab: usize,
        pub active_tab: usize,
        pub tab_titles: Vec<String>,
        pub skin: SkinFile,
        pub plugin_items: Vec<(String, String)>,
        pub adapter_names: Vec<String>,
        pub applied: bool,
        pub pages: [HWND; 4],
        pub sidebar: HWND,
    }

    thread_local! {
        static DRAFT: RefCell<Option<OptionsDraft>> = const { RefCell::new(None) };
        static MAIN_TAB_BRUSH: RefCell<HBRUSH> = RefCell::new(HBRUSH::default());
        static GEN_SCROLL_Y: RefCell<i32> = const { RefCell::new(0) };
        static GEN_CONTENT_H: RefCell<i32> = const { RefCell::new(820) };
        static GEN_WHEEL_REMAINDER: RefCell<i32> = const { RefCell::new(0) };
        static OPTIONS_BASE_PAGE_WIDTH: RefCell<i32> = const { RefCell::new(0) };
    }

    pub fn with_draft<R>(f: impl FnOnce(&OptionsDraft) -> R) -> Option<R> {
        DRAFT.with(|cell| cell.borrow().as_ref().map(f))
    }

    pub fn with_draft_mut<R>(f: impl FnOnce(&mut OptionsDraft) -> R) -> Option<R> {
        DRAFT.with(|cell| cell.borrow_mut().as_mut().map(f))
    }

    /// Show upstream `COptionsDlg` (`IDD_OPTIONS_DIALOG`) at `initial_tab`
    /// (0=Main, 1=Taskbar, 2=General, 3=Fan Control).
    pub fn show_options_dialog(
        owner: HWND,
        cfg: &mut AppConfig,
        ecc_client: EccClient,
        skin: &SkinFile,
        plugin_items: &[(String, String)],
        adapter_names: &[String],
        initial_tab: usize,
    ) -> bool {
        OPTIONS_BASE_PAGE_WIDTH.with(|width| *width.borrow_mut() = 0);
        DRAFT.with(|cell| {
            *cell.borrow_mut() = Some(OptionsDraft {
                cfg: cfg.clone(),
                ecc_client,
                initial_tab: initial_tab.min(3),
                active_tab: initial_tab.min(3),
                tab_titles: Vec::new(),
                skin: skin.clone(),
                plugin_items: plugin_items.to_vec(),
                adapter_names: adapter_names.to_vec(),
                applied: false,
                pages: [HWND::default(); 4],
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
                if get_dlg_text(hwnd, IDOK.0 as u16).eq_ignore_ascii_case("OK") {
                    set_dlg_text(hwnd, IDOK.0 as u16, "确定");
                }
                if get_dlg_text(hwnd, IDCANCEL.0 as u16).eq_ignore_ascii_case("Cancel") {
                    set_dlg_text(hwnd, IDCANCEL.0 as u16, "取消");
                }
                style_dialog_children_on_surface(hwnd, &[IDOK.0 as u16], BG_SURFACE);

                if let Ok(tab) = unsafe { GetDlgItem(hwnd, i32::from(IDC_TAB1)) } {
                    // Hide legacy top tab strip; replaced by Warm Paper left navigation sidebar.
                    let _ = unsafe { ShowWindow(tab, SW_HIDE) };
                }

                let titles = vec![
                    load_text("IDS_MAIN_WINDOW_SETTINGS"),
                    load_text("IDS_TASKBAR_WINDOW_SETTINGS"),
                    load_text("IDS_GENERAL_SETTINGS"),
                    "风扇控制".to_owned(),
                ];

                let hinst = current_module();
                let p0 = unsafe {
                    CreateDialogParamW(
                        hinst,
                        PCWSTR(usize::from(IDD_MAIN_WND_SETTINGS_DIALOG) as *const u16),
                        hwnd,
                        Some(main_tab_proc),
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
                let p3 = unsafe {
                    CreateDialogParamW(
                        hinst,
                        PCWSTR(usize::from(IDD_FAN_SETTINGS_DIALOG) as *const u16),
                        hwnd,
                        Some(fan_settings::fan_tab_proc),
                        LPARAM(0),
                    )
                }
                .unwrap_or_default();

                if !p3.0.is_null() {
                    let mut page_rect = RECT::default();
                    if unsafe { GetClientRect(p3, &mut page_rect) }.is_ok() {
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
                    d.pages = [p0, p1, p2, p3];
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
                let sel = wparam.0.min(3);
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
            0 => "自定义桌面悬浮窗字体、颜色、显示格式与双击行为",
            1 => "配置 Windows 任务栏嵌入监控条布局、配色与显示项",
            2 => "管理语言、硬件传感器、告警阈值与开机自启策略",
            _ => "实时监控 CPU/GPU 温度与双风扇转速，调整温控模式与阶梯曲线",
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

        // SAFETY: Repositioning left sidebar, footer buttons, and all 4 child tab pages.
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
            with_draft(|d| {
                if !d.sidebar.0.is_null() {
                    let _ = MoveWindow(d.sidebar, 0, 0, sidebar_w, ch, true);
                }
                for &p in &d.pages {
                    if !p.0.is_null() {
                        let _ = MoveWindow(p, page_x, page_y, pw, ph, true);
                    }
                }
            });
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
        with_draft_mut(|d| {
            d.active_tab = active;
            set_sidebar_active(d.sidebar, active);
            for (i, &p) in d.pages.iter().enumerate() {
                if !p.0.is_null() {
                    // SAFETY: Showing active child tab page and hiding others.
                    let _ = unsafe { ShowWindow(p, if i == active { SW_SHOW } else { SW_HIDE }) };
                }
            }
        });
        // SAFETY: Repainting page header title/subtitle for newly active tab.
        let _ = unsafe { InvalidateRect(parent, None, false) };
    }

    fn collect_all_tabs() {
        with_draft_mut(|d| {
            let pages = d.pages;
            if !pages[0].0.is_null() {
                save_main_tab(pages[0], &mut d.cfg);
            }
            if !pages[1].0.is_null() {
                taskbar_settings::save_controls(pages[1], &mut d.cfg);
            }
            if !pages[2].0.is_null() {
                save_general_tab(pages[2], &mut d.cfg);
            }
            if !pages[3].0.is_null() {
                fan_settings::save_fan_tab(pages[3]);
            }
        });
    }

    // --- Tab 0: IDD_MAIN_WND_SETTINGS_DIALOG ---
    fn load_main_tab(hwnd: HWND, cfg: &AppConfig) {
        let fl = &cfg.floating;
        let p = &fl.public;
        set_dlg_text(hwnd, IDC_FONT_NAME_EDIT, &p.font.name);
        set_dlg_text(hwnd, IDC_FONT_SIZE_EDIT, &p.font.size.to_string());
        set_check(
            hwnd,
            IDC_SPECIFY_EACH_ITEM_COLOR_CHECK,
            p.specify_each_item_color,
        );
        set_check(hwnd, IDC_SWITCH_UP_DOWN_CHECK, fl.swap_up_down);
        set_check(hwnd, IDC_SPEED_SHORT_MODE_CHECK2, p.speed_short_mode);
        set_check(
            hwnd,
            IDC_SEPARATE_VALUE_UNIT_CHECK,
            p.separate_value_unit_with_space,
        );
        set_check(hwnd, IDC_SHOW_TOOL_TIP_CHK, p.show_tool_tip);

        let m0 = load_text("IDS_USAGE_PERCENTAGE");
        let m1 = load_text("IDS_MEMORY_USED");
        let m2 = load_text("IDS_MEMORY_AVAILABLE");
        let mem_idx = match p.memory_display {
            MemoryDisplayMode::Percentage => 0,
            MemoryDisplayMode::Used => 1,
            MemoryDisplayMode::Available => 2,
        };
        combo_reset_and_fill(
            hwnd,
            IDC_MEMORY_DISPLAY_COMBO,
            &[m0.as_str(), m1.as_str(), m2.as_str()],
            mem_idx,
        );

        set_check(hwnd, IDC_UNIT_BYTE_RADIO, p.unit_byte);
        set_check(hwnd, IDC_UNIT_BIT_RADIO, !p.unit_byte);
        let u0 = load_text("IDS_AUTO");
        let u1 = format!("{} KB/s", load_text("IDS_FIXED_AS"));
        let u2 = format!("{} MB/s", load_text("IDS_FIXED_AS"));
        let u_idx = match p.speed_unit {
            SpeedUnitSelect::Auto => 0,
            SpeedUnitSelect::FixedKb => 1,
            SpeedUnitSelect::FixedMb => 2,
        };
        combo_reset_and_fill(
            hwnd,
            IDC_UNIT_COMBO,
            &[u0.as_str(), u1.as_str(), u2.as_str()],
            u_idx,
        );
        set_check(hwnd, IDC_HIDE_UNIT_CHECK, p.hide_unit);
        set_check(hwnd, IDC_HIDE_PERCENTAGE_CHECK, p.hide_percent);

        set_check(hwnd, IDC_ALWAYS_ON_TOP_CHECK, fl.always_on_top);
        set_check(hwnd, IDC_MOUSE_PENETRATE_CHECK, fl.mouse_penetrate);
        set_check(hwnd, IDC_LOCK_WINDOW_POS_CHECK, fl.lock_position);
        set_check(hwnd, IDC_ALOW_OUT_OF_BORDER_CHECK, fl.allow_out_of_border);
        set_check(hwnd, IDC_FULLSCREEN_HIDE_CHECK, fl.hide_on_fullscreen);

        let d0 = load_text("IDS_OPEN_CONNECTION_DETIAL");
        let d1 = load_text("IDS_OPEN_HISTORICAL_TRAFFIC");
        let d2 = load_text("IDS_SHOW_HIDE_MORE_INFO");
        let d3 = load_text("IDS_OPEN_OPTION_SETTINGS");
        let d4 = load_text("IDS_OPEN_TASK_MANAGER");
        let d5 = "打开指定应用程序".to_owned();
        let d6 = load_text("IDS_CHANGE_SKIN");
        let d7 = load_text("IDS_NONE");
        let d8 = "打开风扇控制设置";
        combo_reset_and_fill(
            hwnd,
            IDC_DOUBLE_CLICK_COMBO,
            &[
                d0.as_str(),
                d1.as_str(),
                d2.as_str(),
                d3.as_str(),
                d4.as_str(),
                d5.as_str(),
                d6.as_str(),
                d7.as_str(),
                d8,
            ],
            p.double_click_action.to_combo_index(),
        );
        set_dlg_text(hwnd, IDC_EXE_PATH_EDIT, &p.double_click_exe);

        MAIN_TAB_BRUSH.with(|b| {
            let _ = replace_color_brush(&mut b.borrow_mut(), fl.primary_text_color());
        });
        invalidate_dlg_item(hwnd, IDC_TEXT_COLOR_STATIC);
    }

    fn save_main_tab(hwnd: HWND, cfg: &mut AppConfig) {
        let fl = &mut cfg.floating;
        let name = get_dlg_text(hwnd, IDC_FONT_NAME_EDIT);
        if !name.trim().is_empty() {
            fl.public.font.name = name.trim().to_owned();
        }
        fl.public.font.size = get_dlg_i32(hwnd, IDC_FONT_SIZE_EDIT, 10).clamp(5, 72);
        fl.public.specify_each_item_color = get_check(hwnd, IDC_SPECIFY_EACH_ITEM_COLOR_CHECK);
        fl.swap_up_down = get_check(hwnd, IDC_SWITCH_UP_DOWN_CHECK);
        fl.public.speed_short_mode = get_check(hwnd, IDC_SPEED_SHORT_MODE_CHECK2);
        fl.public.separate_value_unit_with_space = get_check(hwnd, IDC_SEPARATE_VALUE_UNIT_CHECK);
        fl.public.show_tool_tip = get_check(hwnd, IDC_SHOW_TOOL_TIP_CHK);
        fl.public.memory_display = match combo_get_sel(hwnd, IDC_MEMORY_DISPLAY_COMBO) {
            1 => MemoryDisplayMode::Used,
            2 => MemoryDisplayMode::Available,
            _ => MemoryDisplayMode::Percentage,
        };
        fl.public.unit_byte = get_check(hwnd, IDC_UNIT_BYTE_RADIO);
        fl.public.speed_unit = match combo_get_sel(hwnd, IDC_UNIT_COMBO) {
            1 => SpeedUnitSelect::FixedKb,
            2 => SpeedUnitSelect::FixedMb,
            _ => SpeedUnitSelect::Auto,
        };
        fl.public.hide_unit = get_check(hwnd, IDC_HIDE_UNIT_CHECK);
        fl.public.hide_percent = get_check(hwnd, IDC_HIDE_PERCENTAGE_CHECK);
        fl.always_on_top = get_check(hwnd, IDC_ALWAYS_ON_TOP_CHECK);
        fl.mouse_penetrate = get_check(hwnd, IDC_MOUSE_PENETRATE_CHECK);
        fl.lock_position = get_check(hwnd, IDC_LOCK_WINDOW_POS_CHECK);
        fl.allow_out_of_border = get_check(hwnd, IDC_ALOW_OUT_OF_BORDER_CHECK);
        fl.hide_on_fullscreen = get_check(hwnd, IDC_FULLSCREEN_HIDE_CHECK);
        fl.public.double_click_action =
            DoubleClickAction::from_combo_index(combo_get_sel(hwnd, IDC_DOUBLE_CLICK_COMBO));
        fl.public.double_click_exe = get_dlg_text(hwnd, IDC_EXE_PATH_EDIT);
    }

    unsafe extern "system" fn main_tab_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> isize {
        match msg {
            WM_INITDIALOG => {
                translate_dialog(hwnd);
                reposition_main_controls(hwnd);
                style_dialog_children(hwnd, &[]);
                make_static_clickable(hwnd, IDC_TEXT_COLOR_STATIC);
                with_draft(|d| load_main_tab(hwnd, &d.cfg));
                1
            }
            WM_CTLCOLORSTATIC => {
                let ctrl = HWND(lparam.0 as *mut _);
                if unsafe { GetDlgItem(hwnd, i32::from(IDC_TEXT_COLOR_STATIC)) }.ok() == Some(ctrl)
                {
                    return MAIN_TAB_BRUSH.with(|b| b.borrow().0 as isize);
                }
                handle_warm_ctlcolor_cards(hwnd, msg, wparam, lparam).unwrap_or(0)
            }
            WM_ERASEBKGND | WM_CTLCOLORDLG | WM_CTLCOLORBTN | WM_CTLCOLOREDIT
            | WM_CTLCOLORLISTBOX => {
                handle_warm_ctlcolor_cards(hwnd, msg, wparam, lparam).unwrap_or(0)
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as u16;
                match id {
                    IDC_SET_FONT_BUTTON => {
                        let dpi = get_window_dpi(hwnd) as u32;
                        with_draft_mut(|d| {
                            if let Some(f) =
                                pick_font_dialog(hwnd, &d.cfg.floating.public.font, dpi)
                            {
                                d.cfg.floating.public.font = f;
                                set_dlg_text(
                                    hwnd,
                                    IDC_FONT_NAME_EDIT,
                                    &d.cfg.floating.public.font.name,
                                );
                                set_dlg_text(
                                    hwnd,
                                    IDC_FONT_SIZE_EDIT,
                                    &d.cfg.floating.public.font.size.to_string(),
                                );
                            }
                        });
                        1
                    }
                    IDC_TEXT_COLOR_STATIC => {
                        with_draft_mut(|d| {
                            if get_check(hwnd, IDC_SPECIFY_EACH_ITEM_COLOR_CHECK) {
                                show_main_color_dialog(hwnd, &mut d.cfg.floating.text_colors);
                            } else if let Some(picked) =
                                pick_color_dialog(hwnd, d.cfg.floating.primary_text_color())
                            {
                                for c in d.cfg.floating.text_colors.values_mut() {
                                    *c = picked;
                                }
                            }
                            let c = d.cfg.floating.primary_text_color();
                            MAIN_TAB_BRUSH.with(|b| {
                                let _ = replace_color_brush(&mut b.borrow_mut(), c);
                            });
                            invalidate_dlg_item(hwnd, IDC_TEXT_COLOR_STATIC);
                        });
                        1
                    }
                    IDC_DISPLAY_TEXT_SETTING_BUTTON => {
                        with_draft_mut(|d| {
                            let _ = show_display_text_dialog(
                                hwnd,
                                true,
                                &mut d.cfg.floating.public.disp_str,
                            );
                        });
                        1
                    }
                    IDC_RESOTRE_SKIN_DEFAULT_BUTTON => {
                        with_draft_mut(|d| {
                            let skin = d.skin.clone();
                            skin.apply_defaults_to_floating(&mut d.cfg.floating);
                            load_main_tab(hwnd, &d.cfg);
                        });
                        1
                    }
                    _ => 0,
                }
            }
            WM_DESTROY => {
                MAIN_TAB_BRUSH.with(|b| {
                    let mut slot = b.borrow_mut();
                    if !slot.0.is_null() {
                        let _ = unsafe { DeleteObject(*slot) };
                        *slot = HBRUSH::default();
                    }
                });
                0
            }
            _ => 0,
        }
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
                        with_draft_mut(|d| {
                            let all = d.adapter_names.clone();
                            let _ = show_select_connections_dialog(
                                hwnd,
                                &all,
                                &mut d.cfg.general.connections_hide,
                            );
                        });
                        1
                    }
                    _ => 0,
                }
            }
            _ => 0,
        }
    }

    /// Direct port of `CMainWndSettingsDlg::InitializeControls` (`MainWndSettingsDlg.cpp:36-70`).
    fn reposition_main_controls(hwnd: HWND) {
        reposition_text_based_controls(
            hwnd,
            &[
                (COL_L4, IDC_FONT_STATIC, 0),
                (COL_C0, IDC_FONT_NAME_EDIT, 0),
                (COL_R1, IDC_FONT_SIZE_STATIC, 0),
                (COL_R2, IDC_FONT_SIZE_EDIT, 0),
                (COL_R3, IDC_SET_FONT_BUTTON, 16),
            ],
        );
        reposition_text_based_controls(
            hwnd,
            &[
                (COL_L2, IDC_TXT_COLOR_LABEL_STATIC, 0),
                (COL_L1, IDC_TEXT_COLOR_STATIC, 0),
                (COL_C0, IDC_SPECIFY_EACH_ITEM_COLOR_CHECK, 16),
                (COL_R1, IDC_RESOTRE_SKIN_DEFAULT_BUTTON, 16),
            ],
        );
        reposition_text_based_controls(hwnd, &[(COL_L4, IDC_DISPLAY_TEXT_SETTING_BUTTON, 16)]);
        reposition_text_based_controls(
            hwnd,
            &[
                (COL_L1, IDC_MEMORY_DISPLAY_MODE_STATIC, 0),
                (COL_C0, IDC_MEMORY_DISPLAY_COMBO, 0),
            ],
        );
        reposition_text_based_controls(
            hwnd,
            &[
                (COL_L1, IDC_DOUBLE_CLICK_ACTION_STATIC, 0),
                (COL_C0, IDC_DOUBLE_CLICK_COMBO, 0),
                (COL_L1, IDC_EXE_PATH_STATIC, 0),
                (COL_C0, IDC_EXE_PATH_EDIT, 0),
                (COL_R1, IDC_BROWSE_BUTTON, 0),
            ],
        );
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
        reposition_text_based_controls(hwnd, &[(COL_L4, IDC_PLUGIN_MANAGE_BUTTON, 32)]);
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
