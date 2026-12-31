use eframe::{CreationContext, egui};
use std::sync::{
    Arc,
    mpsc::{self, Receiver},
};
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

pub struct Status {
    icon: TrayIcon,
    info: MenuItem,
    items: Vec<(MenuItem, &'static str)>,
    pub events: Receiver<String>,
}
impl Status {
    pub fn install(cc: &CreationContext<'_>) -> Result<Self, Box<dyn std::error::Error>> {
        let rgba = image::load_from_memory(include_bytes!("../assets/Menu.png"))?.into_rgba8();
        let (w, h) = rgba.dimensions();
        let icon = Icon::from_rgba(rgba.into_raw(), w, h)?;
        let menu = Menu::new();
        let info = MenuItem::new(crate::i18n::tr("Verbinde mit Dockless …"), false, None);
        let items: Vec<_> = [
            ("open", "Dockless Desk öffnen"),
            ("containers", "Container (Plural)"),
            ("images", "Images"),
            ("volumes", "Volumes"),
            ("networks", "Netzwerke"),
            ("settings", "Einstellungen …"),
            ("quit", "Dockless Desk beenden"),
        ]
        .into_iter()
        .map(|(id, key)| (MenuItem::with_id(id, crate::i18n::tr(key), true, None), key))
        .collect();
        menu.append(&info)?;
        menu.append(&PredefinedMenuItem::separator())?;
        for (item, _) in &items {
            if item.id().0 == "settings" {
                menu.append(&PredefinedMenuItem::separator())?;
            }
            menu.append(item)?;
        }
        let tray = TrayIconBuilder::new()
            .with_icon_templated(icon)
            .with_tooltip("Dockless Desk")
            .with_menu(Box::new(menu))
            .build()?;
        let (tx, events) = mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        let win = cc.winit_window().cloned();
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            let id = event.id.0;
            let _ = tx.send(id.clone());
            // Wake the native window even when egui has no visible viewport.
            if let Some(window) = &win
                && id != "quit"
            {
                window_alpha(1.0);
                window.set_visible(true);
                window.set_minimized(false);
                window.focus_window();
            }
            ctx.request_repaint();
        })));
        Ok(Self {
            icon: tray,
            info,
            items,
            events,
        })
    }
    pub fn refresh_language(&self) {
        self.info
            .set_text(crate::i18n::tr("Verbinde mit Dockless …"));
        for (item, key) in &self.items {
            item.set_text(crate::i18n::tr(key));
        }
    }
    pub fn visible(&self) -> bool {
        self.icon.icon_is_template()
            && self
                .icon
                .ns_status_item()
                .is_some_and(|item| item.isVisible())
    }
    pub fn update(&self, label: &str) {
        if self.info.text() != label {
            self.info.set_text(label);
        }
    }
}
impl Drop for Status {
    fn drop(&mut self) {
        MenuEvent::set_event_handler(None);
    }
}
pub fn show(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
}

// eframe briefly orders its window front on the first frame, even when
// started in the background. Keep it transparent until a menu action.
pub fn window_alpha(value: f64) {
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        let windows = objc2_app_kit::NSApplication::sharedApplication(mtm).windows();
        for index in 0..windows.count() {
            let window = windows.objectAtIndex(index);
            if window.title().to_string() == "Dockless Desk" {
                window.setAlphaValue(value);
            }
        }
    }
}
