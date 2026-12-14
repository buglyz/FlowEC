//! Native Win32 child controls and modal preset-name input dialog for `FanControlWindow`.

#[cfg(windows)]
pub mod win {
    use std::cell::RefCell;
    use std::ffi::c_void;

    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::HFONT;
    use windows::Win32::UI::Controls::{
        ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, TBM_SETPOS, TBM_SETRANGE,
        TBS_AUTOTICKS, TBS_HORZ,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
    use windows::Win32::UI::WindowsAndMessaging::{
        BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_PUSHBUTTON, CB_ADDSTRING, CB_GETCURSEL,
        CB_RESETCONTENT, CB_SETCURSEL, CBS_DROPDOWNLIST, CreateWindowExW, DefWindowProcW,
        DestroyWindow, DispatchMessageW, ES_AUTOHSCROLL, ES_CENTER, GetMessageW, GetWindowRect,
        GetWindowTextW, HMENU, MSG, MoveWindow, PostQuitMessage, RegisterClassW, SW_SHOW,
        SendMessageW, SetWindowTextW, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE,
        WM_CLOSE, WM_COMMAND, WM_SETFONT, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD,
        WS_EX_CLIENTEDGE, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
    };
    use windows::core::PCWSTR;

    use crate::ecc::config::is_builtin_preset;
    use crate::ecc::types::{
        CONTROL_MODE_TARGET, CURVE_POINTS, FanPanelState, Point, builtin_strategies,
    };
    use crate::ui::fan_wnd::layout::{FanLayout, RANGE_MINUTES, UiRect};
    use crate::win32::{current_module, scale_dpi, to_wide};

    pub const IDC_FAN_THEME: u16 = 6001;
    pub const IDC_FAN_OEM: u16 = 6002;
    pub const IDC_FAN_AUTOSTART: u16 = 6003;
    pub const IDC_FAN_MODE_CURVE: u16 = 6004;
    pub const IDC_FAN_MODE_TARGET: u16 = 6005;
    pub const IDC_FAN_MANUAL_CHK: u16 = 6006;
    pub const IDC_FAN_MANUAL_SLIDER: u16 = 6007;
    pub const IDC_FAN_MANUAL_VAL: u16 = 6008;
    pub const IDC_FAN_PRESET_CMB: u16 = 6009;
    pub const IDC_FAN_PRESET_SAVE: u16 = 6010;
    pub const IDC_FAN_PRESET_ADD: u16 = 6011;
    pub const IDC_FAN_PRESET_AUX: u16 = 6012;
    pub const IDC_FAN_TARGET_TEMP: u16 = 6013;
    pub const IDC_FAN_TARGET_HYST: u16 = 6014;
    pub const IDC_FAN_TARGET_KP: u16 = 6015;
    pub const IDC_FAN_TARGET_APPLY: u16 = 6016;
    pub const IDC_FAN_STRATEGY_CMB: u16 = 6017;
    pub const IDC_FAN_RESET_CURVE: u16 = 6018;
    pub const IDC_FAN_RANGE_BASE: u16 = 6020;
    pub const IDC_FAN_PT_TEMP_BASE: u16 = 6030;
    pub const IDC_FAN_PT_SPEED_BASE: u16 = 6040;

    pub const IDC_STATIC_LABEL: u16 = 6090;

    const TBM_GETPOS: u32 = 0x0400; // WM_USER
    const SS_LEFT_U: u32 = 0x0000_0000;
    const SS_RIGHT_U: u32 = 0x0000_0002;
    const SS_CENTERIMAGE_U: u32 = 0x0000_0200;

    pub struct FanControls {
        pub btn_theme: HWND,
        pub btn_oem: HWND,
        pub chk_autostart: HWND,

        pub btn_mode_curve: HWND,
        pub btn_mode_target: HWND,
        pub chk_manual: HWND,
        pub slider_manual: HWND,
        pub lbl_manual_val: HWND,

        pub lbl_preset: HWND,
        pub cmb_preset: HWND,
        pub btn_preset_save: HWND,
        pub btn_preset_add: HWND,
        pub btn_preset_aux: HWND,

        pub lbl_target_temp: HWND,
        pub edit_target_temp: HWND,
        pub lbl_target_hyst: HWND,
        pub edit_target_hyst: HWND,
        pub lbl_target_kp: HWND,
        pub edit_target_kp: HWND,
        pub btn_target_apply: HWND,

        pub point_temp_edits: [HWND; CURVE_POINTS],
        pub point_speed_edits: [HWND; CURVE_POINTS],

        pub lbl_strategy: HWND,
        pub cmb_strategy: HWND,
        pub btn_reset_curve: HWND,

        pub lbl_range_title: HWND,
        pub range_buttons: [HWND; 8],

        pub preset_keys: Vec<String>,
        pub strategy_keys: Vec<String>,
    }

    impl FanControls {
        pub fn create(parent: HWND, font: HFONT, layout: &FanLayout) -> Self {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_BAR_CLASSES,
            };
            // SAFETY: Ensuring Trackbar common control class is initialized.
            unsafe {
                let _ = InitCommonControlsEx(&icc);
            }

            let btn_theme = create_btn(parent, font, "深色主题", layout.btn_theme, IDC_FAN_THEME);
            let btn_oem = create_btn(parent, font, "释放交还原厂", layout.btn_oem, IDC_FAN_OEM);
            let chk_autostart = create_chk(
                parent,
                font,
                "一体开机自启",
                layout.chk_autostart,
                IDC_FAN_AUTOSTART,
            );

            let btn_mode_curve = create_btn(
                parent,
                font,
                "阶梯曲线",
                layout.btn_mode_curve,
                IDC_FAN_MODE_CURVE,
            );
            let btn_mode_target = create_btn(
                parent,
                font,
                "目标温度",
                layout.btn_mode_target,
                IDC_FAN_MODE_TARGET,
            );
            let chk_manual = create_chk(
                parent,
                font,
                "手动锁定",
                layout.chk_manual,
                IDC_FAN_MANUAL_CHK,
            );
            let slider_manual = create_slider(parent, layout.slider_manual, IDC_FAN_MANUAL_SLIDER);
            let lbl_manual_val = create_label(
                parent,
                font,
                "60%",
                layout.lbl_manual_val,
                SS_RIGHT_U | SS_CENTERIMAGE_U,
                IDC_FAN_MANUAL_VAL,
            );

            let lbl_preset = create_label(
                parent,
                font,
                "挡位:",
                layout.lbl_preset,
                SS_LEFT_U | SS_CENTERIMAGE_U,
                IDC_STATIC_LABEL,
            );
            let cmb_preset = create_combo(parent, font, layout.cmb_preset, IDC_FAN_PRESET_CMB);
            let btn_preset_save = create_btn(
                parent,
                font,
                "保存",
                layout.btn_preset_save,
                IDC_FAN_PRESET_SAVE,
            );
            let btn_preset_add = create_btn(
                parent,
                font,
                "+ 新建",
                layout.btn_preset_add,
                IDC_FAN_PRESET_ADD,
            );
            let btn_preset_aux = create_btn(
                parent,
                font,
                "恢复默认",
                layout.btn_preset_aux,
                IDC_FAN_PRESET_AUX,
            );

            let lbl_target_temp = create_label(
                parent,
                font,
                "目标°C:",
                layout.lbl_target_temp,
                SS_LEFT_U | SS_CENTERIMAGE_U,
                IDC_STATIC_LABEL,
            );
            let edit_target_temp =
                create_edit(parent, font, layout.edit_target_temp, IDC_FAN_TARGET_TEMP);
            let lbl_target_hyst = create_label(
                parent,
                font,
                "死区°C:",
                layout.lbl_target_hyst,
                SS_LEFT_U | SS_CENTERIMAGE_U,
                IDC_STATIC_LABEL,
            );
            let edit_target_hyst =
                create_edit(parent, font, layout.edit_target_hyst, IDC_FAN_TARGET_HYST);
            let lbl_target_kp = create_label(
                parent,
                font,
                "KP:",
                layout.lbl_target_kp,
                SS_LEFT_U | SS_CENTERIMAGE_U,
                IDC_STATIC_LABEL,
            );
            let edit_target_kp =
                create_edit(parent, font, layout.edit_target_kp, IDC_FAN_TARGET_KP);
            let btn_target_apply = create_btn(
                parent,
                font,
                "应用参数",
                layout.btn_target_apply,
                IDC_FAN_TARGET_APPLY,
            );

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

            let lbl_strategy = create_label(
                parent,
                font,
                "合成策略:",
                layout.lbl_strategy,
                SS_LEFT_U | SS_CENTERIMAGE_U,
                IDC_STATIC_LABEL,
            );
            let cmb_strategy =
                create_combo(parent, font, layout.cmb_strategy, IDC_FAN_STRATEGY_CMB);
            let btn_reset_curve = create_btn(
                parent,
                font,
                "平衡曲线",
                layout.btn_reset_curve,
                IDC_FAN_RESET_CURVE,
            );

            let mut strategy_keys = Vec::new();
            for st in builtin_strategies() {
                combo_add(cmb_strategy, &st.label);
                strategy_keys.push(st.key);
            }

            let lbl_range_title = create_label(
                parent,
                font,
                "温度与风扇时序:",
                layout.range_title,
                SS_LEFT_U | SS_CENTERIMAGE_U,
                IDC_STATIC_LABEL,
            );
            let mut range_buttons = [HWND::default(); 8];
            for (i, &min) in RANGE_MINUTES.iter().enumerate() {
                range_buttons[i] = create_btn(
                    parent,
                    font,
                    &format!("{min}分"),
                    layout.range_buttons[i],
                    IDC_FAN_RANGE_BASE + i as u16,
                );
            }

            Self {
                btn_theme,
                btn_oem,
                chk_autostart,
                btn_mode_curve,
                btn_mode_target,
                chk_manual,
                slider_manual,
                lbl_manual_val,
                lbl_preset,
                cmb_preset,
                btn_preset_save,
                btn_preset_add,
                btn_preset_aux,
                lbl_target_temp,
                edit_target_temp,
                lbl_target_hyst,
                edit_target_hyst,
                lbl_target_kp,
                edit_target_kp,
                btn_target_apply,
                point_temp_edits,
                point_speed_edits,
                lbl_strategy,
                cmb_strategy,
                btn_reset_curve,
                lbl_range_title,
                range_buttons,
                preset_keys: Vec::new(),
                strategy_keys,
            }
        }

        pub fn reposition(&self, layout: &FanLayout) {
            move_ctrl(self.btn_theme, layout.btn_theme);
            move_ctrl(self.btn_oem, layout.btn_oem);
            move_ctrl(self.chk_autostart, layout.chk_autostart);

            move_ctrl(self.btn_mode_curve, layout.btn_mode_curve);
            move_ctrl(self.btn_mode_target, layout.btn_mode_target);
            move_ctrl(self.chk_manual, layout.chk_manual);
            move_ctrl(self.slider_manual, layout.slider_manual);
            move_ctrl(self.lbl_manual_val, layout.lbl_manual_val);

            move_ctrl(self.lbl_preset, layout.lbl_preset);
            move_ctrl(self.cmb_preset, layout.cmb_preset);
            move_ctrl(self.btn_preset_save, layout.btn_preset_save);
            move_ctrl(self.btn_preset_add, layout.btn_preset_add);
            move_ctrl(self.btn_preset_aux, layout.btn_preset_aux);

            move_ctrl(self.lbl_target_temp, layout.lbl_target_temp);
            move_ctrl(self.edit_target_temp, layout.edit_target_temp);
            move_ctrl(self.lbl_target_hyst, layout.lbl_target_hyst);
            move_ctrl(self.edit_target_hyst, layout.edit_target_hyst);
            move_ctrl(self.lbl_target_kp, layout.lbl_target_kp);
            move_ctrl(self.edit_target_kp, layout.edit_target_kp);
            move_ctrl(self.btn_target_apply, layout.btn_target_apply);

            for i in 0..CURVE_POINTS {
                move_ctrl(self.point_temp_edits[i], layout.point_temp_edits[i]);
                move_ctrl(self.point_speed_edits[i], layout.point_speed_edits[i]);
            }

            move_ctrl(self.lbl_strategy, layout.lbl_strategy);
            move_ctrl(self.cmb_strategy, layout.cmb_strategy);
            move_ctrl(self.btn_reset_curve, layout.btn_reset_curve);

            move_ctrl(self.lbl_range_title, layout.range_title);
            for i in 0..8 {
                move_ctrl(self.range_buttons[i], layout.range_buttons[i]);
            }
        }

        pub fn sync_from_state(
            &mut self,
            state: &FanPanelState,
            working_curve: &[Point],
            history_minutes: i32,
            autostart_on: bool,
        ) {
            let cfg = &state.config;
            let is_dark = cfg.theme == "dark";
            set_text(
                self.btn_theme,
                if is_dark {
                    "浅色主题"
                } else {
                    "深色主题"
                },
            );
            set_text(
                self.btn_oem,
                if state.oem_released {
                    "恢复 ECC 接管"
                } else {
                    "释放交还原厂"
                },
            );
            set_checked(self.chk_autostart, autostart_on);

            let is_target = cfg.control_mode == CONTROL_MODE_TARGET;
            set_text(
                self.btn_mode_curve,
                if !is_target && !cfg.manual_enabled && !state.oem_released {
                    "● 阶梯曲线"
                } else {
                    "阶梯曲线"
                },
            );
            set_text(
                self.btn_mode_target,
                if is_target && !cfg.manual_enabled && !state.oem_released {
                    "● 目标温度"
                } else {
                    "目标温度"
                },
            );

            set_checked(self.chk_manual, cfg.manual_enabled);
            set_enabled(self.slider_manual, cfg.manual_enabled);
            set_slider_pos(self.slider_manual, cfg.manual_speed);
            set_text(self.lbl_manual_val, &format!("{}%", cfg.manual_speed));

            // Rebuild preset list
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
            set_text(
                self.btn_preset_aux,
                if is_builtin_preset(&cfg.active_preset) {
                    "恢复默认"
                } else {
                    "删除挡位"
                },
            );

            // Target params
            set_enabled(self.edit_target_temp, is_target);
            set_enabled(self.edit_target_hyst, is_target);
            set_enabled(self.edit_target_kp, is_target);
            set_enabled(self.btn_target_apply, is_target);
            set_edit_if_unfocused(self.edit_target_temp, &fmt_num(cfg.target_temp));
            set_edit_if_unfocused(self.edit_target_hyst, &fmt_num(cfg.target_hysteresis));
            set_edit_if_unfocused(self.edit_target_kp, &fmt_num(cfg.target_kp));

            self.sync_curve_edits(working_curve);

            if let Some(idx) = self.strategy_keys.iter().position(|k| k == &cfg.strategy) {
                combo_set_sel(self.cmb_strategy, idx);
            }

            for (i, &m) in RANGE_MINUTES.iter().enumerate() {
                let lbl = if m == history_minutes {
                    format!("[{m}分]")
                } else {
                    format!("{m}分")
                };
                set_text(self.range_buttons[i], &lbl);
            }
        }

        pub fn sync_curve_edits(&self, curve: &[Point]) {
            for (i, &[t, s]) in curve.iter().enumerate().take(CURVE_POINTS) {
                set_edit_if_unfocused(self.point_temp_edits[i], &fmt_num(t));
                set_edit_if_unfocused(self.point_speed_edits[i], &fmt_num(s));
            }
        }

        pub fn force_curve_edits(&self, curve: &[Point]) {
            for (i, &[t, s]) in curve.iter().enumerate().take(CURVE_POINTS) {
                set_text(self.point_temp_edits[i], &fmt_num(t));
                set_text(self.point_speed_edits[i], &fmt_num(s));
            }
        }

        pub fn read_curve_from_edits(&self, fallback: &[Point]) -> Vec<Point> {
            let mut out = Vec::with_capacity(CURVE_POINTS);
            for i in 0..CURVE_POINTS {
                let def = fallback.get(i).copied().unwrap_or([50.0, 50.0]);
                let t = get_text(self.point_temp_edits[i])
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .unwrap_or(def[0]);
                let s = get_text(self.point_speed_edits[i])
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .unwrap_or(def[1]);
                out.push([t, s]);
            }
            out
        }

        pub fn read_target_params(&self, cfg: &crate::ecc::config::EccConfig) -> (f64, f64, f64) {
            let t = get_text(self.edit_target_temp)
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .unwrap_or(cfg.target_temp);
            let h = get_text(self.edit_target_hyst)
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .unwrap_or(cfg.target_hysteresis);
            let k = get_text(self.edit_target_kp)
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .unwrap_or(cfg.target_kp);
            (t, h, k)
        }

        pub fn selected_preset_key(&self) -> Option<String> {
            let idx = combo_get_sel(self.cmb_preset)?;
            self.preset_keys.get(idx).cloned()
        }

        pub fn selected_strategy_key(&self) -> Option<String> {
            let idx = combo_get_sel(self.cmb_strategy)?;
            self.strategy_keys.get(idx).cloned()
        }

        pub fn is_window_bg_label(&self, hwnd: HWND) -> bool {
            hwnd == self.chk_autostart
        }
    }

