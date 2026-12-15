//! System tray icon & Warm Paper modern cascading context menus.

#[cfg(windows)]
mod win {
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
        NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, HICON, PostMessageW, WM_COMMAND};

    use crate::config::{AdapterSelection, AppConfig, DoubleClickAction};
    use crate::ecc::types::FanUiSnapshot;
    use crate::i18n::{load_menu_text, load_text};
    use crate::monitor::AdapterSnapshot;
    use crate::plugin::PluginManager;
    use crate::resource::{
        ID_ALOW_OUT_OF_BORDER, ID_ALWAYS_ON_TOP, ID_APP_ABOUT, ID_APP_EXIT, ID_CHANGE_NOTIFY_ICON,
        ID_CHANGE_SKIN, ID_CHECK_UPDATE, ID_DISPLAY_SETTINGS, ID_FREQUENTY_ASKED_QUESTIONS,
        ID_HELP, ID_LOCK_WINDOW_POS, ID_MOUSE_PENETRATE, ID_NETWORK_INFO, ID_OPEN_TASK_MANAGER,
        ID_OPTIONS, ID_OPTIONS2, ID_PLUGIN_MANAGE, ID_REFRESH_CONNECTION_LIST,
        ID_SELECT_ALL_CONNECTION, ID_SELETE_CONNECTION, ID_SHOW_CPU_MEMORY, ID_SHOW_MAIN_WND,
        ID_SHOW_TASK_BAR_WND, ID_TRAFFIC_HISTORY, ID_TRANSPARENCY_40, ID_TRANSPARENCY_60,
        ID_TRANSPARENCY_80, ID_TRANSPARENCY_100, ID_UPDATE_LOG,
    };
    use crate::ui::modern_menu::{MenuItem, show_modern_popup_menu};
    use crate::win32::{is_system_light_theme, load_notify_icon};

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
    pub const CMD_ECC_OPEN_PANEL: u32 = 43000;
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

    /// Show the modernized Warm Paper main/tray context menu.
    pub fn show_main_context_menu(
        owner: HWND,
        cfg: &AppConfig,
        adapters: &[AdapterSnapshot],
        plugins: &PluginManager,
        fan: &FanUiSnapshot,
        clicked_plugin_id: Option<&str>,
    ) {
        let default_cmd = match cfg.floating.public.double_click_action {
            DoubleClickAction::ConnectionInfo => Some(u32::from(ID_NETWORK_INFO)),
            DoubleClickAction::HistoryTraffic => Some(u32::from(ID_TRAFFIC_HISTORY)),
            DoubleClickAction::ShowMoreInfo => Some(u32::from(ID_SHOW_CPU_MEMORY)),
            DoubleClickAction::Options => Some(u32::from(ID_OPTIONS)),
            DoubleClickAction::ChangeSkin => Some(u32::from(ID_CHANGE_SKIN)),
            DoubleClickAction::FanControl => Some(CMD_ECC_OPEN_PANEL),
            _ => None,
        };

        let mut items = vec![
            MenuItem::command(
                u32::from(ID_SHOW_MAIN_WND),
                clean_menu_text("TXT_SHOW_MAIN_WINDOW"),
            )
            .with_check(cfg.floating.visible),
            MenuItem::command(
                u32::from(ID_SHOW_TASK_BAR_WND),
                clean_menu_text("TXT_SHOW_TASKBAR_WINDOW"),
            )
            .with_check(cfg.taskbar.enabled),
            MenuItem::separator(),
            build_fan_submenu(fan),
            build_connections_submenu(cfg, adapters),
            MenuItem::separator(),
            with_default_hint(
                MenuItem::command(u32::from(ID_OPTIONS), clean_menu_text("TXT_OPTIONS")),
                u32::from(ID_OPTIONS),
                default_cmd,
            ),
            with_default_hint(
                MenuItem::command(
                    u32::from(ID_TRAFFIC_HISTORY),
                    clean_menu_text("TXT_HISTORY_TRAFFIC_STATISTICS"),
                ),
                u32::from(ID_TRAFFIC_HISTORY),
                default_cmd,
            ),
            with_default_hint(
                MenuItem::command(
                    u32::from(ID_NETWORK_INFO),
                    clean_menu_text("TXT_CONNECTION_DETAILS"),
                ),
                u32::from(ID_NETWORK_INFO),
                default_cmd,
            ),
            with_default_hint(
                MenuItem::command(
                    u32::from(ID_CHANGE_SKIN),
                    clean_menu_text("TXT_CHANGE_SKIN"),
                ),
                u32::from(ID_CHANGE_SKIN),
                default_cmd,
            ),
            build_main_more_submenu(cfg, default_cmd),
        ];

        if let Some(item_id) = clicked_plugin_id
            && let Some(plugin_sub) = build_clicked_plugin_submenu(plugins, item_id)
        {
            items.push(MenuItem::separator());
            items.push(plugin_sub);
        }

        items.push(MenuItem::separator());
        items.push(MenuItem::command(
            u32::from(ID_APP_EXIT),
            clean_menu_text("TXT_EXIT"),
        ));

        present_and_dispatch(owner, items);
    }

    /// Show the modernized Warm Paper taskbar context menu.
    pub fn show_taskbar_context_menu(
        owner: HWND,
        cfg: &AppConfig,
        adapters: &[AdapterSnapshot],
        plugins: &PluginManager,
        fan: &FanUiSnapshot,
        clicked_plugin_id: Option<&str>,
    ) {
        let default_cmd = match cfg.taskbar.public.double_click_action {
            DoubleClickAction::ConnectionInfo => Some(u32::from(ID_NETWORK_INFO)),
            DoubleClickAction::HistoryTraffic => Some(u32::from(ID_TRAFFIC_HISTORY)),
            DoubleClickAction::Options => Some(u32::from(ID_OPTIONS2)),
            DoubleClickAction::TaskManager => Some(u32::from(ID_OPEN_TASK_MANAGER)),
            DoubleClickAction::FanControl => Some(CMD_ECC_OPEN_PANEL),
            _ => None,
        };

        let mut items = vec![
            build_fan_submenu(fan),
            build_connections_submenu(cfg, adapters),
            MenuItem::command(
                u32::from(ID_DISPLAY_SETTINGS),
                clean_menu_text("TXT_DISPLAY_SETTINGS"),
            ),
            MenuItem::separator(),
            with_default_hint(
                MenuItem::command(u32::from(ID_OPTIONS2), clean_menu_text("TXT_OPTIONS")),
                u32::from(ID_OPTIONS2),
                default_cmd,
            ),
            with_default_hint(
                MenuItem::command(
                    u32::from(ID_NETWORK_INFO),
                    clean_menu_text("TXT_CONNECTION_DETAILS"),
                ),
                u32::from(ID_NETWORK_INFO),
                default_cmd,
            ),
            with_default_hint(
                MenuItem::command(
                    u32::from(ID_TRAFFIC_HISTORY),
                    clean_menu_text("TXT_HISTORY_TRAFFIC_STATISTICS"),
                ),
                u32::from(ID_TRAFFIC_HISTORY),
                default_cmd,
            ),
            with_default_hint(
                MenuItem::command(
                    u32::from(ID_OPEN_TASK_MANAGER),
                    clean_menu_text("TXT_TASK_MANAGER"),
                ),
                u32::from(ID_OPEN_TASK_MANAGER),
                default_cmd,
            ),
            MenuItem::separator(),
            MenuItem::command(
                u32::from(ID_SHOW_MAIN_WND),
                clean_menu_text("TXT_SHOW_MAIN_WINDOW"),
            )
            .with_check(cfg.floating.visible),
            MenuItem::command(
                u32::from(ID_SHOW_TASK_BAR_WND),
                clean_menu_text("TXT_CLOSE_TASKBAR_WINDOW"),
            ),
            build_taskbar_more_submenu(),
        ];

        if let Some(item_id) = clicked_plugin_id
            && let Some(plugin_sub) = build_clicked_plugin_submenu(plugins, item_id)
        {
            items.push(MenuItem::separator());
            items.push(plugin_sub);
        }

        items.push(MenuItem::separator());
        items.push(MenuItem::command(
            u32::from(ID_APP_EXIT),
            clean_menu_text("TXT_EXIT"),
        ));

        present_and_dispatch(owner, items);
    }

    fn present_and_dispatch(owner: HWND, items: Vec<MenuItem>) {
        let mut pt = POINT::default();
        // SAFETY: Reading cursor screen coordinates to anchor the layered popup menu.
        let _ = unsafe { GetCursorPos(&mut pt) };
        if let Some(cmd) = show_modern_popup_menu(owner, pt, items) {
            // SAFETY: Posting WM_COMMAND asynchronously so `AppController`'s RefCell borrow
            // finishes cleanly before command execution begins.
            let _ = unsafe { PostMessageW(owner, WM_COMMAND, WPARAM(cmd as usize), LPARAM(0)) };
        }
    }

    fn with_default_hint(item: MenuItem, cmd: u32, default_cmd: Option<u32>) -> MenuItem {
        if default_cmd == Some(cmd) {
            item.with_bold(true).with_meta("双击直达")
        } else {
            item
        }
    }

    fn build_fan_submenu(fan: &FanUiSnapshot) -> MenuItem {
        let speed_badge = if fan.oem_released {
            "原厂".to_owned()
        } else if !fan.hardware_ready {
            "未就绪".to_owned()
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
        let status_header = if !fan.hardware_ready
            && !fan.oem_released
            && let Some(ref err) = fan.hardware_error
        {
            format!("当前 {err}")
        } else {
            format!("当前 {speed_badge}{rpm_txt}")
        };

        let mut children = vec![MenuItem::header(status_header)];

        for (idx, (key, label)) in fan.presets.iter().take(50).enumerate() {
            let active = !fan.oem_released
                && !fan.manual_enabled
                && fan.control_mode == "curve"
                && &fan.active_preset_key == key;
            let meta = if active {
                speed_badge.clone()
            } else if let Some(&(min_s, max_s)) = fan.preset_speed_ranges.get(idx) {
                format!("{min_s}-{max_s}%")
            } else {
                String::new()
            };
            children.push(
                MenuItem::command(CMD_ECC_PRESET_BASE + idx as u32, label)
                    .with_radio(active)
                    .with_meta(meta),
            );
        }

        let target_active =
            !fan.oem_released && !fan.manual_enabled && fan.control_mode == "target";
        let target_label = if fan.target_temp > 0.0 {
            format!("目标温控 ({:.0}°C)", fan.target_temp)
        } else {
            "目标温控".to_owned()
        };
        children.push(
            MenuItem::command(CMD_ECC_MODE_TARGET, target_label)
                .with_radio(target_active)
                .with_meta("闭环"),
        );

        children.push(MenuItem::separator());

        let manual_active = !fan.oem_released && fan.manual_enabled;
        let manual_children: Vec<MenuItem> = ECC_MANUAL_STEPS
            .iter()
            .enumerate()
            .map(|(idx, &pct)| {
                let checked = manual_active && fan.manual_speed == pct;
                MenuItem::command(CMD_ECC_MANUAL_BASE + idx as u32, format!("固定 {pct}%"))
                    .with_radio(checked)
            })
            .collect();
        let manual_meta = if manual_active {
            format!("{}%", fan.manual_speed)
        } else {
            "20-100%".to_owned()
        };
        children.push(
            MenuItem::submenu("手动固定转速", manual_children)
                .with_radio(manual_active)
                .with_meta(manual_meta),
        );

        children.push(
            MenuItem::command(CMD_ECC_RELEASE_OEM, "释放交还原厂")
                .with_check(fan.oem_released)
                .with_meta("0xFF"),
        );

        children.push(MenuItem::separator());
        children.push(
            MenuItem::command(CMD_ECC_OPEN_PANEL, "风扇控制设置...")
                .with_accent(true)
                .with_external_arrow(true),
        );

        MenuItem::submenu("风扇控制", children).with_meta(speed_badge)
    }

    fn build_connections_submenu(cfg: &AppConfig, adapters: &[AdapterSnapshot]) -> MenuItem {
        let is_auto = matches!(cfg.general.adapter, AdapterSelection::Auto);
        let is_all = matches!(cfg.general.adapter, AdapterSelection::All);
        let mut children = vec![
            MenuItem::command(
                u32::from(ID_SELETE_CONNECTION),
                clean_menu_text("TXT_AUTO_SELECT"),
            )
            .with_radio(is_auto),
            MenuItem::command(
                u32::from(ID_SELECT_ALL_CONNECTION),
                clean_menu_text("TXT_SELECT_ALL"),
            )
            .with_radio(is_all)
            .with_enabled(cfg.general.show_all_interface),
            MenuItem::separator(),
        ];

        for (idx, ad) in adapters.iter().take(200).enumerate() {
            if cfg.general.connections_hide.contains(&ad.description)
                || cfg.general.connections_hide.contains(&ad.alias)
            {
                continue;
            }
            let selected = matches!(
                &cfg.general.adapter,
                AdapterSelection::Specific { luid, .. } if *luid == ad.luid
            );
            let label = format!("{} [{}]", ad.alias, ad.description);
            children
                .push(MenuItem::command(CMD_ADAPTER_BASE + idx as u32, label).with_radio(selected));
        }

        children.push(MenuItem::separator());
        children.push(MenuItem::command(
            u32::from(ID_REFRESH_CONNECTION_LIST),
            load_text("IDS_REFRESH_CONNECTION_LIST"),
        ));

        let active_meta = match &cfg.general.adapter {
            AdapterSelection::Auto => "自动".to_owned(),
            AdapterSelection::All => "全部".to_owned(),
            AdapterSelection::Specific { name, .. } => name.clone(),
        };
        MenuItem::submenu(clean_menu_text("TXT_SELECT_CONNECTIONS"), children)
            .with_meta(active_meta)
    }

    fn build_main_more_submenu(cfg: &AppConfig, default_cmd: Option<u32>) -> MenuItem {
        let opacity_bucket = match cfg.floating.transparency_percent {
            90..=100 => 100,
            70..=89 => 80,
            50..=69 => 60,
            _ => 40,
        };
        let opacity_sub = MenuItem::submenu(
            clean_menu_text("TXT_WINDOW_OPACITY"),
            vec![
                MenuItem::command(u32::from(ID_TRANSPARENCY_100), "100%")
                    .with_radio(opacity_bucket == 100),
                MenuItem::command(u32::from(ID_TRANSPARENCY_80), "80%")
                    .with_radio(opacity_bucket == 80),
                MenuItem::command(u32::from(ID_TRANSPARENCY_60), "60%")
                    .with_radio(opacity_bucket == 60),
                MenuItem::command(u32::from(ID_TRANSPARENCY_40), "40%")
                    .with_radio(opacity_bucket == 40),
            ],
        )
        .with_meta(format!("{opacity_bucket}%"));

        let children = vec![
            MenuItem::command(
                u32::from(ID_ALWAYS_ON_TOP),
                clean_menu_text("TXT_ALWAYS_ON_TOP"),
            )
            .with_check(cfg.floating.always_on_top),
            MenuItem::command(
                u32::from(ID_MOUSE_PENETRATE),
                clean_menu_text("TXT_MOUSE_PENETRATE"),
            )
            .with_check(cfg.floating.mouse_penetrate),
            MenuItem::command(
                u32::from(ID_LOCK_WINDOW_POS),
                clean_menu_text("TXT_LOCK_WINDOW_POS"),
            )
            .with_check(cfg.floating.lock_position),
            MenuItem::command(
                u32::from(ID_ALOW_OUT_OF_BORDER),
                clean_menu_text("TXT_ALLOW_OUT_OF_BOUNDARIES"),
            )
            .with_check(cfg.floating.allow_out_of_border),
            with_default_hint(
                MenuItem::command(
                    u32::from(ID_SHOW_CPU_MEMORY),
                    clean_menu_text("TXT_SHOW_MORE_INFO"),
                )
                .with_check(cfg.floating.show_more_info),
                u32::from(ID_SHOW_CPU_MEMORY),
                default_cmd,
            ),
            opacity_sub,
            MenuItem::separator(),
            MenuItem::command(
                u32::from(ID_CHANGE_NOTIFY_ICON),
                clean_menu_text("TXT_CHANGE_NOTIFY_ICON"),
            ),
            MenuItem::command(
                u32::from(ID_PLUGIN_MANAGE),
                clean_menu_text("TXT_PLUGIN_MANAGE"),
            ),
            MenuItem::command(
                u32::from(ID_OPEN_TASK_MANAGER),
                clean_menu_text("TXT_TASK_MANAGER"),
            ),
            MenuItem::separator(),
            MenuItem::command(u32::from(ID_HELP), clean_menu_text("TXT_HELP")),
            MenuItem::command(
                u32::from(ID_FREQUENTY_ASKED_QUESTIONS),
                clean_menu_text("TXT_FAQ"),
            ),
            MenuItem::command(u32::from(ID_UPDATE_LOG), clean_menu_text("TXT_UPDATE_LOG")),
            MenuItem::command(
                u32::from(ID_CHECK_UPDATE),
                clean_menu_text("TXT_CHECK_UPDATE"),
            ),
            MenuItem::command(u32::from(ID_APP_ABOUT), clean_menu_text("TXT_ABOUT")),
        ];

        MenuItem::submenu(clean_menu_text("TXT_OTHER_FUNCTIONS"), children)
    }

    fn build_taskbar_more_submenu() -> MenuItem {
        let children = vec![
            MenuItem::command(
                u32::from(ID_PLUGIN_MANAGE),
                clean_menu_text("TXT_PLUGIN_MANAGE"),
            ),
            MenuItem::separator(),
            MenuItem::command(u32::from(ID_HELP), clean_menu_text("TXT_HELP")),
            MenuItem::command(
                u32::from(ID_FREQUENTY_ASKED_QUESTIONS),
                clean_menu_text("TXT_FAQ"),
            ),
            MenuItem::command(u32::from(ID_UPDATE_LOG), clean_menu_text("TXT_UPDATE_LOG")),
            MenuItem::command(
                u32::from(ID_CHECK_UPDATE),
                clean_menu_text("TXT_CHECK_UPDATE"),
            ),
            MenuItem::command(u32::from(ID_APP_ABOUT), clean_menu_text("TXT_ABOUT")),
        ];
        MenuItem::submenu(clean_menu_text("TXT_OTHER_FUNCTIONS"), children)
    }

    fn build_clicked_plugin_submenu(plugins: &PluginManager, item_id: &str) -> Option<MenuItem> {
        let info = plugins.plugin_summary_by_item_id(item_id)?;
        let mut children = vec![
            MenuItem::command(
                CMD_PLUGIN_CTX_OPTIONS,
                format!("{}...", load_text("IDS_PLUGIN_OPTIONS")),
            ),
            MenuItem::command(
                CMD_PLUGIN_CTX_DETAIL,
                format!("{}...", load_text("IDS_PLUGIN_INFO")),
            ),
        ];

        let cmds = plugins.commands_for_item_id(item_id);
        if !cmds.is_empty() {
            children.push(MenuItem::separator());
            for (i, (name, checked, _icon)) in cmds.into_iter().take(64).enumerate() {
                children.push(
                    MenuItem::command(CMD_PLUGIN_CMD_BASE + i as u32, name).with_check(checked),
                );
            }
        }
        Some(MenuItem::submenu(info.name, children))
    }

    fn clean_menu_text(key: &str) -> String {
        let raw = load_menu_text(key);
        strip_accelerator_markers(&raw)
    }

    fn strip_accelerator_markers(input: &str) -> String {
        let bytes = input.as_bytes();
        let mut out = String::with_capacity(input.len());
        let mut i = 0usize;
        while i < bytes.len() {
            // Strip CJK-style `(&X)` accelerator suffix cleanly.
            if i + 3 < bytes.len()
                && bytes[i] == b'('
                && bytes[i + 1] == b'&'
                && bytes[i + 2].is_ascii_alphanumeric()
                && bytes[i + 3] == b')'
            {
                i += 4;
                continue;
            }
            if bytes[i] == b'&' {
                i += 1;
                continue;
            }
            if let Some(ch) = input[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            } else {
                break;
            }
        }
        out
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

    #[cfg(test)]
    mod tests {
        use super::strip_accelerator_markers;

        #[test]
        fn strips_cjk_and_latin_menu_accelerators() {
            assert_eq!(strip_accelerator_markers("选项(&O)..."), "选项...");
            assert_eq!(
                strip_accelerator_markers("选择网络连接(&S)"),
                "选择网络连接"
            );
            assert_eq!(strip_accelerator_markers("&Options..."), "Options...");
        }
    }
}

#[cfg(windows)]
pub use win::{
    CMD_ADAPTER_BASE, CMD_ADAPTER_MAX, CMD_ECC_MANUAL_BASE, CMD_ECC_MANUAL_MAX, CMD_ECC_MODE_CURVE,
    CMD_ECC_MODE_TARGET, CMD_ECC_OPEN_PANEL, CMD_ECC_PRESET_BASE, CMD_ECC_PRESET_MAX,
    CMD_ECC_RELEASE_OEM, CMD_PLUGIN_CMD_BASE, CMD_PLUGIN_CMD_MAX, CMD_PLUGIN_CTX_DETAIL,
    CMD_PLUGIN_CTX_OPTIONS, ECC_MANUAL_STEPS, TrayIcon, WM_TRAY_CALLBACK, show_main_context_menu,
    show_taskbar_context_menu,
};
