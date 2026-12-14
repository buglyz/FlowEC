//! Minimal native Win32 input controls (ComboBox & Edit) and modal preset-name dialog
//! for `FanControlWindow`. All buttons, switches, sliders, and chips are custom-rendered on
//! the anti-aliased DirectWrite canvas for crisp, uniform typography and theme consistency.

#[cfg(windows)]
pub mod win {
    use std::cell::RefCell;
    use std::ffi::c_void;

    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::HFONT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
    use windows::Win32::UI::WindowsAndMessaging::{
        BS_PUSHBUTTON, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL,
        CBS_DROPDOWNLIST, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        ES_AUTOHSCROLL, ES_CENTER, GetMessageW, GetWindowRect, GetWindowTextW, HMENU, MSG,
        MoveWindow, PostQuitMessage, RegisterClassW, SW_SHOW, SendMessageW, SetForegroundWindow,
        SetWindowTextW, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE,
        WM_COMMAND, WM_KEYDOWN, WM_SETFONT, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD,
        WS_EX_CLIENTEDGE, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
    };
    use windows::core::PCWSTR;

    use crate::ecc::types::{
        CONTROL_MODE_TARGET, CURVE_POINTS, FanPanelState, Point, builtin_strategies,
    };
    use crate::ui::fan_wnd::layout::{FanLayout, UiRect};
    use crate::win32::{current_module, scale_dpi, to_wide};

    pub const IDC_FAN_PRESET_CMB: u16 = 6009;
    pub const IDC_FAN_TARGET_TEMP: u16 = 6013;
    pub const IDC_FAN_TARGET_HYST: u16 = 6014;
    pub const IDC_FAN_TARGET_KP: u16 = 6015;
    pub const IDC_FAN_STRATEGY_CMB: u16 = 6017;
    pub const IDC_FAN_PT_TEMP_BASE: u16 = 6030;
    pub const IDC_FAN_PT_SPEED_BASE: u16 = 6040;

    const IDC_STATIC_LABEL: u16 = 6090;
    const SS_LEFT_U: u32 = 0x0000_0000;
    const SS_CENTERIMAGE_U: u32 = 0x0000_0200;

    pub struct FanControls {
        pub cmb_preset: HWND,
        pub edit_target_temp: HWND,
        pub edit_target_hyst: HWND,
        pub edit_target_kp: HWND,
        pub point_temp_edits: [HWND; CURVE_POINTS],
        pub point_speed_edits: [HWND; CURVE_POINTS],
        pub cmb_strategy: HWND,
        pub preset_keys: Vec<String>,
        pub strategy_keys: Vec<String>,
    }

    impl FanControls {
        pub fn create(parent: HWND, font: HFONT, layout: &FanLayout) -> Self {
            let cmb_preset = create_combo(parent, font, layout.cmb_preset, IDC_FAN_PRESET_CMB);
            let edit_target_temp =
                create_edit(parent, font, layout.edit_target_temp, IDC_FAN_TARGET_TEMP);
            let edit_target_hyst =
                create_edit(parent, font, layout.edit_target_hyst, IDC_FAN_TARGET_HYST);
            let edit_target_kp =
                create_edit(parent, font, layout.edit_target_kp, IDC_FAN_TARGET_KP);

            let mut point_temp_edits = [HWND::default(); CURVE_POINTS];
            let mut point_speed_edits = [HWND::default(); CURVE_POINTS];
            for i in 0..CURVE_POINTS {
                point_temp_edits[i] = create_edit(
                    parent,
                    font,
                    layout.point_temp_edits[i],
                    IDC_FAN_PT_TEMP_BASE + i as u16,
                );
                point_speed_edits[i] = create_edit(
                    parent,
                    font,
                    layout.point_speed_edits[i],
                    IDC_FAN_PT_SPEED_BASE + i as u16,
                );
            }

            let cmb_strategy =
                create_combo(parent, font, layout.cmb_strategy, IDC_FAN_STRATEGY_CMB);
            let mut strategy_keys = Vec::new();
            for st in builtin_strategies() {
                combo_add(cmb_strategy, &format!("{} — {}", st.label, st.desc));
                strategy_keys.push(st.key.to_owned());
            }

            Self {
                cmb_preset,
                edit_target_temp,
                edit_target_hyst,
                edit_target_kp,
                point_temp_edits,
                point_speed_edits,
                cmb_strategy,
                preset_keys: Vec::new(),
                strategy_keys,
            }
        }

