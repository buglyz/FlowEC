//! Modeless native Win32 Fan Control window integrating all ECC features directly inside
//! TrafficMonitor without requiring a browser or local HTTP server.

pub mod charts;
pub mod controls;
pub mod layout;
pub mod theme;

#[cfg(windows)]
mod win {
    use std::cell::RefCell;
    use std::ffi::c_void;

    use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, HBRUSH, HDC, InvalidateRect,
        PAINTSTRUCT, SetBkColor, SetTextColor,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
    use windows::Win32::UI::WindowsAndMessaging::{
        CBN_SELCHANGE, CreateWindowExW, DefWindowProcW, DestroyWindow, EN_KILLFOCUS, GetClientRect,
        GetSystemMetrics, IDC_ARROW, LoadCursorW, MB_ICONQUESTION, MB_YESNO, MessageBoxW,
        PostMessageW, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_RESTORE, SW_SHOW,
        SetForegroundWindow, ShowWindow, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_COMMAND,
        WM_CTLCOLORBTN, WM_CTLCOLORSTATIC, WM_DESTROY, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_HSCROLL,
        WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SIZE, WNDCLASSW,
        WS_OVERLAPPEDWINDOW,
    };
    use windows::core::PCWSTR;

    use crate::config::autostart;
    use crate::ecc::EccClient;
    use crate::ecc::config::is_builtin_preset;
    use crate::ecc::types::{CONTROL_MODE_CURVE, CONTROL_MODE_TARGET, CURVE_POINTS, Point};
    use crate::ui::render::DoubleBuffer;
    use crate::win32::{current_module, get_window_dpi, load_app_icon, scale_dpi, to_wide};

    use super::charts::paint::{PaintContext, PaintFonts, paint_window};
    use super::charts::{
        clamp_dragged_point, curve_plot_rect, hit_test_curve_point, xy_to_temp_speed,
    };
    use super::controls::win::{
        FanControls, IDC_FAN_AUTOSTART, IDC_FAN_MANUAL_CHK, IDC_FAN_MODE_CURVE,
        IDC_FAN_MODE_TARGET, IDC_FAN_OEM, IDC_FAN_PRESET_ADD, IDC_FAN_PRESET_AUX,
        IDC_FAN_PRESET_CMB, IDC_FAN_PRESET_SAVE, IDC_FAN_PT_SPEED_BASE, IDC_FAN_PT_TEMP_BASE,
        IDC_FAN_RANGE_BASE, IDC_FAN_RESET_CURVE, IDC_FAN_STRATEGY_CMB, IDC_FAN_TARGET_APPLY,
        IDC_FAN_TARGET_HYST, IDC_FAN_TARGET_KP, IDC_FAN_TARGET_TEMP, IDC_FAN_THEME, is_checked,
        prompt_new_preset_name, set_enabled, set_text, slider_pos,
    };
    use super::layout::{FanLayout, RANGE_MINUTES};
    use super::theme::FanTheme;
    use super::theme::gdi::create_ui_font;

    const FAN_WND_CLASS: &str = "TrafficMonitorEccFanControlWnd";
    pub const WM_FAN_WND_CHANGED: u32 = WM_APP + 210;

    struct FanWndState {
        hwnd: HWND,
        controller_hwnd: HWND,
        client: EccClient,
        dpi: i32,
        client_w: i32,
        client_h: i32,
        theme: FanTheme,
        fonts: PaintFonts,
        window_brush: HBRUSH,
        card_brush: HBRUSH,
        layout: FanLayout,
        controls: FanControls,
        working_curve: Vec<Point>,
        dragging_point: Option<usize>,
        hovered_point: Option<usize>,
        history_hover_x: Option<i32>,
        history_minutes: i32,
        last_config_version: u64,
        status_message: String,
        syncing: bool,
    }

    impl FanWndState {
        fn destroy_gdi(&mut self) {
            // SAFETY: Deleting owned GDI fonts and brushes on window teardown.
            unsafe {
                let _ = DeleteObject(self.fonts.title);
                let _ = DeleteObject(self.fonts.metric);
                let _ = DeleteObject(self.fonts.body);
                let _ = DeleteObject(self.fonts.small);
                let _ = DeleteObject(self.window_brush);
                let _ = DeleteObject(self.card_brush);
            }
        }

