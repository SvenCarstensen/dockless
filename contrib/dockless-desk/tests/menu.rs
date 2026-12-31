//! Integration test (harness=false): --background hides the window after the
//! first rendered frame, the tray stays visible, and the app's real menu event
//! handler restores the window. Frame-bounded plus watchdog: cannot hang.
use eframe::egui;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tray_icon::menu::MenuEvent;

fn preferences() -> Option<std::path::PathBuf> {
    None
}
#[allow(dead_code, unused_imports)]
#[path = "../src/i18n.rs"]
mod i18n;

#[path = "../src/status.rs"]
#[allow(dead_code)]
mod status;

#[derive(Clone)]
struct Flags {
    hidden_after_first_frame: Arc<AtomicBool>,
    tray_visible_while_hidden: Arc<AtomicBool>,
    restored_by_menu_event: Arc<AtomicBool>,
    event_forwarded: Arc<AtomicBool>,
    restored_persists: Arc<AtomicBool>,
}

struct MenuApp {
    status: status::Status,
    frames: u32,
    background: bool, // emulates --background
    flags: Flags,
}

fn winit_visible(frame: &eframe::Frame) -> Option<bool> {
    frame.winit_window().and_then(|w| w.is_visible())
}

impl eframe::App for MenuApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.frames += 1;
        self.status.update("Dockless");
        ui.label("Dockless Menü-Test");

        if self.frames == 2 {
            // Runs after frame 1 was fully rendered. eframe's post_rendering
            // calls window.set_visible(true) BEFORE processing
            // ViewportCommand::Visible(false), so only now is "hidden" guaranteed.
            self.flags
                .hidden_after_first_frame
                .store(winit_visible(frame) == Some(false), Ordering::SeqCst);
            // Tray icon must remain visible while the window is hidden.
            self.flags
                .tray_visible_while_hidden
                .store(self.status.visible(), Ordering::SeqCst);
            // Restore through the production handler installed by Status::install
            // (temporarily borrowed; re-installed afterwards).

            let handler =
                MenuEvent::set_event_handler(None).expect("Menü-Handler von Status::install()");
            handler(MenuEvent {
                id: "images".into(),
            });
            MenuEvent::set_event_handler(Some(handler));
            self.flags
                .restored_by_menu_event
                .store(winit_visible(frame) == Some(true), Ordering::SeqCst);
            self.flags.event_forwarded.store(
                self.status.events.try_recv().as_deref() == Ok("images"),
                Ordering::SeqCst,
            );
            self.background = false; // no further hide before frame 2's post_rendering
        }

        // --background: send the hide command on frame 1; eframe re-shows in
        // post_rendering and re-applies this command afterwards (net hidden).
        if self.frames == 1 {
            self.background = true;
        }
        if self.background {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        if self.frames >= 3 {
            // Restoration must survive frame 2's post_rendering; tray still there.
            self.flags.restored_persists.store(
                winit_visible(frame) == Some(true) && self.status.visible(),
                Ordering::SeqCst,
            );
            // Always close -> the event loop can never run forever.
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            ui.ctx().request_repaint();
        }
    }
}

fn main() {
    let flags = Flags {
        hidden_after_first_frame: Arc::new(AtomicBool::new(false)),
        tray_visible_while_hidden: Arc::new(AtomicBool::new(false)),
        restored_by_menu_event: Arc::new(AtomicBool::new(false)),
        event_forwarded: Arc::new(AtomicBool::new(false)),
        restored_persists: Arc::new(AtomicBool::new(false)),
    };

    // Watchdog: harness=false runs as its own process; exit hard if the GUI hangs.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(30));
        eprintln!("TIMEOUT: GUI-Test nach 30s nicht beendet");
        std::process::exit(101);
    });

    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Dockless Desk")
            .with_active(false)
            .with_visible(false)
            .with_inner_size([240.0, 120.0]),
        renderer: eframe::Renderer::Wgpu,
        run_and_return: true,
        ..Default::default()
    };
    let test_flags = flags.clone();
    let res = eframe::run_native(
        "Dockless Menü-Test",
        opts,
        Box::new(move |cc| {
            status::window_alpha(0.0);
            let status = status::Status::install(cc).map_err(|e| e.to_string())?;
            for lang in ["fr", "es", "de", "en"] {
                i18n::test_language(lang);
                status.refresh_language();
            }
            Ok(Box::new(MenuApp {
                status,
                frames: 0,
                background: false,
                flags: test_flags,
            }) as Box<dyn eframe::App>)
        }),
    );
    if let Err(e) = res {
        panic!("eframe-Fehler: {e}");
    }
    let f = |b: &AtomicBool| b.load(Ordering::SeqCst);
    assert!(
        f(&flags.hidden_after_first_frame),
        "Fenster nach dem ersten gerenderten Frame nicht verborgen (--background)"
    );
    assert!(
        f(&flags.tray_visible_while_hidden),
        "Tray-Menü bei verborgenem Fenster nicht sichtbar"
    );
    assert!(
        f(&flags.restored_by_menu_event),
        "Menü-Ereignis hat das Fenster nicht wiederhergestellt"
    );
    assert!(
        f(&flags.event_forwarded),
        "Menü-Ereignis nicht im Status-Kanal angekommen"
    );
    assert!(
        f(&flags.restored_persists),
        "Wiederhergestelltes Fenster/Tray am Ende nicht sichtbar"
    );
    println!(
        "OK: --background-Verstecken nach erstem Frame, Tray sichtbar, Menü-Ereignis stellt Fenster wieder her"
    );
}