        pub fn set_font(&self, font: HFONT) {
            let mut list = vec![
                self.cmb_preset,
                self.edit_target_temp,
                self.edit_target_hyst,
                self.edit_target_kp,
                self.cmb_strategy,
            ];
            list.extend_from_slice(&self.point_temp_edits);
            list.extend_from_slice(&self.point_speed_edits);
            for hwnd in list {
                apply_font(hwnd, font);
            }
        }

        pub fn reposition(&self, layout: &FanLayout) {
            move_combo(self.cmb_preset, layout.cmb_preset);
            move_ctrl(self.edit_target_temp, layout.edit_target_temp);
            move_ctrl(self.edit_target_hyst, layout.edit_target_hyst);
            move_ctrl(self.edit_target_kp, layout.edit_target_kp);
            for i in 0..CURVE_POINTS {
                move_ctrl(self.point_temp_edits[i], layout.point_temp_edits[i]);
                move_ctrl(self.point_speed_edits[i], layout.point_speed_edits[i]);
            }
            move_combo(self.cmb_strategy, layout.cmb_strategy);
        }

        pub fn sync_from_state(&mut self, state: &FanPanelState, working_curve: &[Point]) {
            let cfg = &state.config;
            let is_target = cfg.control_mode == CONTROL_MODE_TARGET;

            let ordered = cfg.ordered_presets();
            let new_keys: Vec<String> = ordered.iter().map(|(k, _)| k.clone()).collect();
            let modified = is_preset_modified(cfg, working_curve);
            let mut active_idx = 0usize;
            combo_clear(self.cmb_preset);
            for (i, (k, label)) in ordered.iter().enumerate() {
                let display = if k == &cfg.active_preset && modified {
                    format!("{label} (已修改)")
                } else {
                    label.clone()
                };
                combo_add(self.cmb_preset, &display);
                if k == &cfg.active_preset {
                    active_idx = i;
                }
            }
            self.preset_keys = new_keys;
            combo_set_sel(self.cmb_preset, active_idx);

            set_enabled(self.edit_target_temp, is_target);
            set_enabled(self.edit_target_hyst, is_target);
            set_enabled(self.edit_target_kp, is_target);
            set_text_if_unfocused(self.edit_target_temp, &format!("{:.0}", cfg.target_temp));
            set_text_if_unfocused(
                self.edit_target_hyst,
                &format!("{:.1}", cfg.target_hysteresis),
            );
            set_text_if_unfocused(self.edit_target_kp, &format!("{:.1}", cfg.target_kp));

            for i in 0..CURVE_POINTS {
                if let Some(&[t, s]) = working_curve.get(i) {
                    set_text_if_unfocused(self.point_temp_edits[i], &format!("{t:.0}"));
                    set_text_if_unfocused(self.point_speed_edits[i], &format!("{s:.0}"));
                }
            }

            if let Some(s_idx) = self.strategy_keys.iter().position(|k| k == &cfg.strategy) {
                combo_set_sel(self.cmb_strategy, s_idx);
            }
        }

        pub fn force_curve_edits(&self, curve: &[Point]) {
            for i in 0..CURVE_POINTS {
                if let Some(&[t, s]) = curve.get(i) {
                    set_text(self.point_temp_edits[i], &format!("{t:.0}"));
                    set_text(self.point_speed_edits[i], &format!("{s:.0}"));
                }
            }
        }

        pub fn selected_preset_key(&self) -> Option<String> {
            let idx = combo_get_sel(self.cmb_preset)?;
            self.preset_keys.get(idx).cloned()
        }

        pub fn selected_strategy_key(&self) -> Option<String> {
            let idx = combo_get_sel(self.cmb_strategy)?;
            self.strategy_keys.get(idx).cloned()
        }

        pub fn read_target_params(&self, fallback: &crate::ecc::config::EccConfig) -> (f64, f64, f64) {
            let temp = get_text(self.edit_target_temp)
                .trim()
                .parse::<f64>()
                .unwrap_or(fallback.target_temp)
                .clamp(45.0, 90.0);
            let hyst = get_text(self.edit_target_hyst)
                .trim()
                .parse::<f64>()
                .unwrap_or(fallback.target_hysteresis)
                .clamp(0.5, 10.0);
            let kp = get_text(self.edit_target_kp)
                .trim()
                .parse::<f64>()
                .unwrap_or(fallback.target_kp)
                .clamp(0.5, 20.0);
            (temp, hyst, kp)
        }