        fn apply_theme(&mut self, theme_name: &str) {
            let next = FanTheme::from_name(theme_name);
            if next.is_dark == self.theme.is_dark {
                return;
            }
            self.theme = next;
            // SAFETY: Replacing cached theme brushes and toggling Win11 dark titlebar.
            unsafe {
                let _ = DeleteObject(self.window_brush);
                let _ = DeleteObject(self.card_brush);
                self.window_brush = CreateSolidBrush(COLORREF(self.theme.window_bg));
                self.card_brush = CreateSolidBrush(COLORREF(self.theme.card_bg));
                let dark = BOOL::from(self.theme.is_dark);
                let _ = DwmSetWindowAttribute(
                    self.hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    (&dark as *const BOOL).cast::<c_void>(),
                    std::mem::size_of::<BOOL>() as u32,
                );
            }
        }

        fn sync_all(&mut self, force: bool) {
            let state = self.client.panel_state(i64::from(self.history_minutes));
            if force || state.config_version != self.last_config_version {
                if self.dragging_point.is_none() {
                    self.working_curve = state.config.curve.clone();
                }
                if let Ok(m) = state.config.time_entry.trim().parse::<i32>() {
                    self.history_minutes = m.clamp(1, 480);
                }
                self.apply_theme(&state.config.theme);
                self.syncing = true;
                self.controls.sync_from_state(
                    &state,
                    &self.working_curve,
                    self.history_minutes,
                    autostart::is_auto_start_enabled(),
                );
                self.syncing = false;
                self.last_config_version = state.config_version;
            }
            self.invalidate();
        }

        fn invalidate(&self) {
            if !self.hwnd.0.is_null() {
                // SAFETY: Triggering repaint of modeless fan window.
                unsafe {
                    let _ = InvalidateRect(self.hwnd, None, false);
                }
            }
        }

