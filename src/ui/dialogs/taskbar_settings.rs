//! Modern zero-scroll Warm Paper & Terracotta Taskbar Settings page (`IDD_TASKBAR_SETTINGS_DIALOG`).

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
        CBN_SELCHANGE, EN_CHANGE, EnumChildWindows, GWL_STYLE, GetClientRect, GetDlgItem,
        GetParent, GetWindowLongW, IDC_HAND, LoadCursorW, MoveWindow, SW_HIDE, SW_SHOW, SetCursor,
        SetWindowLongW, ShowWindow, WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLORDLG, WM_CTLCOLOREDIT,
        WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_INITDIALOG, WM_LBUTTONDOWN,
        WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WM_SHOWWINDOW, WM_SIZE, WS_CLIPCHILDREN,
    };

    use crate::config::{AppConfig, DoubleClickAction, MemoryDisplayMode, SpeedUnitSelect};
    use crate::i18n::{load_text, translate_dialog};
    use crate::resource::{
        IDC_AUTO_ADAPT_LIGHT_THEME_CHECK, IDC_AUTO_ADAPT_SETTINGS_BUTTON,
        IDC_AUTO_SET_BACK_COLOR_CHECK, IDC_BACKGROUND_TRANSPARENT_CHECK, IDC_BROWSE_BUTTON,
        IDC_DIGIT_NUMBER_COMBO, IDC_DISPLAY_TEXT_SETTING_BUTTON,
        IDC_DISPLAY_TO_SHOW_TASKBAR_WND_COMBO, IDC_DOUBLE_CLICK_COMBO, IDC_EXE_PATH_EDIT,
        IDC_FONT_NAME_EDIT1, IDC_FONT_SIZE_EDIT1, IDC_HIDE_PERCENTAGE_CHECK, IDC_HIDE_UNIT_CHECK,
        IDC_HORIZONTAL_ARRANGE_CHECK, IDC_ITEM_SPACE_EDIT, IDC_MEMORY_DISPLAY_COMBO,
        IDC_NET_SPEED_FIGURE_MAX_VALUE_EDIT, IDC_NET_SPEED_FIGURE_MAX_VALUE_UNIT_COMBO,
        IDC_SEPARATE_VALUE_UNIT_CHECK, IDC_SET_FONT_BUTTON1, IDC_SET_ORDER_BUTTON,
        IDC_SHOW_DASHED_BOX, IDC_SHOW_NET_SPEED_FIGURE_CHECK, IDC_SHOW_STATUS_BAR_CHECK,
        IDC_SHOW_TOOL_TIP_CHK, IDC_SPECIFY_EACH_ITEM_COLOR_CHECK, IDC_SPEED_SHORT_MODE_CHECK,
        IDC_TASKBAR_WND_ON_LEFT_CHECK, IDC_UNIT_COMBO, IDC_USAGE_GRAPH_FOLLOW_SYSTEM_CHECK,
        IDC_VALUE_RIGHT_ALIGN_CHECK, IDC_VERTICAL_MARGIN_EDIT, IDC_WIN11_SETTINGS_BUTTON,
    };
    use crate::ui::dialogs::helpers::{
        combo_get_sel, combo_reset_and_fill, get_check, get_dlg_i32, get_dlg_text, set_check,
        set_dlg_text,
    };
    use crate::ui::dialogs::modern_chrome::style_dialog_children_on_surface;
    use crate::ui::dialogs::options::{with_draft, with_draft_mut};
    use crate::ui::dialogs::sub_dialogs::{
        show_auto_adapt_settings_dialog, show_display_text_dialog, show_set_item_order_dialog,
        show_taskbar_color_dialog, show_win11_taskbar_dialog,
    };
    use crate::ui::dialogs::taskbar_dashboard::{
        TaskbarDashLayout, TaskbarDashSnapshot, TaskbarHit, paint_taskbar_dashboard,
    };
    use crate::ui::theme::{BG_SURFACE, TEXT_PRIMARY, surface_brush};
    use crate::win32::{
        get_window_dpi, pick_color_dialog, pick_exe_file_dialog, pick_font_dialog, scale_dpi,
        secondary_taskbar_handles,
    };

    const WM_MOUSELEAVE: u32 = 0x02A3;

    struct TabUiState {
        text_color: u32,
        back_color: u32,
        graph_color: u32,
        transparent_bg: bool,
        unit_byte: bool,
        cm_graph_type: bool,
        active_preset: Option<usize>,
        preview_font: String,
        hovered: Option<TaskbarHit>,
        tracking: bool,
        syncing: bool,
    }

    thread_local! {
        static TAB_UI: RefCell<TabUiState> = RefCell::new(TabUiState {
            text_color: 0x00FF_FFFF,
            back_color: 0x001E_1E1E,
            graph_color: 0x0032_55BE,
            transparent_bg: true,
            unit_byte: true,
            cm_graph_type: false,
            active_preset: Some(0),
            preview_font: "微软雅黑".to_owned(),
            hovered: None,
            tracking: false,
            syncing: false,
        });
    }

    pub fn load_controls(hwnd: HWND, cfg: &AppConfig) {
        let tb = &cfg.taskbar;
        let p = &tb.public;

        let _ = TAB_UI.try_with(|u| {
            if let Ok(mut st) = u.try_borrow_mut() {
                st.syncing = true;
                st.text_color = tb.primary_colors().label;
                st.back_color = tb.back_color;
                st.graph_color = tb.status_bar_color;
                st.transparent_bg = tb.transparent_bg;
                st.unit_byte = p.unit_byte;
                st.cm_graph_type = tb.cm_graph_type;
                st.active_preset = detect_matching_preset(cfg);
                st.preview_font = p.font.name.clone();
            }
        });

        set_dlg_text(hwnd, IDC_FONT_NAME_EDIT1, &p.font.name);
        set_dlg_text(hwnd, IDC_FONT_SIZE_EDIT1, &p.font.size.to_string());
        set_check(
            hwnd,
            IDC_SPECIFY_EACH_ITEM_COLOR_CHECK,
            p.specify_each_item_color,
        );
        set_check(hwnd, IDC_BACKGROUND_TRANSPARENT_CHECK, tb.transparent_bg);
        set_check(
            hwnd,
            IDC_AUTO_SET_BACK_COLOR_CHECK,
            tb.auto_set_background_color,
        );
        set_check(
            hwnd,
            IDC_AUTO_ADAPT_LIGHT_THEME_CHECK,
            tb.auto_adapt_light_theme,
        );

        set_check(hwnd, IDC_SPEED_SHORT_MODE_CHECK, p.speed_short_mode);
        set_check(hwnd, IDC_VALUE_RIGHT_ALIGN_CHECK, tb.value_right_align);
        combo_reset_and_fill(
            hwnd,
            IDC_DIGIT_NUMBER_COMBO,
            &["3 位", "4 位", "5 位", "6 位", "7 位"],
            usize::from(tb.digits_number.clamp(3, 7) - 3),
        );
        set_check(hwnd, IDC_HORIZONTAL_ARRANGE_CHECK, tb.horizontal_arrange);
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
        set_dlg_text(hwnd, IDC_ITEM_SPACE_EDIT, &tb.item_space.to_string());
        set_dlg_text(
            hwnd,
            IDC_VERTICAL_MARGIN_EDIT,
            &tb.vertical_margin.to_string(),
        );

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

        set_check(hwnd, IDC_TASKBAR_WND_ON_LEFT_CHECK, tb.tbar_wnd_on_left);
        let sec_count = secondary_taskbar_handles().len();
        let mut disp_names = vec!["主显示器".to_owned()];
        for i in 0..sec_count {
            disp_names.push(format!("副显示器 {}", i + 1));
        }
        let disp_refs: Vec<&str> = disp_names.iter().map(String::as_str).collect();
        let disp_sel = if tb.show_taskbar_wnd_in_secondary_display && sec_count > 0 {
            (tb.secondary_display_index + 1).min(disp_names.len() - 1)
        } else {
            0
        };
        combo_reset_and_fill(
            hwnd,
            IDC_DISPLAY_TO_SHOW_TASKBAR_WND_COMBO,
            &disp_refs,
            disp_sel,
        );

        let d0 = load_text("IDS_OPEN_CONNECTION_DETIAL");
        let d1 = load_text("IDS_OPEN_HISTORICAL_TRAFFIC");
        let d2 = load_text("IDS_OPEN_OPTION_SETTINGS");
        let d3 = load_text("IDS_OPEN_TASK_MANAGER");
        let d4 = "打开指定应用程序".to_owned();
        let d5 = "打开风扇控制设置";
        let d6 = load_text("IDS_NONE");
        combo_reset_and_fill(
            hwnd,
            IDC_DOUBLE_CLICK_COMBO,
            &[
                d0.as_str(),
                d1.as_str(),
                d2.as_str(),
                d3.as_str(),
                d4.as_str(),
                d5,
                d6.as_str(),
            ],
            p.double_click_action.to_combo_index(),
        );
        set_dlg_text(hwnd, IDC_EXE_PATH_EDIT, &p.double_click_exe);
        sync_exe_controls_enabled(hwnd, p.double_click_action);

        set_check(hwnd, IDC_SHOW_STATUS_BAR_CHECK, tb.show_status_bar);
        set_check(hwnd, IDC_SHOW_DASHED_BOX, tb.show_graph_dashed_box);
        set_check(
            hwnd,
            IDC_SHOW_NET_SPEED_FIGURE_CHECK,
            tb.show_netspeed_figure,
        );
        set_dlg_text(
            hwnd,
            IDC_NET_SPEED_FIGURE_MAX_VALUE_EDIT,
            &tb.netspeed_figure_max_value.to_string(),
        );
        combo_reset_and_fill(
            hwnd,
            IDC_NET_SPEED_FIGURE_MAX_VALUE_UNIT_COMBO,
            &["KB", "MB"],
            usize::from(tb.netspeed_figure_max_value_unit.min(1)),
        );
        set_check(
            hwnd,
            IDC_USAGE_GRAPH_FOLLOW_SYSTEM_CHECK,
            tb.graph_color_following_system,
        );

        let _ = TAB_UI.try_with(|u| {
            if let Ok(mut st) = u.try_borrow_mut() {
                st.syncing = false;
            }
        });
        // SAFETY: Redrawing custom dashboard canvas (preview pill, swatches, segmented controls).
        let _ = unsafe { InvalidateRect(hwnd, None, false) };
    }

    pub fn save_controls(hwnd: HWND, cfg: &mut AppConfig) {
        let (unit_byte, cm_graph_type) = TAB_UI
            .try_with(|u| {
                u.try_borrow()
                    .map(|st| (st.unit_byte, st.cm_graph_type))
                    .unwrap_or((true, false))
            })
            .unwrap_or((true, false));

        let tb = &mut cfg.taskbar;
        let name = get_dlg_text(hwnd, IDC_FONT_NAME_EDIT1);
        if !name.trim().is_empty() {
            tb.public.font.name = name.trim().to_owned();
        }
        tb.public.font.size = get_dlg_i32(hwnd, IDC_FONT_SIZE_EDIT1, 9).clamp(5, 72);
        tb.public.specify_each_item_color = get_check(hwnd, IDC_SPECIFY_EACH_ITEM_COLOR_CHECK);
        tb.transparent_bg = get_check(hwnd, IDC_BACKGROUND_TRANSPARENT_CHECK);
        tb.auto_set_background_color = get_check(hwnd, IDC_AUTO_SET_BACK_COLOR_CHECK);
        tb.auto_adapt_light_theme = get_check(hwnd, IDC_AUTO_ADAPT_LIGHT_THEME_CHECK);

        tb.public.speed_short_mode = get_check(hwnd, IDC_SPEED_SHORT_MODE_CHECK);
        tb.value_right_align = get_check(hwnd, IDC_VALUE_RIGHT_ALIGN_CHECK);
        tb.digits_number = (combo_get_sel(hwnd, IDC_DIGIT_NUMBER_COMBO) as u8 + 3).clamp(3, 7);
        tb.horizontal_arrange = get_check(hwnd, IDC_HORIZONTAL_ARRANGE_CHECK);
        tb.public.separate_value_unit_with_space = get_check(hwnd, IDC_SEPARATE_VALUE_UNIT_CHECK);
        tb.public.show_tool_tip = get_check(hwnd, IDC_SHOW_TOOL_TIP_CHK);
        tb.public.memory_display = match combo_get_sel(hwnd, IDC_MEMORY_DISPLAY_COMBO) {
            1 => MemoryDisplayMode::Used,
            2 => MemoryDisplayMode::Available,
            _ => MemoryDisplayMode::Percentage,
        };
        tb.item_space = get_dlg_i32(hwnd, IDC_ITEM_SPACE_EDIT, 4).clamp(0, 32);
        tb.vertical_margin = get_dlg_i32(hwnd, IDC_VERTICAL_MARGIN_EDIT, 0).clamp(-10, 10);

        tb.public.unit_byte = unit_byte;
        tb.public.speed_unit = match combo_get_sel(hwnd, IDC_UNIT_COMBO) {
            1 => SpeedUnitSelect::FixedKb,
            2 => SpeedUnitSelect::FixedMb,
            _ => SpeedUnitSelect::Auto,
        };
        tb.public.hide_unit = get_check(hwnd, IDC_HIDE_UNIT_CHECK);
        tb.public.hide_percent = get_check(hwnd, IDC_HIDE_PERCENTAGE_CHECK);

        tb.tbar_wnd_on_left = get_check(hwnd, IDC_TASKBAR_WND_ON_LEFT_CHECK);
        let disp_sel = combo_get_sel(hwnd, IDC_DISPLAY_TO_SHOW_TASKBAR_WND_COMBO);
        tb.show_taskbar_wnd_in_secondary_display = disp_sel > 0;
        tb.secondary_display_index = disp_sel.saturating_sub(1);

        tb.public.double_click_action =
            DoubleClickAction::from_combo_index(combo_get_sel(hwnd, IDC_DOUBLE_CLICK_COMBO));
        tb.public.double_click_exe = get_dlg_text(hwnd, IDC_EXE_PATH_EDIT);

        tb.show_status_bar = get_check(hwnd, IDC_SHOW_STATUS_BAR_CHECK);
        tb.show_graph_dashed_box = get_check(hwnd, IDC_SHOW_DASHED_BOX);
        tb.show_netspeed_figure = get_check(hwnd, IDC_SHOW_NET_SPEED_FIGURE_CHECK);
        tb.netspeed_figure_max_value =
            get_dlg_i32(hwnd, IDC_NET_SPEED_FIGURE_MAX_VALUE_EDIT, 512).max(1) as u64;
        tb.netspeed_figure_max_value_unit =
            combo_get_sel(hwnd, IDC_NET_SPEED_FIGURE_MAX_VALUE_UNIT_COMBO).min(1) as u8;
        tb.graph_color_following_system = get_check(hwnd, IDC_USAGE_GRAPH_FOLLOW_SYSTEM_CHECK);
        tb.cm_graph_type = cm_graph_type;
    }

    pub unsafe extern "system" fn taskbar_tab_proc(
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
                style_dialog_children_on_surface(hwnd, &[IDC_SET_ORDER_BUTTON], BG_SURFACE);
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
                let changed = TAB_UI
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
                let has_hit = TAB_UI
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
            IDC_SET_FONT_BUTTON1 => {
                let dpi = get_window_dpi(hwnd) as u32;
                if let Some(cur_font) = with_draft(|d| d.cfg.taskbar.public.font.clone())
                    && let Some(f) = pick_font_dialog(hwnd, &cur_font, dpi)
                {
                    let name = f.name.clone();
                    set_dlg_text(hwnd, IDC_FONT_NAME_EDIT1, &name);
                    set_dlg_text(hwnd, IDC_FONT_SIZE_EDIT1, &f.size.to_string());
                    with_draft_mut(|d| d.cfg.taskbar.public.font = f);
                    let _ = TAB_UI.try_with(|u| {
                        if let Ok(mut st) = u.try_borrow_mut() {
                            st.preview_font = name;
                        }
                    });
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                }
                1
            }
            IDC_FONT_NAME_EDIT1 if code == EN_CHANGE => {
                let syncing = TAB_UI
                    .try_with(|u| u.try_borrow().map(|st| st.syncing).unwrap_or(false))
                    .unwrap_or(false);
                if !syncing {
                    let name = get_dlg_text(hwnd, IDC_FONT_NAME_EDIT1);
                    let _ = TAB_UI.try_with(|u| {
                        if let Ok(mut st) = u.try_borrow_mut() {
                            st.preview_font = name;
                        }
                    });
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                }
                1
            }
            IDC_BACKGROUND_TRANSPARENT_CHECK => {
                let transparent = get_check(hwnd, IDC_BACKGROUND_TRANSPARENT_CHECK);
                let _ = TAB_UI.try_with(|u| {
                    if let Ok(mut st) = u.try_borrow_mut() {
                        st.transparent_bg = transparent;
                    }
                });
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                1
            }
            IDC_DOUBLE_CLICK_COMBO if code == CBN_SELCHANGE => {
                let action = DoubleClickAction::from_combo_index(combo_get_sel(
                    hwnd,
                    IDC_DOUBLE_CLICK_COMBO,
                ));
                sync_exe_controls_enabled(hwnd, action);
                1
            }
            IDC_BROWSE_BUTTON => {
                let cur = get_dlg_text(hwnd, IDC_EXE_PATH_EDIT);
                if let Some(path) = pick_exe_file_dialog(hwnd, &cur) {
                    set_dlg_text(hwnd, IDC_EXE_PATH_EDIT, &path);
                    with_draft_mut(|d| d.cfg.taskbar.public.double_click_exe = path);
                }
                1
            }
            IDC_AUTO_ADAPT_SETTINGS_BUTTON => {
                if let Some(mut cfg) = with_draft(|d| d.cfg.clone())
                    && show_auto_adapt_settings_dialog(hwnd, &mut cfg)
                {
                    with_draft_mut(|d| d.cfg = cfg);
                }
                1
            }
            IDC_DISPLAY_TEXT_SETTING_BUTTON => {
                if let Some(mut disp) = with_draft(|d| d.cfg.taskbar.public.disp_str.clone())
                    && show_display_text_dialog(hwnd, &mut disp)
                {
                    with_draft_mut(|d| d.cfg.taskbar.public.disp_str = disp);
                }
                1
            }
            IDC_SET_ORDER_BUTTON => {
                if let Some(mut cfg) = with_draft(|d| d.cfg.clone())
                    && show_set_item_order_dialog(hwnd, &mut cfg)
                {
                    with_draft_mut(|d| d.cfg = cfg);
                }
                1
            }
            IDC_WIN11_SETTINGS_BUTTON => {
                if let Some(mut cfg) = with_draft(|d| d.cfg.clone())
                    && show_win11_taskbar_dialog(hwnd, &mut cfg)
                {
                    with_draft_mut(|d| d.cfg = cfg);
                }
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
        let layout = TaskbarDashLayout::compute(
            rc.right - rc.left,
            rc.bottom - rc.top,
            get_window_dpi(hwnd),
        );
        let hit = layout.hit_test(x, y);
        let (need_track, changed) = TAB_UI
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
        let layout = TaskbarDashLayout::compute(
            rc.right - rc.left,
            rc.bottom - rc.top,
            get_window_dpi(hwnd),
        );
        let Some(hit) = layout.hit_test(x, y) else {
            return;
        };
        match hit {
            TaskbarHit::Preset(idx) => {
                let updated = with_draft_mut(|d| {
                    d.cfg.taskbar.apply_preset(idx);
                    d.cfg.clone()
                });
                if let Some(cfg) = updated {
                    load_controls(hwnd, &cfg);
                    let _ = TAB_UI.try_with(|u| {
                        if let Ok(mut st) = u.try_borrow_mut() {
                            st.active_preset = Some(idx);
                        }
                    });
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                }
            }
            TaskbarHit::TextColor => {
                let specify = get_check(hwnd, IDC_SPECIFY_EACH_ITEM_COLOR_CHECK);
                if specify {
                    if let Some(mut colors) = with_draft(|d| d.cfg.taskbar.text_colors.clone())
                        && show_taskbar_color_dialog(hwnd, &mut colors)
                    {
                        with_draft_mut(|d| d.cfg.taskbar.text_colors = colors);
                    }
                } else if let Some(cur) = with_draft(|d| d.cfg.taskbar.primary_colors().label)
                    && let Some(picked) = pick_color_dialog(hwnd, cur)
                {
                    with_draft_mut(|d| {
                        for c in d.cfg.taskbar.text_colors.values_mut() {
                            c.label = picked;
                            c.value = picked;
                        }
                    });
                }
                sync_colors_from_draft(hwnd);
            }
            TaskbarHit::BackColor => {
                if let Some(cur) = with_draft(|d| d.cfg.taskbar.back_color)
                    && let Some(picked) = pick_color_dialog(hwnd, cur)
                {
                    with_draft_mut(|d| d.cfg.taskbar.back_color = picked);
                    sync_colors_from_draft(hwnd);
                }
            }
            TaskbarHit::GraphColor => {
                if let Some(cur) = with_draft(|d| d.cfg.taskbar.status_bar_color)
                    && let Some(picked) = pick_color_dialog(hwnd, cur)
                {
                    with_draft_mut(|d| d.cfg.taskbar.status_bar_color = picked);
                    sync_colors_from_draft(hwnd);
                }
            }
            TaskbarHit::UnitByte(is_byte) => {
                let _ = TAB_UI.try_with(|u| {
                    if let Ok(mut st) = u.try_borrow_mut() {
                        st.unit_byte = is_byte;
                    }
                });
                with_draft_mut(|d| d.cfg.taskbar.public.unit_byte = is_byte);
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
            }
            TaskbarHit::GraphPlot(is_plot) => {
                let _ = TAB_UI.try_with(|u| {
                    if let Ok(mut st) = u.try_borrow_mut() {
                        st.cm_graph_type = is_plot;
                    }
                });
                with_draft_mut(|d| d.cfg.taskbar.cm_graph_type = is_plot);
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
            }
        }
    }

    fn sync_colors_from_draft(hwnd: HWND) {
        if let Some(cfg) = with_draft(|d| d.cfg.clone()) {
            let _ = TAB_UI.try_with(|u| {
                if let Ok(mut st) = u.try_borrow_mut() {
                    st.text_color = cfg.taskbar.primary_colors().label;
                    st.back_color = cfg.taskbar.back_color;
                    st.graph_color = cfg.taskbar.status_bar_color;
                    st.active_preset = detect_matching_preset(&cfg);
                }
            });
            let _ = unsafe { InvalidateRect(hwnd, None, false) };
        }
    }

    fn detect_matching_preset(cfg: &AppConfig) -> Option<usize> {
        let tb = &cfg.taskbar;
        let primary = tb.primary_colors().label;
        tb.presets.iter().position(|p| {
            let p_primary = p
                .text_colors
                .values()
                .next()
                .map(|c| c.label)
                .unwrap_or(primary);
            p.back_color == tb.back_color
                && p.status_bar_color == tb.status_bar_color
                && p_primary == primary
                && p.specify_each_item_color == tb.public.specify_each_item_color
        })
    }

    fn sync_exe_controls_enabled(hwnd: HWND, action: DoubleClickAction) {
        let enable = action == DoubleClickAction::SpecificApp;
        for id in [IDC_EXE_PATH_EDIT, IDC_BROWSE_BUTTON] {
            if let Ok(ctrl) = unsafe { GetDlgItem(hwnd, i32::from(id)) } {
                // SAFETY: Enabling/disabling path edit & browse button based on double-click mode.
                let _ = unsafe { EnableWindow(ctrl, enable) };
            }
        }
    }

    fn polish_control_labels(hwnd: HWND) {
        let overrides = [
            (IDC_SET_FONT_BUTTON1, "选择字体..."),
            (IDC_SET_ORDER_BUTTON, "显示项与顺序..."),
            (IDC_DISPLAY_TEXT_SETTING_BUTTON, "显示文本..."),
            (IDC_AUTO_ADAPT_SETTINGS_BUTTON, "适配设置..."),
            (IDC_WIN11_SETTINGS_BUTTON, "Win11 任务栏微调..."),
            (IDC_BROWSE_BUTTON, "浏览..."),
            (IDC_SPECIFY_EACH_ITEM_COLOR_CHECK, "分别为各项指定颜色"),
            (IDC_BACKGROUND_TRANSPARENT_CHECK, "背景透明"),
            (
                IDC_AUTO_ADAPT_LIGHT_THEME_CHECK,
                "自动适应 Windows 浅/深色主题",
            ),
            (IDC_AUTO_SET_BACK_COLOR_CHECK, "自动设置背景色"),
            (IDC_SPEED_SHORT_MODE_CHECK, "网速简洁模式"),
            (IDC_VALUE_RIGHT_ALIGN_CHECK, "数值右对齐"),
            (IDC_HORIZONTAL_ARRANGE_CHECK, "横向单行排列"),
            (IDC_SEPARATE_VALUE_UNIT_CHECK, "数值与单位空格"),
            (IDC_SHOW_TOOL_TIP_CHK, "鼠标悬停显示详细信息提示"),
            (IDC_HIDE_UNIT_CHECK, "隐藏网速单位"),
            (IDC_HIDE_PERCENTAGE_CHECK, "隐藏百分号"),
            (IDC_SHOW_STATUS_BAR_CHECK, "显示资源占用图"),
            (IDC_SHOW_DASHED_BOX, "显示虚线框"),
            (IDC_SHOW_NET_SPEED_FIGURE_CHECK, "网速占用图"),
            (IDC_USAGE_GRAPH_FOLLOW_SYSTEM_CHECK, "跟随系统色"),
            (IDC_TASKBAR_WND_ON_LEFT_CHECK, "任务栏窗口靠左显示"),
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
        let l = TaskbarDashLayout::compute(w, h, dpi);
        let drop_h = scale_dpi(190, dpi);

        // Card 1: Appearance & Colors
        place_ctrl(hwnd, IDC_FONT_NAME_EDIT1, l.font_edit);
        place_ctrl(hwnd, IDC_FONT_SIZE_EDIT1, l.size_edit);
        place_ctrl(hwnd, IDC_SET_FONT_BUTTON1, l.font_btn);
        place_ctrl(hwnd, IDC_SET_ORDER_BUTTON, l.order_btn);
        place_ctrl(hwnd, IDC_DISPLAY_TEXT_SETTING_BUTTON, l.disp_text_btn);
        place_ctrl(hwnd, IDC_SPECIFY_EACH_ITEM_COLOR_CHECK, l.specify_color_chk);
        place_ctrl(hwnd, IDC_BACKGROUND_TRANSPARENT_CHECK, l.transparent_chk);
        place_ctrl(hwnd, IDC_AUTO_ADAPT_LIGHT_THEME_CHECK, l.auto_adapt_chk);
        place_ctrl(hwnd, IDC_AUTO_SET_BACK_COLOR_CHECK, l.auto_bg_chk);
        place_ctrl(hwnd, IDC_AUTO_ADAPT_SETTINGS_BUTTON, l.adapt_btn);

        // Card 2: Display & Layout
        place_ctrl(hwnd, IDC_SPEED_SHORT_MODE_CHECK, l.short_mode_chk);
        place_ctrl(hwnd, IDC_VALUE_RIGHT_ALIGN_CHECK, l.right_align_chk);
        place_ctrl(hwnd, IDC_HORIZONTAL_ARRANGE_CHECK, l.horiz_chk);
        place_ctrl(hwnd, IDC_SEPARATE_VALUE_UNIT_CHECK, l.space_unit_chk);
        place_ctrl(hwnd, IDC_SHOW_TOOL_TIP_CHK, l.tooltip_chk);
        place_combo(hwnd, IDC_MEMORY_DISPLAY_COMBO, l.mem_combo, drop_h);
        place_combo(hwnd, IDC_DIGIT_NUMBER_COMBO, l.digits_combo, drop_h);
        place_ctrl(hwnd, IDC_ITEM_SPACE_EDIT, l.item_space_edit);
        place_ctrl(hwnd, IDC_VERTICAL_MARGIN_EDIT, l.vmargin_edit);

        // Card 3: Unit & Usage Graph
        place_combo(hwnd, IDC_UNIT_COMBO, l.unit_combo, drop_h);
        place_ctrl(hwnd, IDC_HIDE_UNIT_CHECK, l.hide_unit_chk);
        place_ctrl(hwnd, IDC_HIDE_PERCENTAGE_CHECK, l.hide_pct_chk);
        place_ctrl(hwnd, IDC_SHOW_STATUS_BAR_CHECK, l.status_bar_chk);
        place_ctrl(hwnd, IDC_SHOW_DASHED_BOX, l.dashed_box_chk);
        place_ctrl(hwnd, IDC_SHOW_NET_SPEED_FIGURE_CHECK, l.net_graph_chk);
        place_ctrl(hwnd, IDC_NET_SPEED_FIGURE_MAX_VALUE_EDIT, l.max_val_edit);
        place_combo(
            hwnd,
            IDC_NET_SPEED_FIGURE_MAX_VALUE_UNIT_COMBO,
            l.max_val_unit_combo,
            drop_h,
        );
        place_ctrl(
            hwnd,
            IDC_USAGE_GRAPH_FOLLOW_SYSTEM_CHECK,
            l.graph_follow_sys_chk,
        );

        // Card 4: Position & Interaction
        place_ctrl(hwnd, IDC_WIN11_SETTINGS_BUTTON, l.win11_btn);
        place_combo(
            hwnd,
            IDC_DISPLAY_TO_SHOW_TASKBAR_WND_COMBO,
            l.monitor_combo,
            drop_h,
        );
        place_ctrl(hwnd, IDC_TASKBAR_WND_ON_LEFT_CHECK, l.on_left_chk);
        place_combo(hwnd, IDC_DOUBLE_CLICK_COMBO, l.dblclk_combo, drop_h);
        place_ctrl(hwnd, IDC_EXE_PATH_EDIT, l.exe_edit);
        place_ctrl(hwnd, IDC_BROWSE_BUTTON, l.browse_btn);
    }

    fn paint_dashboard(hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let mut rc = RECT::default();
        // SAFETY: Standard BeginPaint / EndPaint cycle on the Taskbar Settings page.
        let dc = unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
            BeginPaint(hwnd, &mut ps)
        };
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        let dpi = get_window_dpi(hwnd);
        let layout = TaskbarDashLayout::compute(w, h, dpi);
        let snap = TAB_UI
            .try_with(|u| {
                u.try_borrow().ok().map(|st| TaskbarDashSnapshot {
                    text_color: st.text_color,
                    back_color: st.back_color,
                    graph_color: st.graph_color,
                    transparent_bg: st.transparent_bg,
                    unit_byte: st.unit_byte,
                    cm_graph_type: st.cm_graph_type,
                    active_preset: st.active_preset,
                    hovered: st.hovered,
                    preview_font: st.preview_font.clone(),
                })
            })
            .ok()
            .flatten()
            .unwrap_or(TaskbarDashSnapshot {
                text_color: 0x00FF_FFFF,
                back_color: 0x001E_1E1E,
                graph_color: 0x0032_55BE,
                transparent_bg: true,
                unit_byte: true,
                cm_graph_type: false,
                active_preset: Some(0),
                hovered: None,
                preview_font: "微软雅黑".to_owned(),
            });
        paint_taskbar_dashboard(dc, w, h, dpi, &layout, &snap);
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
pub use win::{save_controls, taskbar_tab_proc};