        pub fn read_curve_from_edits(&self, fallback: &[Point]) -> Vec<Point> {
            let mut out = Vec::with_capacity(CURVE_POINTS);
            for i in 0..CURVE_POINTS {
                let def = fallback.get(i).copied().unwrap_or([50.0, 40.0]);
                let t = get_text(self.point_temp_edits[i])
                    .trim()
                    .parse::<f64>()
                    .unwrap_or(def[0]);
                let s = get_text(self.point_speed_edits[i])
                    .trim()
                    .parse::<f64>()
                    .unwrap_or(def[1]);
                out.push([t, s]);
            }
            out
        }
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

    fn apply_font(hwnd: HWND, font: HFONT) {
        if !hwnd.0.is_null() {
            // SAFETY: Setting ClearType font on child control.
            unsafe {
                let _ = SendMessageW(hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
            }
        }
    }

    fn create_combo(parent: HWND, font: HFONT, rect: UiRect, id: u16) -> HWND {
        let cls = to_wide("COMBOBOX");
        // SAFETY: Creating standard Win32 dropdown list combobox.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR::null(),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | WS_VSCROLL
                    | WINDOW_STYLE(CBS_DROPDOWNLIST as u32),
                rect.left,
                rect.top,
                rect.width(),
                240,
                parent,
                HMENU(id as usize as *mut c_void),
                current_module(),
                None,
            )
        }
        .unwrap_or_default();
        apply_font(hwnd, font);
        hwnd
    }