        fn notify_controller(&self) {
            if !self.controller_hwnd.0.is_null() {
                // SAFETY: Posting asynchronous change notification to controller window.
                unsafe {
                    let _ = PostMessageW(
                        self.controller_hwnd,
                        WM_FAN_WND_CHANGED,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        }

        fn handle_command(&mut self, id: u16, notify: u16) {
            if self.syncing {
                return;
            }
            match id {
                IDC_FAN_THEME => {
                    let next = if self.theme.is_dark { "light" } else { "dark" };
                    match self.client.update_theme(next) {
                        Ok(_) => {
                            self.status_message = if next == "dark" {
                                "已切换深色主题".to_owned()
                            } else {
                                "已切换浅色主题".to_owned()
                            };
                        }
                        Err(e) => self.status_message = e,
                    }
                    self.sync_all(true);
                }
                IDC_FAN_OEM => {
                    let snap = self.client.ui_snapshot();
                    if snap.oem_released {
                        self.client.reclaim_from_oem();
                        self.status_message = "已恢复 ECC 接管风扇控制".to_owned();
                    } else {
                        self.client.release_to_oem();
                        self.status_message = "已释放控制权（EC 写回 0xFF 交还原厂）".to_owned();
                    }
                    self.sync_all(true);
                    self.notify_controller();
                }
                IDC_FAN_AUTOSTART => {
                    let want = is_checked(self.controls.chk_autostart);
                    match autostart::set_auto_start(want) {
                        Ok(()) => {
                            self.status_message = if want {
                                "已开启一体开机自启（高权限免 UAC，支持电池模式）".to_owned()
                            } else {
                                "已关闭一体开机自启".to_owned()
                            };
                        }
                        Err(e) => {
                            self.status_message = format!("修改自启失败: {e}");
                        }
                    }
                    self.sync_all(true);
                    self.notify_controller();
                }
                IDC_FAN_MODE_CURVE => {
                    match self.client.set_control_mode(CONTROL_MODE_CURVE) {
                        Ok(_) => self.status_message = "已切换至阶梯曲线模式".to_owned(),
                        Err(e) => self.status_message = e,
                    }
                    self.sync_all(true);
                    self.notify_controller();
                }
                IDC_FAN_MODE_TARGET => {
                    match self.client.set_control_mode(CONTROL_MODE_TARGET) {
                        Ok(_) => self.status_message = "已切换至目标温度模式".to_owned(),
                        Err(e) => self.status_message = e,
                    }
                    self.sync_all(true);
                    self.notify_controller();
                }
                IDC_FAN_MANUAL_CHK => {
                    let on = is_checked(self.controls.chk_manual);
                    let spd = slider_pos(self.controls.slider_manual).clamp(0, 100);
                    set_enabled(self.controls.slider_manual, on);
                    match self.client.set_manual(on, spd) {
                        Ok(_) => {
                            self.status_message = if on {
                                format!("手动锁定已开启：{spd}%")
                            } else {
                                "手动锁定已关闭".to_owned()
                            };
                        }
                        Err(e) => self.status_message = e,
                    }
                    self.sync_all(true);
                    self.notify_controller();
                }
                IDC_FAN_PRESET_CMB if notify == CBN_SELCHANGE as u16 => {
                    if let Some(key) = self.controls.selected_preset_key() {
                        match self.client.apply_preset(&key) {
                            Ok(cfg) => {
                                self.status_message =
                                    format!("已切换至挡位：{}", cfg.active_preset_label());
                            }
                            Err(e) => self.status_message = e,
                        }
                        self.sync_all(true);
                        self.notify_controller();
                    }
                }
                IDC_FAN_PRESET_SAVE => {
                    let key = self.client.ui_snapshot().active_preset_key;
                    match self.client.save_preset(&key) {
                        Ok(cfg) => {
                            self.status_message =
                                format!("当前曲线已保存至「{}」", cfg.active_preset_label());
                        }
                        Err(e) => self.status_message = e,
                    }
                    self.sync_all(true);
                    self.notify_controller();
                }
                IDC_FAN_TARGET_APPLY => self.commit_target_params(),
                IDC_FAN_TARGET_TEMP | IDC_FAN_TARGET_HYST | IDC_FAN_TARGET_KP
                    if notify == EN_KILLFOCUS as u16 =>
                {
                    self.commit_target_params();
                }
                IDC_FAN_STRATEGY_CMB if notify == CBN_SELCHANGE as u16 => {
                    if let Some(key) = self.controls.selected_strategy_key() {
                        match self.client.update_strategy(&key) {
                            Ok(_) => self.status_message = "温度合成策略已更新".to_owned(),
                            Err(e) => self.status_message = e,
                        }
                        self.sync_all(true);
                        self.notify_controller();
                    }
                }
                IDC_FAN_RESET_CURVE => {
                    match self.client.reset_to_balanced_curve() {
                        Ok(_) => self.status_message = "已恢复平衡参考曲线".to_owned(),
                        Err(e) => self.status_message = e,
                    }
                    self.sync_all(true);
                    self.notify_controller();
                }
                x if (IDC_FAN_RANGE_BASE..IDC_FAN_RANGE_BASE + 8).contains(&x) => {
                    let idx = (x - IDC_FAN_RANGE_BASE) as usize;
                    if let Some(&min) = RANGE_MINUTES.get(idx) {
                        self.history_minutes = min;
                        let _ = self.client.update_time_entry(min);
                        self.status_message = format!("时序回溯窗口已切换为 {min} 分钟");
                        self.sync_all(true);
                    }
                }
                x if ((IDC_FAN_PT_TEMP_BASE..IDC_FAN_PT_TEMP_BASE + CURVE_POINTS as u16)
                    .contains(&x)
                    || (IDC_FAN_PT_SPEED_BASE..IDC_FAN_PT_SPEED_BASE + CURVE_POINTS as u16)
                        .contains(&x))
                    && notify == EN_KILLFOCUS as u16 =>
                {
                    let edited = self.controls.read_curve_from_edits(&self.working_curve);
                    if edited != self.working_curve {
                        match self.client.update_curve(edited) {
                            Ok(cfg) => {
                                self.working_curve = cfg.curve;
                                self.status_message = "风扇曲线节点已保存".to_owned();
                            }
                            Err(e) => self.status_message = e,
                        }
                        self.sync_all(true);
                        self.notify_controller();
                    }
                }
                _ => {}
            }
        }

        fn commit_target_params(&mut self) {
            let state = self.client.panel_state(1);
            let (t, h, k) = self.controls.read_target_params(&state.config);
            if (t - state.config.target_temp).abs() < 0.01
                && (h - state.config.target_hysteresis).abs() < 0.01
                && (k - state.config.target_kp).abs() < 0.01
            {
                return;
            }
            match self.client.update_target_params(t, h, k) {
                Ok(_) => self.status_message = format!("目标温度参数已保存 ({t:.0}°C)"),
                Err(e) => self.status_message = e,
            }
            self.sync_all(true);
            self.notify_controller();
        }

        fn handle_slider(&mut self) {
            if self.syncing {
                return;
            }
            let spd = slider_pos(self.controls.slider_manual).clamp(0, 100);
            set_text(self.controls.lbl_manual_val, &format!("{spd}%"));
            if is_checked(self.controls.chk_manual) {
                if let Err(e) = self.client.set_manual(true, spd) {
                    self.status_message = e;
                } else {
                    self.status_message = format!("手动固定转速：{spd}%");
                }
                self.notify_controller();
                self.invalidate();
            }
        }

        fn handle_lbutton_down(&mut self, mx: i32, my: i32) {
            if let Some(idx) = hit_test_curve_point(
                self.layout.curve_canvas,
                self.dpi,
                &self.working_curve,
                mx,
                my,
            ) {
                self.dragging_point = Some(idx);
                self.hovered_point = Some(idx);
                // SAFETY: Capturing mouse during curve point drag.
                unsafe {
                    let _ = SetCapture(self.hwnd);
                }
                self.invalidate();
            }
        }

        fn handle_mouse_move(&mut self, mx: i32, my: i32) {
            if let Some(idx) = self.dragging_point {
                let plot = curve_plot_rect(self.layout.curve_canvas, self.dpi);
                let (raw_t, raw_s) = xy_to_temp_speed(plot, mx, my);
                let clamped = clamp_dragged_point(&self.working_curve, idx, raw_t, raw_s);
                if let Some(slot) = self.working_curve.get_mut(idx) {
                    *slot = clamped;
                }
                self.syncing = true;
                self.controls.force_curve_edits(&self.working_curve);
                self.syncing = false;
                self.status_message = format!(
                    "拖拽 P{}：{:.1}°C → {:.0}%（松开自动保存）",
                    idx + 1,
                    clamped[0],
                    clamped[1]
                );
                self.invalidate();
                return;
            }

            let new_hover = if self.layout.curve_canvas.contains(mx, my) {
                hit_test_curve_point(
                    self.layout.curve_canvas,
                    self.dpi,
                    &self.working_curve,
                    mx,
                    my,
                )
            } else {
                None
            };
            let new_hist_x = if self.layout.history_canvas.contains(mx, my) {
                Some(mx)
            } else {
                None
            };
            if new_hover != self.hovered_point || new_hist_x != self.history_hover_x {
                self.hovered_point = new_hover;
                self.history_hover_x = new_hist_x;
                self.invalidate();
            }
        }

        fn handle_lbutton_up(&mut self) {
            if self.dragging_point.take().is_some() {
                // SAFETY: Releasing mouse capture at drag end.
                let _ = unsafe { ReleaseCapture() };
                match self.client.update_curve(self.working_curve.clone()) {
                    Ok(cfg) => {
                        self.working_curve = cfg.curve;
                        self.status_message = "风扇曲线已保存并生效".to_owned();
                    }
                    Err(e) => self.status_message = e,
                }
                self.sync_all(true);
                self.notify_controller();
            }
        }
    }

    thread_local! {
        static FAN_WND: RefCell<Option<FanWndState>> = const { RefCell::new(None) };
    }

    pub struct FanControlWindow;

    impl FanControlWindow {
        pub fn open_or_focus(controller_hwnd: HWND, client: EccClient) {
            let existing = FAN_WND.with(|c| c.borrow().as_ref().map(|s| s.hwnd));
            if let Some(hwnd) = existing
                && !hwnd.0.is_null()
            {
                // SAFETY: Restoring and focusing already-open modeless window.
                unsafe {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(hwnd);
                }
                Self::refresh_if_open();
                return;
            }

            let hinst = current_module();
            let cls_w = to_wide(FAN_WND_CLASS);
            // SAFETY: Loading standard arrow cursor and registering window class.
            let wc = WNDCLASSW {
                lpfnWndProc: Some(fan_wnd_proc),
                hInstance: hinst.into(),
                hIcon: load_app_icon(),
                hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
                lpszClassName: PCWSTR(cls_w.as_ptr()),
                ..Default::default()
            };
            // SAFETY: Registering modeless fan window class (idempotent).
            unsafe {
                let _ = RegisterClassW(&wc);
            }

            let dpi = get_window_dpi(controller_hwnd);
            let win_w = scale_dpi(1140, dpi);
            let win_h = scale_dpi(740, dpi);
            // SAFETY: Querying primary monitor dimensions to center window.
            let (scr_w, scr_h) =
                unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
            let x = ((scr_w - win_w) / 2).max(20);
            let y = ((scr_h - win_h) / 2).max(20);
            let title_w = to_wide("TrafficMonitor-ECC 风扇控制");

            // SAFETY: Creating overlapped resizable desktop window.
            let Ok(hwnd) = (unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(cls_w.as_ptr()),
                    PCWSTR(title_w.as_ptr()),
                    WS_OVERLAPPEDWINDOW,
                    x,
                    y,
                    win_w,
                    win_h,
                    None,
                    None,
                    hinst,
                    None,
                )
            }) else {
                return;
            };

            let actual_dpi = get_window_dpi(hwnd);
            let mut rc = RECT::default();
            // SAFETY: Querying client rect of newly created window.
            let _ = unsafe { GetClientRect(hwnd, &mut rc) };
            let cw = rc.right - rc.left;
            let ch = rc.bottom - rc.top;

            let init_state = client.panel_state(5);
            let history_minutes = init_state
                .config
                .time_entry
                .trim()
                .parse::<i32>()
                .unwrap_or(5)
                .clamp(1, 480);
            let theme = FanTheme::from_name(&init_state.config.theme);

            let fonts = PaintFonts {
                title: create_ui_font(scale_dpi(17, actual_dpi), true),
                metric: create_ui_font(scale_dpi(26, actual_dpi), true),
                body: create_ui_font(scale_dpi(13, actual_dpi), false),
                small: create_ui_font(scale_dpi(12, actual_dpi), false),
            };
            // SAFETY: Creating cached GDI background brushes and setting dark titlebar attribute.
            let (window_brush, card_brush) = unsafe {
                let dark = BOOL::from(theme.is_dark);
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    (&dark as *const BOOL).cast::<c_void>(),
                    std::mem::size_of::<BOOL>() as u32,
                );
                (
                    CreateSolidBrush(COLORREF(theme.window_bg)),
                    CreateSolidBrush(COLORREF(theme.card_bg)),
                )
            };

            let layout = FanLayout::compute(cw, ch, actual_dpi);
            let controls = FanControls::create(hwnd, fonts.body, &layout);

            let mut st = FanWndState {
                hwnd,
                controller_hwnd,
                client,
                dpi: actual_dpi,
                client_w: cw,
                client_h: ch,
                theme,
                fonts,
                window_brush,
                card_brush,
                layout,
                controls,
                working_curve: init_state.config.curve.clone(),
                dragging_point: None,
                hovered_point: None,
                history_hover_x: None,
                history_minutes,
                last_config_version: 0,
                status_message: String::new(),
                syncing: false,
            };
            st.sync_all(true);

            FAN_WND.with(|c| *c.borrow_mut() = Some(st));
            // SAFETY: Showing and focusing newly created window.
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }
        }

