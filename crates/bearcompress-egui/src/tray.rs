use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum TrayAction {
    Show,
    Quit,
}

pub struct TrayHandle {
    _icon: TrayIcon,
    show_id: MenuId,
    quit_id: MenuId,
    show_item: MenuItem,
    quit_item: MenuItem,
    rage: bool,
}

impl TrayHandle {
    pub fn new(lang: crate::i18n::Language) -> Option<Self> {
        let icon = build_icon(false)?;

        let show_id = MenuId::new("tray_show");
        let quit_id = MenuId::new("tray_quit");

        let show_item = MenuItem::with_id(
            show_id.clone(),
            crate::i18n::t(lang, "tray.show", &[]),
            true,
            None,
        );
        let quit_item = MenuItem::with_id(
            quit_id.clone(),
            crate::i18n::t(lang, "tray.quit", &[]),
            true,
            None,
        );
        let menu = Menu::with_items(&[&show_item, &quit_item]).ok()?;

        let icon_handle = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip(crate::i18n::t(lang, "tray.tooltip", &[]))
            .with_icon(icon)
            .build()
            .ok()?;

        Some(Self {
            _icon: icon_handle,
            show_id,
            quit_id,
            show_item,
            quit_item,
            rage: false,
        })
    }

    pub fn set_rage_icon(&mut self, rage: bool) {
        if self.rage == rage {
            return;
        }
        if let Some(icon) = build_icon(rage) {
            let _ = self._icon.set_icon(Some(icon));
            self.rage = rage;
        }
    }

    pub fn set_language(&self, lang: crate::i18n::Language) {
        self.show_item
            .set_text(crate::i18n::t(lang, "tray.show", &[]));
        self.quit_item
            .set_text(crate::i18n::t(lang, "tray.quit", &[]));
        let _ = self
            ._icon
            .set_tooltip(Some(crate::i18n::t(lang, "tray.tooltip", &[])));
    }

    pub fn set_tooltip(&self, text: &str) {
        let _ = self._icon.set_tooltip(Some(text.to_owned()));
    }

    pub fn poll(&self) -> Option<TrayAction> {
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.show_id {
                return Some(TrayAction::Show);
            }
            if event.id == self.quit_id {
                return Some(TrayAction::Quit);
            }
        }

        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: tray_icon::MouseButton::Left,
                button_state: tray_icon::MouseButtonState::Up,
                ..
            } = event
            {
                return Some(TrayAction::Show);
            }
        }

        None
    }
}

fn build_icon(rage: bool) -> Option<Icon> {
    let (rgba, width, height) = crate::glass::icon_rgba(rage)?;
    Icon::from_rgba(rgba, width, height).ok()
}