    fn create_edit(parent: HWND, font: HFONT, rect: UiRect, id: u16) -> HWND {
        let cls = to_wide("EDIT");
        // SAFETY: Creating crisp flat-border single-line Win32 edit box.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR::null(),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | WS_BORDER
                    | WINDOW_STYLE((ES_AUTOHSCROLL | ES_CENTER) as u32),
                rect.left,
                rect.top,
                rect.width(),
                rect.height(),
                parent,
                HMENU(id as usize as *mut c_void),
                current_module(),
                None,
            )
        }
        .unwrap_or_default();
        apply_font(hwnd, font);
        hwnd
    }

    fn move_ctrl(hwnd: HWND, r: UiRect) {
        if !hwnd.0.is_null() {
            // SAFETY: Repositioning child control.
            let _ = unsafe { MoveWindow(hwnd, r.left, r.top, r.width(), r.height(), true) };
        }
    }

    fn move_combo(hwnd: HWND, r: UiRect) {
        if !hwnd.0.is_null() {
            // SAFETY: Repositioning combobox with dropdown height.
            let _ = unsafe { MoveWindow(hwnd, r.left, r.top, r.width(), 240, true) };
        }
    }

    pub fn set_text(hwnd: HWND, text: &str) {
        if hwnd.0.is_null() {
            return;
        }
        let w = to_wide(text);
        // SAFETY: Setting text on valid child HWND.
        let _ = unsafe { SetWindowTextW(hwnd, PCWSTR(w.as_ptr())) };
    }

    fn set_text_if_unfocused(hwnd: HWND, text: &str) {
        // SAFETY: Checking current focus to avoid clobbering active typing.
        if unsafe { GetFocus() } == hwnd {
            return;
        }
        set_text(hwnd, text);
    }

    pub fn get_text(hwnd: HWND) -> String {
        if hwnd.0.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 256];
        // SAFETY: Reading control text into fixed stack buffer.
        let len = unsafe { GetWindowTextW(hwnd, &mut buf) } as usize;
        String::from_utf16_lossy(&buf[..len.min(buf.len())])
    }

    fn set_enabled(hwnd: HWND, enabled: bool) {
        if !hwnd.0.is_null() {
            // SAFETY: Enabling/disabling child input control.
            let _ = unsafe { EnableWindow(hwnd, BOOL::from(enabled)) };
        }
    }

    fn combo_clear(hwnd: HWND) {
        // SAFETY: Clearing combobox entries.
        let _ = unsafe { SendMessageW(hwnd, CB_RESETCONTENT, WPARAM(0), LPARAM(0)) };
    }

    fn combo_add(hwnd: HWND, text: &str) {
        let w = to_wide(text);
        // SAFETY: Appending NUL-terminated UTF-16 string to combobox.
        let _ = unsafe { SendMessageW(hwnd, CB_ADDSTRING, WPARAM(0), LPARAM(w.as_ptr() as isize)) };
    }

    fn combo_set_sel(hwnd: HWND, idx: usize) {
        // SAFETY: Selecting combobox item by index.
        let _ = unsafe { SendMessageW(hwnd, CB_SETCURSEL, WPARAM(idx), LPARAM(0)) };
    }

    fn combo_get_sel(hwnd: HWND) -> Option<usize> {
        // SAFETY: Querying selected combobox index.
        let idx = unsafe { SendMessageW(hwnd, CB_GETCURSEL, WPARAM(0), LPARAM(0)) }.0;
        if idx >= 0 { Some(idx as usize) } else { None }
    }

    // ---- Modal input dialog for creating a custom fan preset ----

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

    pub fn prompt_new_preset_name(owner: HWND, font: HFONT, dpi: i32) -> Option<String> {
        let s = |px: i32| scale_dpi(px, dpi);
        let cls_w = to_wide(PROMPT_CLASS);
        let hinst = current_module();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(prompt_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(cls_w.as_ptr()),
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(
                (windows::Win32::Graphics::Gdi::COLOR_BTNFACE.0 + 1) as *mut c_void,
            ),
            ..Default::default()
        };
        // SAFETY: Registering modal prompt window class.
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        let w = s(340);
        let h = s(152);
        let mut owner_rc = RECT::default();
        // SAFETY: Querying owner rect to center prompt.
        let _ = unsafe { GetWindowRect(owner, &mut owner_rc) };
        let x = owner_rc.left + ((owner_rc.right - owner_rc.left) - w) / 2;
        let y = owner_rc.top + ((owner_rc.bottom - owner_rc.top) - h) / 2;

        let title_w = to_wide("新建自定义挡位");
        // SAFETY: Creating centered modal popup window.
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

        let _ = create_prompt_label(
            dlg,
            font,
            "请输入新挡位名称（将保存当前曲线与策略）：",
            UiRect::from_xywh(s(16), s(14), w - s(40), s(20)),
        );
        let edit = create_prompt_edit(
            dlg,
            font,
            UiRect::from_xywh(s(16), s(40), w - s(40), s(26)),
        );
        let _ = create_prompt_btn(
            dlg,
            font,
            "确定",
            UiRect::from_xywh(w - s(172), s(78), s(70), s(28)),
            ID_PROMPT_OK,
        );
        let _ = create_prompt_btn(
            dlg,
            font,
            "取消",
            UiRect::from_xywh(w - s(94), s(78), s(70), s(28)),
            ID_PROMPT_CANCEL,
        );

        PROMPT.with(|c| {
            *c.borrow_mut() = Some(PromptState {
                edit,
                result: None,
                done: false,
            });
        });

        // SAFETY: Running nested modal message loop while disabling owner.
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

    fn create_prompt_label(parent: HWND, font: HFONT, text: &str, rect: UiRect) -> HWND {
        let cls = to_wide("STATIC");
        let txt = to_wide(text);
        // SAFETY: Creating static prompt label.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(txt.as_ptr()),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(SS_LEFT_U | SS_CENTERIMAGE_U),
                rect.left,
                rect.top,
                rect.width(),
                rect.height(),
                parent,
                HMENU(IDC_STATIC_LABEL as usize as *mut c_void),
                current_module(),
                None,
            )
        }
        .unwrap_or_default();
        apply_font(hwnd, font);
        hwnd
    }

    fn create_prompt_edit(parent: HWND, font: HFONT, rect: UiRect) -> HWND {
        let cls = to_wide("EDIT");
        // SAFETY: Creating prompt text input control.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                PCWSTR(cls.as_ptr()),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                rect.left,
                rect.top,
                rect.width(),
                rect.height(),
                parent,
                HMENU(ID_PROMPT_EDIT as usize as *mut c_void),
                current_module(),
                None,
            )
        }
        .unwrap_or_default();
        apply_font(hwnd, font);
        hwnd
    }

    fn create_prompt_btn(parent: HWND, font: HFONT, text: &str, rect: UiRect, id: u16) -> HWND {
        let cls = to_wide("BUTTON");
        let txt = to_wide(text);
        // SAFETY: Creating modal dialog button.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(txt.as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                rect.left,
                rect.top,
                rect.width(),
                rect.height(),
                parent,
                HMENU(id as usize as *mut c_void),
                current_module(),
                None,
            )
        }
        .unwrap_or_default();
        apply_font(hwnd, font);
        hwnd
    }

    unsafe extern "system" fn prompt_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as u16;
                if id == ID_PROMPT_OK {
                    let _ = PROMPT.try_with(|c| {
                        if let Ok(mut g) = c.try_borrow_mut()
                            && let Some(p) = g.as_mut()
                        {
                            let txt = get_text(p.edit).trim().to_owned();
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
}