        pub fn refresh_if_open() {
            let _ = FAN_WND.try_with(|c| {
                if let Ok(mut g) = c.try_borrow_mut()
                    && let Some(st) = g.as_mut()
                {
                    st.sync_all(false);
                }
            });
        }

        pub fn close_if_open() {
            let hwnd = FAN_WND.with(|c| c.borrow().as_ref().map(|s| s.hwnd));
            if let Some(h) = hwnd
                && !h.0.is_null()
            {
                // SAFETY: Destroying modeless fan control window on app shutdown.
                let _ = unsafe { DestroyWindow(h) };
            }
        }
    }

    fn handle_preset_add_modal() {
        let info = FAN_WND
            .try_with(|c| {
                c.try_borrow().ok().and_then(|g| {
                    g.as_ref().and_then(|st| {
                        if st.syncing {
                            None
                        } else {
                            Some((st.hwnd, st.fonts.body, st.dpi, st.client.clone()))
                        }
                    })
                })
            })
            .ok()
            .flatten();
        let Some((owner, font, dpi, client)) = info else {
            return;
        };
        if let Some(name) = prompt_new_preset_name(owner, font, dpi) {
            let msg = match client.add_preset(&name) {
                Ok(cfg) => format!("已新建自定义挡位：{}", cfg.active_preset_label()),
                Err(e) => e,
            };
            let _ = FAN_WND.try_with(|c| {
                if let Ok(mut g) = c.try_borrow_mut()
                    && let Some(st) = g.as_mut()
                {
                    st.status_message = msg;
                    st.sync_all(true);
                    st.notify_controller();
                }
            });
        }
    }

    fn handle_preset_aux_modal() {
        let info = FAN_WND
            .try_with(|c| {
                c.try_borrow().ok().and_then(|g| {
                    g.as_ref().and_then(|st| {
                        if st.syncing {
                            None
                        } else {
                            Some((st.hwnd, st.client.clone()))
                        }
                    })
                })
            })
            .ok()
            .flatten();
        let Some((owner, client)) = info else {
            return;
        };
        let snap = client.ui_snapshot();
        let key = snap.active_preset_key;
        let label = snap.active_preset_label;
        let is_builtin = is_builtin_preset(&key);
        let prompt = if is_builtin {
            format!("确认将内置挡位「{label}」恢复为出厂默认参数？")
        } else {
            format!("确认删除自定义挡位「{label}」？")
        };
        let p_w = to_wide(&prompt);
        let t_w = to_wide("风扇挡位确认");
        // SAFETY: Showing confirmation message box owned by fan window without holding RefCell borrow.
        let ans = unsafe {
            MessageBoxW(
                owner,
                PCWSTR(p_w.as_ptr()),
                PCWSTR(t_w.as_ptr()),
                MB_YESNO | MB_ICONQUESTION,
            )
        };
        if ans.0 == 6 {
            let res = if is_builtin {
                client.restore_preset(&key)
            } else {
                client.delete_preset(&key)
            };
            let msg = match res {
                Ok(_) => {
                    if is_builtin {
                        format!("已恢复「{label}」出厂参数")
                    } else {
                        format!("已删除挡位「{label}」")
                    }
                }
                Err(e) => e,
            };
            let _ = FAN_WND.try_with(|c| {
                if let Ok(mut g) = c.try_borrow_mut()
                    && let Some(st) = g.as_mut()
                {
                    st.status_message = msg;
                    st.sync_all(true);
                    st.notify_controller();
                }
            });
        }
    }

    unsafe extern "system" fn fan_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_ERASEBKGND => LRESULT(1),
            WM_GETMINMAXINFO => {
                let ptr = lparam.0 as *mut windows::Win32::UI::WindowsAndMessaging::MINMAXINFO;
                if !ptr.is_null() {
                    let dpi = get_window_dpi(hwnd);
                    // SAFETY: Updating system-provided MINMAXINFO minimum tracking size.
                    unsafe {
                        (*ptr).ptMinTrackSize.x = scale_dpi(940, dpi);
                        (*ptr).ptMinTrackSize.y = scale_dpi(660, dpi);
                    }
                }
                LRESULT(0)
            }
            WM_SIZE => {
                let cw = (lparam.0 & 0xFFFF) as i16 as i32;
                let ch = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let _ = FAN_WND.try_with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut()
                        && let Some(st) = g.as_mut()
                        && cw > 0
                        && ch > 0
                    {
                        st.client_w = cw;
                        st.client_h = ch;
                        st.layout = FanLayout::compute(cw, ch, st.dpi);
                        st.controls.reposition(&st.layout);
                        st.invalidate();
                    }
                });
                LRESULT(0)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                // SAFETY: Standard BeginPaint/EndPaint pair with DoubleBuffer off-screen blit.
                let dc = unsafe { BeginPaint(hwnd, &mut ps) };
                let _ = FAN_WND.try_with(|c| {
                    if let Ok(g) = c.try_borrow()
                        && let Some(st) = g.as_ref()
                        && let Some(buf) = DoubleBuffer::new(dc, st.client_w, st.client_h)
                    {
                        let state = st.client.panel_state(i64::from(st.history_minutes));
                        let ctx = PaintContext {
                            dc: buf.dc(),
                            client_w: st.client_w,
                            client_h: st.client_h,
                            dpi: st.dpi,
                            theme: st.theme,
                            fonts: &st.fonts,
                            layout: &st.layout,
                            state: &state,
                            working_curve: &st.working_curve,
                            dragging_point: st.dragging_point,
                            hovered_point: st.hovered_point,
                            history_hover_x: st.history_hover_x,
                            history_minutes: st.history_minutes,
                            status_message: &st.status_message,
                        };
                        paint_window(&ctx);
                    }
                });
                // SAFETY: Completing BeginPaint started above.
                let _ = unsafe { EndPaint(hwnd, &ps) };
                LRESULT(0)
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                let hdc = HDC(wparam.0 as *mut c_void);
                let ctrl = HWND(lparam.0 as *mut c_void);
                let mut ret = LRESULT(0);
                let _ = FAN_WND.try_with(|c| {
                    if let Ok(g) = c.try_borrow()
                        && let Some(st) = g.as_ref()
                    {
                        let bg = if st.controls.is_window_bg_label(ctrl) {
                            st.theme.window_bg
                        } else {
                            st.theme.card_bg
                        };
                        let brush = if st.controls.is_window_bg_label(ctrl) {
                            st.window_brush
                        } else {
                            st.card_brush
                        };
                        // SAFETY: Setting text and background colors on control DC.
                        unsafe {
                            SetTextColor(hdc, COLORREF(st.theme.text_primary));
                            SetBkColor(hdc, COLORREF(bg));
                        }
                        ret = LRESULT(brush.0 as isize);
                    }
                });
                if ret.0 != 0 {
                    return ret;
                }
                // SAFETY: Fallback to default proc if state unavailable.
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as u16;
                let notify = ((wparam.0 >> 16) & 0xFFFF) as u16;
                if id == IDC_FAN_PRESET_ADD {
                    handle_preset_add_modal();
                } else if id == IDC_FAN_PRESET_AUX {
                    handle_preset_aux_modal();
                } else {
                    let _ = FAN_WND.try_with(|c| {
                        if let Ok(mut g) = c.try_borrow_mut()
                            && let Some(st) = g.as_mut()
                        {
                            st.handle_command(id, notify);
                        }
                    });
                }
                LRESULT(0)
            }
            WM_HSCROLL => {
                let _ = FAN_WND.try_with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut()
                        && let Some(st) = g.as_mut()
                    {
                        st.handle_slider();
                    }
                });
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let mx = (lparam.0 & 0xFFFF) as i16 as i32;
                let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let _ = FAN_WND.try_with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut()
                        && let Some(st) = g.as_mut()
                    {
                        st.handle_lbutton_down(mx, my);
                    }
                });
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let mx = (lparam.0 & 0xFFFF) as i16 as i32;
                let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let _ = FAN_WND.try_with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut()
                        && let Some(st) = g.as_mut()
                    {
                        st.handle_mouse_move(mx, my);
                    }
                });
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let _ = FAN_WND.try_with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut()
                        && let Some(st) = g.as_mut()
                    {
                        st.handle_lbutton_up();
                    }
                });
                LRESULT(0)
            }
            WM_CLOSE => {
                // SAFETY: Closing window triggers WM_DESTROY to release GDI resources.
                let _ = unsafe { DestroyWindow(hwnd) };
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = FAN_WND.try_with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut()
                        && let Some(mut st) = g.take()
                    {
                        st.destroy_gdi();
                    }
                });
                LRESULT(0)
            }
            // SAFETY: Default Win32 window procedure.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }
}

#[cfg(windows)]
pub use win::{FanControlWindow, WM_FAN_WND_CHANGED};
