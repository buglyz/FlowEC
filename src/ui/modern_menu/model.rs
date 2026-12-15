//! Pure data model for the modern layered cascading popup menu.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuIndicator {
    None,
    Check(bool),
    Radio(bool),
}

impl MenuIndicator {
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Check(true) | Self::Radio(true))
    }
}

#[derive(Debug, Clone)]
pub enum MenuAction {
    Command(u32),
    Submenu(Vec<MenuItem>),
    Header,
    Separator,
}

#[derive(Debug, Clone)]
pub struct MenuItem {
    pub label: String,
    pub meta: String,
    pub indicator: MenuIndicator,
    pub accent: bool,
    pub external_arrow: bool,
    pub bold: bool,
    pub enabled: bool,
    pub action: MenuAction,
}

impl MenuItem {
    pub fn command(id: u32, label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            meta: String::new(),
            indicator: MenuIndicator::None,
            accent: false,
            external_arrow: false,
            bold: false,
            enabled: true,
            action: MenuAction::Command(id),
        }
    }

    pub fn submenu(label: impl Into<String>, children: Vec<MenuItem>) -> Self {
        Self {
            label: label.into(),
            meta: String::new(),
            indicator: MenuIndicator::None,
            accent: false,
            external_arrow: false,
            bold: false,
            enabled: true,
            action: MenuAction::Submenu(children),
        }
    }

    pub fn header(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            meta: String::new(),
            indicator: MenuIndicator::None,
            accent: false,
            external_arrow: false,
            bold: false,
            enabled: false,
            action: MenuAction::Header,
        }
    }

    pub fn separator() -> Self {
        Self {
            label: String::new(),
            meta: String::new(),
            indicator: MenuIndicator::None,
            accent: false,
            external_arrow: false,
            bold: false,
            enabled: false,
            action: MenuAction::Separator,
        }
    }

    pub fn with_meta(mut self, meta: impl Into<String>) -> Self {
        self.meta = meta.into();
        self
    }

    pub fn with_check(mut self, checked: bool) -> Self {
        self.indicator = MenuIndicator::Check(checked);
        self
    }

    pub fn with_radio(mut self, selected: bool) -> Self {
        self.indicator = MenuIndicator::Radio(selected);
        self
    }

    pub fn with_accent(mut self, accent: bool) -> Self {
        self.accent = accent;
        self
    }

    pub fn with_external_arrow(mut self, external_arrow: bool) -> Self {
        self.external_arrow = external_arrow;
        self
    }

    pub fn with_bold(mut self, bold: bool) -> Self {
        self.bold = bold;
        self
    }

    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn is_interactive(&self) -> bool {
        self.enabled && matches!(self.action, MenuAction::Command(_) | MenuAction::Submenu(_))
    }

    pub fn has_submenu(&self) -> bool {
        matches!(self.action, MenuAction::Submenu(_))
    }

    pub fn submenu_items(&self) -> Option<&[MenuItem]> {
        match &self.action {
            MenuAction::Submenu(items) => Some(items.as_slice()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MenuIndicator, MenuItem};

    #[test]
    fn menu_item_builders_set_flags_cleanly() {
        let item = MenuItem::command(100, "平衡")
            .with_radio(true)
            .with_meta("45%")
            .with_accent(true)
            .with_external_arrow(true);
        assert!(item.is_interactive());
        assert_eq!(item.indicator, MenuIndicator::Radio(true));
        assert!(item.indicator.is_active());
        assert_eq!(item.meta, "45%");
        assert!(item.accent);
        assert!(item.external_arrow);
        assert!(!MenuItem::separator().is_interactive());
        assert!(!MenuItem::header("状态").is_interactive());
    }
}