    fn is_preset_modified(cfg: &crate::ecc::config::EccConfig, curve: &[Point]) -> bool {
        let Some(slot) = cfg.presets.get(&cfg.active_preset) else {
            return false;
        };
        if slot.strategy != cfg.strategy || slot.curve.len() != curve.len() {
            return true;
        }
        slot.curve
            .iter()
            .zip(curve.iter())
            .any(|(a, b)| (a[0] - b[0]).abs() > 0.05 || (a[1] - b[1]).abs() > 0.05)
    }

    fn fmt_num(v: f64) -> String {
        if (v - v.round()).abs() < 0.05 {
            format!("{:.0}", v.round())
        } else {
            format!("{v:.1}")
        }
    }

    fn create_btn(parent: HWND, font: HFONT, text: &str, rc: UiRect, id: u16) -> HWND {
        let cls = to_wide("BUTTON");
        let txt = to_wide(text);
        let style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32);
        let hwnd = create_child(parent, &cls, &txt, WINDOW_EX_STYLE(0), style, rc, id);
        set_font(hwnd, font);
        hwnd
    }

    fn create_chk(parent: HWND, font: HFONT, text: &str, rc: UiRect, id: u16) -> HWND {
        let cls = to_wide("BUTTON");
        let txt = to_wide(text);
        let style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32);
        let hwnd = create_child(parent, &cls, &txt, WINDOW_EX_STYLE(0), style, rc, id);
        set_font(hwnd, font);
        hwnd
    }

    fn create_label(
        parent: HWND,
        font: HFONT,
        text: &str,
        rc: UiRect,
        align: u32,
        id: u16,
    ) -> HWND {
        let cls = to_wide("STATIC");
        let txt = to_wide(text);
        let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(align);
        let hwnd = create_child(parent, &cls, &txt, WINDOW_EX_STYLE(0), style, rc, id);
        set_font(hwnd, font);
        hwnd
    }

    fn create_edit(parent: HWND, font: HFONT, rc: UiRect, id: u16) -> HWND {
        let cls = to_wide("EDIT");
        let txt = to_wide("");
        let style = WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | WS_BORDER
            | WINDOW_STYLE((ES_AUTOHSCROLL | ES_CENTER) as u32);
        let hwnd = create_child(parent, &cls, &txt, WS_EX_CLIENTEDGE, style, rc, id);
        set_font(hwnd, font);
        hwnd
    }

    fn create_combo(parent: HWND, font: HFONT, rc: UiRect, id: u16) -> HWND {
        let cls = to_wide("COMBOBOX");
        let txt = to_wide("");
        let style =
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE(CBS_DROPDOWNLIST as u32);
        let hwnd = create_child(parent, &cls, &txt, WINDOW_EX_STYLE(0), style, rc, id);
        set_font(hwnd, font);
        hwnd
    }

    fn create_slider(parent: HWND, rc: UiRect, id: u16) -> HWND {
        let cls = to_wide("msctls_trackbar32");
        let txt = to_wide("");
        let style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(TBS_HORZ | TBS_AUTOTICKS);
        let hwnd = create_child(parent, &cls, &txt, WINDOW_EX_STYLE(0), style, rc, id);
        // SAFETY: Configuring trackbar range 0..=100.
        unsafe {
            let range = (100usize << 16) as isize;
            let _ = SendMessageW(hwnd, TBM_SETRANGE, WPARAM(1), LPARAM(range));
        }
        hwnd
    }

    fn create_child(
        parent: HWND,
        cls: &[u16],
        txt: &[u16],
        ex: WINDOW_EX_STYLE,
        style: WINDOW_STYLE,
        rc: UiRect,
        id: u16,
    ) -> HWND {
        // SAFETY: Creating standard Win32 child control owned by `parent`.
        unsafe {
            CreateWindowExW(
                ex,
                PCWSTR(cls.as_ptr()),
                PCWSTR(txt.as_ptr()),
                style,
                rc.left,
                rc.top,
                rc.width().max(10),
                rc.height().max(10),
                parent,
                HMENU(id as usize as *mut c_void),
                current_module(),
                None,
            )
            .unwrap_or_default()
        }
    }

    pub fn set_font(hwnd: HWND, font: HFONT) {
        if hwnd.0.is_null() {
            return;
        }
        // SAFETY: Assigning UI font to Win32 child control.
        unsafe {
            let _ = SendMessageW(hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
        }
    }

    fn move_ctrl(hwnd: HWND, rc: UiRect) {
        if hwnd.0.is_null() {
            return;
        }
        // SAFETY: Repositioning valid child HWND.
        unsafe {
            let _ = MoveWindow(
                hwnd,
                rc.left,
                rc.top,
                rc.width().max(10),
                rc.height().max(10),
                true,
            );
        }
    }

    pub fn set_text(hwnd: HWND, text: &str) {
        if hwnd.0.is_null() {
            return;
        }
        let w = to_wide(text);
        // SAFETY: Setting window text on valid HWND.
        unsafe {
            let _ = SetWindowTextW(hwnd, PCWSTR(w.as_ptr()));
        }
    }

    fn set_edit_if_unfocused(hwnd: HWND, text: &str) {
        // SAFETY: Comparing focus handle to avoid interrupting active user typing.
        if unsafe { GetFocus() } == hwnd {
            return;
        }
        if get_text(hwnd) != text {
            set_text(hwnd, text);
        }
    }

    pub fn get_text(hwnd: HWND) -> String {
        if hwnd.0.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 256];
        // SAFETY: Reading window text into stack UTF-16 buffer.
        let len = unsafe { GetWindowTextW(hwnd, &mut buf) } as usize;
        String::from_utf16_lossy(&buf[..len])
    }

    pub fn is_checked(hwnd: HWND) -> bool {
        // SAFETY: Querying checkbox state via BM_GETCHECK.
        unsafe { SendMessageW(hwnd, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1 }
    }

    pub fn set_checked(hwnd: HWND, checked: bool) {
        // SAFETY: Setting checkbox state via BM_SETCHECK.
        unsafe {
            let _ = SendMessageW(hwnd, BM_SETCHECK, WPARAM(usize::from(checked)), LPARAM(0));
        }
    }

    pub fn set_enabled(hwnd: HWND, enabled: bool) {
        if hwnd.0.is_null() {
            return;
        }
        // SAFETY: Enabling/disabling valid child control.
        unsafe {
            let _ = EnableWindow(hwnd, BOOL::from(enabled));
        }
    }

    pub fn slider_pos(hwnd: HWND) -> i32 {
        // SAFETY: Reading trackbar thumb position.
        unsafe { SendMessageW(hwnd, TBM_GETPOS, WPARAM(0), LPARAM(0)).0 as i32 }
    }

    pub fn set_slider_pos(hwnd: HWND, pos: i32) {
        // SAFETY: Updating trackbar thumb position.
        unsafe {
            let _ = SendMessageW(
                hwnd,
                TBM_SETPOS,
                WPARAM(1),
                LPARAM(pos.clamp(0, 100) as isize),
            );
        }
    }

    fn combo_clear(hwnd: HWND) {
        // SAFETY: Clearing combobox entries.
        unsafe {
            let _ = SendMessageW(hwnd, CB_RESETCONTENT, WPARAM(0), LPARAM(0));
        }
    }

    fn combo_add(hwnd: HWND, text: &str) {
        let w = to_wide(text);
        // SAFETY: Adding UTF-16 string to combobox.
        unsafe {
            let _ = SendMessageW(hwnd, CB_ADDSTRING, WPARAM(0), LPARAM(w.as_ptr() as isize));
        }
    }

    fn combo_set_sel(hwnd: HWND, idx: usize) {
        // SAFETY: Selecting combobox item by index.
        unsafe {
            let _ = SendMessageW(hwnd, CB_SETCURSEL, WPARAM(idx), LPARAM(0));
        }
    }

    fn combo_get_sel(hwnd: HWND) -> Option<usize> {
        // SAFETY: Querying combobox current selection.
        let r = unsafe { SendMessageW(hwnd, CB_GETCURSEL, WPARAM(0), LPARAM(0)).0 };
        if r >= 0 { Some(r as usize) } else { None }
    }

    // ---- Lightweight modal prompt for creating a new custom preset name ----

    struct PromptState {
        edit: HWND,
        result: Option<String>,
        done: bool,
    }

    thread_local! {
        static PROMPT: RefCell<Option<PromptState>> = const { RefCell::new(None) };
    }

    const PROMPT_CLASS: &str = "TrafficMonitorEccPresetPrompt";
    const ID_PROMPT_OK: u16 = 7101;
    const ID_PROMPT_CANCEL: u16 = 7102;
    const ID_PROMPT_EDIT: u16 = 7103;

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

        let w = s(320);
        let h = s(142);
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

        let _ = create_label(
            dlg,
            font,
            "请输入新挡位名称（将保存当前曲线与策略）：",
            UiRect::from_xywh(s(14), s(12), w - s(36), s(20)),
            SS_LEFT_U | SS_CENTERIMAGE_U,
            IDC_STATIC_LABEL,
        );
        let edit = create_edit(
            dlg,
            font,
            UiRect::from_xywh(s(14), s(38), w - s(36), s(24)),
            ID_PROMPT_EDIT,
        );
        let _ = create_btn(
            dlg,
            font,
            "确定",
            UiRect::from_xywh(w - s(166), s(74), s(68), s(26)),
            ID_PROMPT_OK,
        );
        let _ = create_btn(
            dlg,
            font,
            "取消",
            UiRect::from_xywh(w - s(90), s(74), s(68), s(26)),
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
                if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_KEYDOWN
                    && msg.wParam.0 == 0x0D
                {
                    let _ = SendMessageW(
                        dlg,
                        WM_COMMAND,
                        WPARAM(usize::from(ID_PROMPT_OK)),
                        LPARAM(0),
                    );
                    continue;
                }
                if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_KEYDOWN
                    && msg.wParam.0 == 0x1B
                {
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
            let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(owner);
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
