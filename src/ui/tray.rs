//! System tray icon & native RC context menus (`IDR_MENU1`, `IDR_TASK_BAR_MENU`).
//! Direct port of upstream `TrafficMonitor.cpp` menu initialization, icon attachment, and tray management.

#[cfg(windows)]
mod win {
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
        NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CheckMenuItem, CheckMenuRadioItem, CreatePopupMenu, DestroyMenu,
        EnableMenuItem, GetCursorPos, GetSubMenu, HICON, HMENU, InsertMenuW, MF_BYCOMMAND,
        MF_BYPOSITION, MF_CHECKED, MF_DISABLED, MF_ENABLED, MF_GRAYED, MF_POPUP, MF_SEPARATOR,
        MF_STRING, MF_UNCHECKED, SetForegroundWindow, SetMenuDefaultItem, TPM_LEFTALIGN,
        TPM_RIGHTBUTTON, TrackPopupMenu,
    };
    use windows::core::PCWSTR;

    use crate::config::{AdapterSelection, AppConfig, DoubleClickAction};
    use crate::ecc::types::FanUiSnapshot;
    use crate::i18n::{load_menu_resource, load_text};
    use crate::monitor::AdapterSnapshot;
    use crate::plugin::PluginManager;
    use crate::resource::{
        ID_ALOW_OUT_OF_BORDER, ID_ALWAYS_ON_TOP, ID_APP_ABOUT, ID_APP_EXIT, ID_CHANGE_NOTIFY_ICON,
        ID_CHANGE_SKIN, ID_CHECK_UPDATE, ID_DISPLAY_SETTINGS, ID_HELP, ID_LOCK_WINDOW_POS,
        ID_MOUSE_PENETRATE, ID_NETWORK_INFO, ID_OPEN_TASK_MANAGER, ID_OPTIONS, ID_OPTIONS2,
        ID_PLUGIN_DETAIL, ID_PLUGIN_MANAGE, ID_PLUGIN_OPTIONS, ID_REFRESH_CONNECTION_LIST,
        ID_SELECT_ALL_CONNECTION, ID_SELETE_CONNECTION, ID_SHOW_CPU_MEMORY, ID_SHOW_MAIN_WND,
        ID_SHOW_TASK_BAR_WND, ID_TRAFFIC_HISTORY, ID_TRANSPARENCY_40, ID_TRANSPARENCY_60,
        ID_TRANSPARENCY_80, ID_TRANSPARENCY_100, IDI_CLOSE, IDI_CONNECTION, IDI_EXIT, IDI_FUNCTION,
        IDI_HELP, IDI_INFO, IDI_ITEM, IDI_LOCK, IDI_MAIN_WINDOW, IDI_MORE, IDI_MOUSE, IDI_NOTIFY,
        IDI_PIN, IDI_PLUGINS, IDI_SETTINGS, IDI_SKIN, IDI_STATISTICS, IDI_TASK_MANAGER,
        IDI_TASKBAR_WINDOW, IDR_MENU1, IDR_TASK_BAR_MENU,
    };
    use crate::win32::{
        is_system_light_theme, is_windows_11, load_notify_icon, set_menu_item_hicon,
        set_menu_item_icon, to_wide,
    };

    pub const WM_TRAY_CALLBACK: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 100;
    pub const TRAY_ICON_ID: u32 = 1;

    /// Dynamic command ID ranges (matches upstream `ID_SELETE_CONNECTION_MAX` / `ID_PLUGIN_COMMAND_*`).
    pub const CMD_ADAPTER_BASE: u32 = 41000;
    pub const CMD_ADAPTER_MAX: u32 = 41200;
    pub const CMD_PLUGIN_CMD_BASE: u32 = 42000;
    pub const CMD_PLUGIN_CMD_MAX: u32 = 42200;
    pub const CMD_PLUGIN_CTX_OPTIONS: u32 = 42301;
    pub const CMD_PLUGIN_CTX_DETAIL: u32 = 42302;

    /// Dynamic command IDs for embedded ECC fan control submenu.
    pub const CMD_ECC_OPEN_WEB: u32 = 43000;
    pub const CMD_ECC_MODE_CURVE: u32 = 43001;
    pub const CMD_ECC_MODE_TARGET: u32 = 43002;
    pub const CMD_ECC_RELEASE_OEM: u32 = 43003;
    pub const CMD_ECC_PRESET_BASE: u32 = 43010;
    pub const CMD_ECC_PRESET_MAX: u32 = 43059;
    pub const CMD_ECC_MANUAL_BASE: u32 = 43060;
    pub const CMD_ECC_MANUAL_MAX: u32 = 43070;
    pub const ECC_MANUAL_STEPS: &[i32] = &[20, 35, 50, 65, 80, 100];

    pub struct TrayIcon {
        hwnd: HWND,
        icon: HICON,
        installed: bool,
    }

    impl TrayIcon {
        pub fn new(hwnd: HWND, cfg: &AppConfig) -> Self {
            let icon = load_notify_icon(
                cfg.general.notify_icon_selected,
                cfg.general.notify_icon_auto_adapt,
                is_system_light_theme(),
            );
            let mut tray = Self {
                hwnd,
                icon,
                installed: false,
            };
            if cfg.general.show_notify_icon {
                tray.install("TrafficMonitor");
            }
            tray
        }

        pub fn install(&mut self, tooltip: &str) {
            if self.installed {
                return;
            }
            let mut nid = self.base_nid();
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            write_fixed_wide(&mut nid.szTip, tooltip);
            // SAFETY: Adding tray icon bound to our hidden/main HWND.
            if unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool() {
                self.installed = true;
            }
        }

        pub fn set_visible(&mut self, visible: bool, tooltip: &str) {
            if visible && !self.installed {
                self.install(tooltip);
            } else if !visible && self.installed {
                self.remove();
            }
        }

        pub fn refresh_icon(&mut self, cfg: &AppConfig) {
            self.icon = load_notify_icon(
                cfg.general.notify_icon_selected,
                cfg.general.notify_icon_auto_adapt,
                is_system_light_theme(),
            );
            if !self.installed {
                return;
            }
            let mut nid = self.base_nid();
            nid.uFlags = NIF_ICON;
            // SAFETY: Updating tray icon handle.
            let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
        }

        pub fn update_tooltip(&self, tooltip: &str) {
            if !self.installed {
                return;
            }
            let mut nid = self.base_nid();
            nid.uFlags = NIF_TIP;
            write_fixed_wide(&mut nid.szTip, tooltip);
            // SAFETY: Modifying tray tooltip.
            let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
        }

        pub fn show_balloon(&self, title: &str, message: &str) {
            if !self.installed {
                return;
            }
            let mut nid = self.base_nid();
            nid.uFlags = NIF_INFO;
            nid.dwInfoFlags = NIIF_INFO;
            write_fixed_wide(&mut nid.szInfoTitle, title);
            write_fixed_wide(&mut nid.szInfo, message);
            // SAFETY: Showing tray balloon notification.
            let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
        }

        pub fn reinstall(&mut self, cfg: &AppConfig, tooltip: &str) {
            self.installed = false;
            if cfg.general.show_notify_icon {
                self.install(tooltip);
            }
        }

        pub fn remove(&mut self) {
            if !self.installed {
                return;
            }
            let nid = self.base_nid();
            // SAFETY: Removing installed tray icon.
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
            self.installed = false;
        }

        fn base_nid(&self) -> NOTIFYICONDATAW {
            NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: TRAY_ICON_ID,
                uCallbackMessage: WM_TRAY_CALLBACK,
                hIcon: self.icon,
                ..Default::default()
            }
        }
    }

    impl Drop for TrayIcon {
        fn drop(&mut self) {
            self.remove();
        }
    }

    /// Show the authentic upstream main/tray menu (`IDR_MENU1`) with all native icons and states.
    pub fn show_main_context_menu(
        owner: HWND,
        cfg: &AppConfig,
        adapters: &[AdapterSnapshot],
        plugins: &PluginManager,
        fan: &FanUiSnapshot,
        clicked_plugin_id: Option<&str>,
    ) {
        let Some(root) = load_menu_resource(IDR_MENU1) else {
            return;
        };
        // SAFETY: `root` is a freshly loaded HMENU from `IDR_MENU1`.
        unsafe {
            let popup = GetSubMenu(root, 0);
            if popup.is_invalid() {
                let _ = DestroyMenu(root);
                return;
            }

            populate_connections_submenu(popup, cfg, adapters);
            attach_main_menu_icons(popup);
            apply_main_menu_states(popup, cfg);
            insert_ecc_fan_submenu(popup, fan);
            if let Some(item_id) = clicked_plugin_id {
                append_clicked_plugin_submenu(popup, plugins, item_id);
            }

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(owner);
            let _ = TrackPopupMenu(
                popup,
                TPM_LEFTALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                owner,
                None,
            );
            let _ = DestroyMenu(root);
        }
    }

    /// Show the authentic upstream taskbar menu (`IDR_TASK_BAR_MENU`) with all native icons and states.
    pub fn show_taskbar_context_menu(
        owner: HWND,
        cfg: &AppConfig,
        adapters: &[AdapterSnapshot],
        plugins: &PluginManager,
        fan: &FanUiSnapshot,
        clicked_plugin_id: Option<&str>,
    ) {
        let Some(root) = load_menu_resource(IDR_TASK_BAR_MENU) else {
            return;
        };
        // SAFETY: `root` is a freshly loaded HMENU from `IDR_TASK_BAR_MENU`.
        unsafe {
            let popup = GetSubMenu(root, 0);
            if popup.is_invalid() {
                let _ = DestroyMenu(root);
                return;
            }

            populate_connections_submenu(popup, cfg, adapters);
            attach_taskbar_menu_icons(popup);
            apply_taskbar_menu_states(popup, cfg);
            insert_ecc_fan_submenu(popup, fan);
            if let Some(item_id) = clicked_plugin_id {
                append_clicked_plugin_submenu(popup, plugins, item_id);
            }

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(owner);
            let _ = TrackPopupMenu(
                popup,
                TPM_LEFTALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                owner,
                None,
            );
            let _ = DestroyMenu(root);
        }
    }

    unsafe fn populate_connections_submenu(
        popup: HMENU,
        cfg: &AppConfig,
        adapters: &[AdapterSnapshot],
    ) {
        // SAFETY: Submenu 0 in both `IDR_MENU1` and `IDR_TASK_BAR_MENU` is `TXT_SELECT_CONNECTIONS`.
        let conn_menu = unsafe { GetSubMenu(popup, 0) };
        if conn_menu.is_invalid() {
            return;
        }
        unsafe {
            let _ = EnableMenuItem(
                conn_menu,
                u32::from(ID_SELECT_ALL_CONNECTION),
                MF_BYCOMMAND
                    | if cfg.general.show_all_interface {
                        MF_ENABLED
                    } else {
                        MF_GRAYED | MF_DISABLED
                    },
            );
            let _ = AppendMenuW(conn_menu, MF_SEPARATOR, 0, PCWSTR::null());

            let mut checked_cmd = match &cfg.general.adapter {
                AdapterSelection::Auto => u32::from(ID_SELETE_CONNECTION),
                AdapterSelection::All => u32::from(ID_SELECT_ALL_CONNECTION),
                AdapterSelection::Specific { .. } => 0,
            };

            for (idx, ad) in adapters.iter().take(200).enumerate() {
                if cfg.general.connections_hide.contains(&ad.description)
                    || cfg.general.connections_hide.contains(&ad.alias)
                {
                    continue;
                }
                let cmd = CMD_ADAPTER_BASE + idx as u32;
                let label = format!("{} [{}]", ad.alias, ad.description);
                let wide = to_wide(&label);
                let _ = AppendMenuW(conn_menu, MF_STRING, cmd as usize, PCWSTR(wide.as_ptr()));
                if let AdapterSelection::Specific { luid, .. } = &cfg.general.adapter
                    && *luid == ad.luid
                {
                    checked_cmd = cmd;
                }
            }

            let _ = AppendMenuW(conn_menu, MF_SEPARATOR, 0, PCWSTR::null());
            let refresh_text = load_text("IDS_REFRESH_CONNECTION_LIST");
            let refresh_w = to_wide(&refresh_text);
            let _ = AppendMenuW(
                conn_menu,
                MF_STRING,
                usize::from(ID_REFRESH_CONNECTION_LIST),
                PCWSTR(refresh_w.as_ptr()),
            );

            if checked_cmd == u32::from(ID_SELETE_CONNECTION)
                || checked_cmd == u32::from(ID_SELECT_ALL_CONNECTION)
            {
                let _ = CheckMenuItem(conn_menu, checked_cmd, (MF_BYCOMMAND | MF_CHECKED).0);
            } else if checked_cmd >= CMD_ADAPTER_BASE {
                let _ = CheckMenuRadioItem(
                    conn_menu,
                    CMD_ADAPTER_BASE,
                    CMD_ADAPTER_BASE + (adapters.len().min(200) as u32),
                    checked_cmd,
                    MF_BYCOMMAND.0,
                );
            }
        }
    }

    fn attach_main_menu_icons(popup: HMENU) {
        let win11 = is_windows_11();
        set_menu_item_icon(popup, 0, true, IDI_CONNECTION);
        set_menu_item_icon(popup, 11, true, IDI_FUNCTION);
        set_menu_item_icon(popup, u32::from(ID_NETWORK_INFO), false, IDI_INFO);
        if !win11 {
            set_menu_item_icon(popup, u32::from(ID_ALWAYS_ON_TOP), false, IDI_PIN);
            set_menu_item_icon(popup, u32::from(ID_MOUSE_PENETRATE), false, IDI_MOUSE);
            set_menu_item_icon(popup, u32::from(ID_LOCK_WINDOW_POS), false, IDI_LOCK);
            set_menu_item_icon(popup, u32::from(ID_SHOW_CPU_MEMORY), false, IDI_MORE);
            set_menu_item_icon(
                popup,
                u32::from(ID_SHOW_TASK_BAR_WND),
                false,
                IDI_TASKBAR_WINDOW,
            );
            set_menu_item_icon(popup, u32::from(ID_SHOW_MAIN_WND), false, IDI_MAIN_WINDOW);
        }
        set_menu_item_icon(popup, u32::from(ID_CHANGE_SKIN), false, IDI_SKIN);
        set_menu_item_icon(popup, u32::from(ID_CHANGE_NOTIFY_ICON), false, IDI_NOTIFY);
        set_menu_item_icon(popup, u32::from(ID_TRAFFIC_HISTORY), false, IDI_STATISTICS);
        set_menu_item_icon(popup, u32::from(ID_PLUGIN_MANAGE), false, IDI_PLUGINS);
        set_menu_item_icon(popup, u32::from(ID_OPTIONS), false, IDI_SETTINGS);
        set_menu_item_icon(popup, u32::from(ID_HELP), false, IDI_HELP);
        set_menu_item_icon(popup, u32::from(ID_APP_ABOUT), false, IDI_INFO);
        set_menu_item_icon(popup, u32::from(ID_APP_EXIT), false, IDI_EXIT);
    }

    fn attach_taskbar_menu_icons(popup: HMENU) {
        let win11 = is_windows_11();
        set_menu_item_icon(popup, 0, true, IDI_CONNECTION);
        set_menu_item_icon(popup, u32::from(ID_NETWORK_INFO), false, IDI_INFO);
        set_menu_item_icon(popup, u32::from(ID_TRAFFIC_HISTORY), false, IDI_STATISTICS);
        set_menu_item_icon(popup, u32::from(ID_DISPLAY_SETTINGS), false, IDI_ITEM);
        if !win11 {
            set_menu_item_icon(popup, u32::from(ID_SHOW_MAIN_WND), false, IDI_MAIN_WINDOW);
        }
        set_menu_item_icon(popup, u32::from(ID_SHOW_TASK_BAR_WND), false, IDI_CLOSE);
        set_menu_item_icon(
            popup,
            u32::from(ID_OPEN_TASK_MANAGER),
            false,
            IDI_TASK_MANAGER,
        );
        set_menu_item_icon(popup, u32::from(ID_PLUGIN_MANAGE), false, IDI_PLUGINS);
        set_menu_item_icon(popup, u32::from(ID_OPTIONS2), false, IDI_SETTINGS);
        set_menu_item_icon(popup, u32::from(ID_HELP), false, IDI_HELP);
        set_menu_item_icon(popup, u32::from(ID_APP_ABOUT), false, IDI_INFO);
        set_menu_item_icon(popup, u32::from(ID_APP_EXIT), false, IDI_EXIT);
    }

    unsafe fn apply_main_menu_states(popup: HMENU, cfg: &AppConfig) {
        let check = |cmd: u16, on: bool| {
            let flag = (MF_BYCOMMAND | if on { MF_CHECKED } else { MF_UNCHECKED }).0;
            // SAFETY: Valid popup HMENU.
            let _ = unsafe { CheckMenuItem(popup, u32::from(cmd), flag) };
        };
        check(ID_ALWAYS_ON_TOP, cfg.floating.always_on_top);
        check(ID_MOUSE_PENETRATE, cfg.floating.mouse_penetrate);
        check(ID_LOCK_WINDOW_POS, cfg.floating.lock_position);
        check(ID_SHOW_CPU_MEMORY, cfg.floating.show_more_info);
        check(ID_SHOW_TASK_BAR_WND, cfg.taskbar.enabled);
        check(ID_SHOW_MAIN_WND, cfg.floating.visible);
        check(ID_ALOW_OUT_OF_BORDER, cfg.floating.allow_out_of_border);

        let opacity_id = match cfg.floating.transparency_percent {
            90..=100 => ID_TRANSPARENCY_100,
            70..=89 => ID_TRANSPARENCY_80,
            50..=69 => ID_TRANSPARENCY_60,
            _ => ID_TRANSPARENCY_40,
        };
        check(opacity_id, true);

        let default_cmd = match cfg.floating.public.double_click_action {
            DoubleClickAction::ConnectionInfo => Some(ID_NETWORK_INFO),
            DoubleClickAction::HistoryTraffic => Some(ID_TRAFFIC_HISTORY),
            DoubleClickAction::ShowMoreInfo => Some(ID_SHOW_CPU_MEMORY),
            DoubleClickAction::Options => Some(ID_OPTIONS),
            DoubleClickAction::ChangeSkin => Some(ID_CHANGE_SKIN),
            _ => None,
        };
        if let Some(cmd) = default_cmd {
            // SAFETY: Setting bold default item matching double-click action.
            let _ = unsafe { SetMenuDefaultItem(popup, u32::from(cmd), 0) };
        }
    }

    unsafe fn apply_taskbar_menu_states(popup: HMENU, cfg: &AppConfig) {
        let flag = (MF_BYCOMMAND
            | if cfg.floating.visible {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            })
        .0;
        // SAFETY: Valid popup HMENU.
        let _ = unsafe { CheckMenuItem(popup, u32::from(ID_SHOW_MAIN_WND), flag) };

        let default_cmd = match cfg.taskbar.public.double_click_action {
            DoubleClickAction::ConnectionInfo => Some(ID_NETWORK_INFO),
            DoubleClickAction::HistoryTraffic => Some(ID_TRAFFIC_HISTORY),
            DoubleClickAction::Options => Some(ID_OPTIONS2),
            DoubleClickAction::TaskManager => Some(ID_OPEN_TASK_MANAGER),
            _ => None,
        };
        if let Some(cmd) = default_cmd {
            // SAFETY: Setting bold default item matching taskbar double-click action.
            let _ = unsafe { SetMenuDefaultItem(popup, u32::from(cmd), 0) };
        }
    }

    /// Insert the embedded ECC fan control submenu at position 1 (just below Connections).
    unsafe fn insert_ecc_fan_submenu(popup: HMENU, fan: &FanUiSnapshot) {
        // SAFETY: Creating popup submenu and manual speed nested submenu.
        let Ok(sub) = (unsafe { CreatePopupMenu() }) else {
            return;
        };
        unsafe {
            let speed_txt = if fan.oem_released {
                "原厂接管".to_owned()
            } else if !fan.hardware_ready {
                "PawnIO 未就绪".to_owned()
            } else {
                match fan.speed_percent {
                    Some(v) if v >= 0xFF => "高温保护".to_owned(),
                    Some(v) => format!("{v}%"),
                    None => "--".to_owned(),
                }
            };
            let rpm_txt = match (fan.cpu_rpm, fan.gpu_rpm) {
                (Some(c), Some(g)) => format!(" · {c}/{g} RPM"),
                (Some(c), None) => format!(" · {c} RPM"),
                (None, Some(g)) => format!(" · {g} RPM"),
                (None, None) => String::new(),
            };
            let status_detail = if !fan.hardware_ready
                && !fan.oem_released
                && let Some(ref err) = fan.hardware_error
            {
                format!("当前: {err}")
            } else {
                format!("当前: {speed_txt}{rpm_txt}")
            };
            let status_line = to_wide(&status_detail);
            let _ = AppendMenuW(
                sub,
                MF_STRING | MF_GRAYED | MF_DISABLED,
                0,
                PCWSTR(status_line.as_ptr()),
            );

            let web_label = to_wide("打开风扇 Web 控制台...");
            let web_flags = if fan.dashboard_url.is_empty() {
                MF_STRING | MF_GRAYED | MF_DISABLED
            } else {
                MF_STRING
            };
            let _ = AppendMenuW(
                sub,
                web_flags,
                CMD_ECC_OPEN_WEB as usize,
                PCWSTR(web_label.as_ptr()),
            );
            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());

            for (idx, (key, label)) in fan.presets.iter().take(50).enumerate() {
                let checked = !fan.oem_released
                    && !fan.manual_enabled
                    && fan.control_mode == "curve"
                    && &fan.active_preset_key == key;
                let flags = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
                let item_w = to_wide(&format!("预设: {label}"));
                let _ = AppendMenuW(
                    sub,
                    flags,
                    (CMD_ECC_PRESET_BASE + idx as u32) as usize,
                    PCWSTR(item_w.as_ptr()),
                );
            }

            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());

            let curve_checked =
                !fan.oem_released && !fan.manual_enabled && fan.control_mode == "curve";
            let curve_w = to_wide("自动曲线模式");
            let _ = AppendMenuW(
                sub,
                MF_STRING
                    | if curve_checked {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                CMD_ECC_MODE_CURVE as usize,
                PCWSTR(curve_w.as_ptr()),
            );

            let target_checked =
                !fan.oem_released && !fan.manual_enabled && fan.control_mode == "target";
            let target_w = to_wide("目标温度模式");
            let _ = AppendMenuW(
                sub,
                MF_STRING
                    | if target_checked {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                CMD_ECC_MODE_TARGET as usize,
                PCWSTR(target_w.as_ptr()),
            );

            if let Ok(manual_sub) = CreatePopupMenu() {
                for (idx, &pct) in ECC_MANUAL_STEPS.iter().enumerate() {
                    let checked =
                        !fan.oem_released && fan.manual_enabled && fan.manual_speed == pct;
                    let item_w = to_wide(&format!("固定 {pct}%"));
                    let _ = AppendMenuW(
                        manual_sub,
                        MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED },
                        (CMD_ECC_MANUAL_BASE + idx as u32) as usize,
                        PCWSTR(item_w.as_ptr()),
                    );
                }
                let manual_title = if !fan.oem_released && fan.manual_enabled {
                    to_wide(&format!("手动固定转速 ({}%)", fan.manual_speed))
                } else {
                    to_wide("手动固定转速")
                };
                let _ = AppendMenuW(
                    sub,
                    MF_POPUP | MF_STRING,
                    manual_sub.0 as usize,
                    PCWSTR(manual_title.as_ptr()),
                );
            }

            let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            let oem_w = to_wide("释放控制权（交还原厂 EC）");
            let _ = AppendMenuW(
                sub,
                MF_STRING
                    | if fan.oem_released {
                        MF_CHECKED
                    } else {
                        MF_UNCHECKED
                    },
                CMD_ECC_RELEASE_OEM as usize,
                PCWSTR(oem_w.as_ptr()),
            );

            let root_title = to_wide(&format!("风扇控制 ({speed_txt})"));
            let _ = InsertMenuW(
                popup,
                1,
                MF_BYPOSITION | MF_POPUP | MF_STRING,
                sub.0 as usize,
                PCWSTR(root_title.as_ptr()),
            );
            set_menu_item_icon(popup, 1, true, IDI_FUNCTION);
        }
    }

    /// Direct port of upstream dynamic plugin submenu appended at bottom of context menu.
    unsafe fn append_clicked_plugin_submenu(popup: HMENU, plugins: &PluginManager, item_id: &str) {
        let Some(info) = plugins.plugin_summary_by_item_id(item_id) else {
            return;
        };
        // SAFETY: Creating popup submenu for clicked plugin item.
        let Ok(sub) = (unsafe { CreatePopupMenu() }) else {
            return;
        };
        unsafe {
            let opt_txt = to_wide(&format!("{}...", load_text("IDS_PLUGIN_OPTIONS")));
            let info_txt = to_wide(&format!("{}...", load_text("IDS_PLUGIN_INFO")));
            let _ = AppendMenuW(
                sub,
                MF_STRING,
                CMD_PLUGIN_CTX_OPTIONS as usize,
                PCWSTR(opt_txt.as_ptr()),
            );
            let _ = AppendMenuW(
                sub,
                MF_STRING,
                CMD_PLUGIN_CTX_DETAIL as usize,
                PCWSTR(info_txt.as_ptr()),
            );
            set_menu_item_icon(sub, CMD_PLUGIN_CTX_OPTIONS, false, IDI_SETTINGS);
            set_menu_item_icon(sub, CMD_PLUGIN_CTX_DETAIL, false, IDI_INFO);

            let cmds = plugins.commands_for_item_id(item_id);
            if !cmds.is_empty() {
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
                for (i, (name, checked, icon)) in cmds.into_iter().take(64).enumerate() {
                    let cmd_id = CMD_PLUGIN_CMD_BASE + i as u32;
                    let w = to_wide(&name);
                    let flags = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
                    let _ = AppendMenuW(sub, flags, cmd_id as usize, PCWSTR(w.as_ptr()));
                    if let Some(hicon) = icon {
                        set_menu_item_hicon(sub, cmd_id, false, hicon);
                    }
                }
            }

            let _ = AppendMenuW(popup, MF_SEPARATOR, 0, PCWSTR::null());
            let title_w = to_wide(&info.name);
            let _ = AppendMenuW(
                popup,
                MF_POPUP | MF_STRING,
                sub.0 as usize,
                PCWSTR(title_w.as_ptr()),
            );
            if let Some(hicon) = info.icon {
                let pos = windows::Win32::UI::WindowsAndMessaging::GetMenuItemCount(popup) - 1;
                if pos >= 0 {
                    set_menu_item_hicon(popup, pos as u32, true, hicon);
                }
            }
        }
    }

    fn write_fixed_wide<const N: usize>(dst: &mut [u16; N], text: &str) {
        dst.fill(0);
        for (slot, ch) in dst
            .iter_mut()
            .take(N.saturating_sub(1))
            .zip(text.encode_utf16())
        {
            *slot = ch;
        }
    }

    #[allow(dead_code)]
    pub const _KEEP_IMPORTS: (u16, u16, u16) =
        (ID_CHECK_UPDATE, ID_PLUGIN_DETAIL, ID_PLUGIN_OPTIONS);
}

#[cfg(windows)]
pub use win::{
    CMD_ADAPTER_BASE, CMD_ADAPTER_MAX, CMD_ECC_MANUAL_BASE, CMD_ECC_MANUAL_MAX, CMD_ECC_MODE_CURVE,
    CMD_ECC_MODE_TARGET, CMD_ECC_OPEN_WEB, CMD_ECC_PRESET_BASE, CMD_ECC_PRESET_MAX,
    CMD_ECC_RELEASE_OEM, CMD_PLUGIN_CMD_BASE, CMD_PLUGIN_CMD_MAX, CMD_PLUGIN_CTX_DETAIL,
    CMD_PLUGIN_CTX_OPTIONS, ECC_MANUAL_STEPS, TrayIcon, WM_TRAY_CALLBACK, show_main_context_menu,
    show_taskbar_context_menu,
};
