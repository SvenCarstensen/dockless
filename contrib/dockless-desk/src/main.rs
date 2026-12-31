#![forbid(unsafe_code)]
mod actions;
mod chart;
mod cli;
mod design;
mod details;
mod dialog;
mod engine;
mod i18n;
mod login;
mod model;
mod stats;
mod status;
mod validation;
mod views;

use actions::Action;
use design::*;
use eframe::egui::{self, *};
use engine::{Event, Snapshot, Worker};
use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Page {
    #[default]
    Containers,
    Images,
    Volumes,
    Networks,
    Settings,
}
impl Page {
    fn meta(self) -> (&'static str, I) {
        match self {
            Self::Containers => (crate::i18n::tr("Container (Plural)"), I::Cube),
            Self::Images => (crate::i18n::tr("Images"), I::Layers),
            Self::Volumes => (crate::i18n::tr("Volumes"), I::Disk),
            Self::Networks => (crate::i18n::tr("Netzwerke"), I::Net),
            Self::Settings => (crate::i18n::tr("Einstellungen"), I::Settings),
        }
    }
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Filter {
    #[default]
    All,
    Running,
    Other,
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    #[default]
    Overview,
    Logs,
    Resources,
}
struct Inspector {
    id: String,
    tab: Tab,
    details: Option<Box<details::Details>>,
    logs: Option<String>,
    loading: bool,
    log_loading: bool,
    error: Option<String>,
}
#[derive(Default)]
struct History {
    cpu: Vec<f32>,
    ram: Vec<f32>,
}
impl History {
    fn push(&mut self, cpu: f32, ram: u64) {
        for (v, sample) in [(&mut self.cpu, cpu), (&mut self.ram, ram as f32)] {
            if v.len() >= 40 {
                v.remove(0);
            }
            v.push(sample);
        }
    }
}
struct Desk {
    logo: TextureHandle,
    tray: Option<status::Status>,
    worker: Worker,
    events: Receiver<Event>,
    data: Arc<Snapshot>,
    error: Option<String>,
    busy: bool,
    pending: bool,
    ready: bool,
    next: Instant,
    seconds: u64,
    last: Option<Instant>,
    history: History,
    page: Page,
    query: String,
    filter: Filter,
    inspector: Option<Inspector>,
    dialog: Option<dialog::Dialog>,
    operation: Option<String>,
    toast: Option<(String, bool, Instant)>,
    hidden: bool,
    quit: bool,
}
fn preferences() -> Option<std::path::PathBuf> {
    Some(
        std::path::PathBuf::from(std::env::var_os("HOME")?)
            .join("Library/Application Support/Dockless Desk/interval"),
    )
}
const INTERVALS: [u64; 4] = [3, 5, 15, 0];
impl Desk {
    fn new(ctx: &Context, tray: Option<status::Status>) -> Self {
        fonts(ctx);
        let rgba = image::load_from_memory(include_bytes!("../assets/AppIcon.png"))
            .expect("AppIcon")
            .thumbnail(128, 128)
            .to_rgba8();
        let logo = ctx.load_texture(
            "Dockless",
            egui::ColorImage::from_rgba_unmultiplied([128, 128], &rgba),
            TextureOptions::LINEAR,
        );
        let (tx, events) = mpsc::channel();
        let seconds = preferences()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|s| s.parse().ok())
            .filter(|v| INTERVALS.contains(v))
            .unwrap_or(5);
        Self {
            logo,
            tray,
            worker: Worker {
                tx,
                ctx: ctx.clone(),
            },
            events,
            data: Arc::default(),
            error: None,
            busy: false,
            pending: false,
            ready: false,
            next: Instant::now(),
            seconds,
            last: None,
            history: History::default(),
            page: Page::default(),
            query: String::new(),
            filter: Filter::default(),
            inspector: None,
            dialog: None,
            operation: None,
            toast: None,
            hidden: false,
            quit: false,
        }
    }
    fn notify(&mut self, s: impl Into<String>, error: bool) {
        self.toast = Some((
            s.into(),
            error,
            Instant::now() + Duration::from_secs(if error { 12 } else { 4 }),
        ));
    }
    fn navigate(&mut self, page: Page) {
        self.page = page;
        self.query.clear();
        self.inspector = None;
        self.filter = Filter::All;
    }
    fn open_container(&mut self, id: String, tab: Tab) {
        self.inspector = Some(Inspector {
            id,
            tab,
            details: None,
            logs: None,
            loading: false,
            log_loading: false,
            error: None,
        });
        self.load_inspector();
    }
    fn load_inspector(&mut self) {
        if let Some(i) = &mut self.inspector {
            if !i.loading {
                i.loading = true;
                self.worker.inspect(i.id.clone());
            }
            if i.tab == Tab::Logs && !i.log_loading {
                i.log_loading = true;
                self.worker.logs(i.id.clone());
            }
        }
    }
    fn refresh(&mut self) {
        if self.busy {
            self.pending = true;
            return;
        }
        self.busy = true;
        self.worker.refresh();
        if !self.hidden {
            self.load_inspector();
        }
    }
    fn act(&mut self, action: Action) {
        if self.operation.is_some() {
            self.notify(crate::i18n::tr("Eine Aktion läuft bereits."), true);
            return;
        }
        if !self.ready || self.error.is_some() {
            self.notify(crate::i18n::tr("Kein aktiver Dockless-Dienst"), true);
            return;
        }
        if let Err(e) = action.args() {
            self.notify(e, true);
            return;
        }
        self.operation = Some(
            match action {
                Action::Pull(_) => crate::i18n::tr("Image wird geladen …"),
                Action::Run { .. } => crate::i18n::tr("Container wird erstellt …"),
                Action::Stop(_) => crate::i18n::tr("Container wird gestoppt …"),
                _ => crate::i18n::tr("Aktion wird ausgeführt …"),
            }
            .into(),
        );
        self.worker.execute(action);
    }
    fn receive(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Loaded(r) => {
                    self.busy = false;
                    match r {
                        Ok(data) => {
                            self.ready = true;
                            self.error = None;
                            self.last = Some(Instant::now());
                            if data.valid_stats() {
                                let (cpu, ram) = data.totals();
                                self.history.push(cpu, ram);
                            }
                            if let Some(i) = &self.inspector
                                && !data.containers.iter().any(|c| c.id == i.id)
                            {
                                self.inspector = None;
                            }
                            if let Some(t) = &self.tray {
                                t.update(&crate::localized!(
                                    "Dockless  ·  {} von {} aktiv",
                                    data.running(),
                                    data.containers.len()
                                ));
                            }
                            self.data = Arc::from(data);
                        }
                        Err(e) => {
                            self.error = Some(e);
                            if let Some(t) = &self.tray {
                                t.update(crate::i18n::tr("Dockless  ·  Nicht verbunden"));
                            }
                        }
                    }
                    self.schedule();
                    if std::mem::take(&mut self.pending) {
                        self.refresh();
                    }
                }
                Event::Done(outcome) => {
                    self.operation = None;
                    match outcome {
                        Ok(s) => {
                            if s == "Container erstellt" {
                                self.navigate(Page::Containers);
                            }
                            self.notify(crate::i18n::tr(s), false);
                        }
                        Err(e) => self.notify(e, true),
                    }
                    // A snapshot that was already running can predate the change.
                    if self.busy {
                        self.pending = true;
                    } else {
                        self.refresh();
                    }
                    self.load_inspector();
                }
                Event::Detail(id, r) => {
                    if let Some(i) = &mut self.inspector
                        && i.id == id
                    {
                        i.loading = false;
                        match r {
                            Ok(v) => {
                                i.details = Some(v);
                                i.error = None;
                            }
                            Err(e) => i.error = Some(e),
                        }
                    }
                }
                Event::Logs(id, r) => {
                    if let Some(i) = &mut self.inspector
                        && i.id == id
                    {
                        i.log_loading = false;
                        i.logs = Some(r.unwrap_or_else(|e| {
                            crate::localized!("Protokoll nicht verfügbar\n{e}", e)
                        }));
                    }
                }
            }
        }
    }
    fn schedule(&mut self) {
        let t = if self.seconds == 0 {
            86400
        } else if self.hidden {
            30
        } else {
            self.seconds
        };
        self.next = Instant::now() + Duration::from_secs(t);
    }
    fn save_interval(&mut self, t: u64) {
        self.seconds = t;
        self.schedule();
        if let Some(f) = preferences()
            && let Some(parent) = f.parent()
            && let Err(e) =
                std::fs::create_dir_all(parent).and_then(|_| std::fs::write(&f, t.to_string()))
        {
            self.notify(
                crate::localized!("Einstellung konnte nicht gespeichert werden. {e}", e),
                true,
            );
        }
    }
    fn tray_events(&mut self, ctx: &Context) {
        while let Some(key) = self.tray.as_ref().and_then(|s| s.events.try_recv().ok()) {
            if key == "quit" {
                self.quit = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
            let page = match key.as_str() {
                "containers" => Some(Page::Containers),
                "images" => Some(Page::Images),
                "volumes" => Some(Page::Volumes),
                "networks" => Some(Page::Networks),
                "settings" => Some(Page::Settings),
                _ => None,
            };
            if let Some(page) = page {
                self.dialog = None;
                self.navigate(page);
            }
            self.hidden = false;
            status::show(ctx);
            self.refresh();
        }
    }
}
impl eframe::App for Desk {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.tray_events(ctx);
        self.receive();
        if !self.busy
            && ((!self.ready && self.error.is_none())
                || (self.seconds != 0 && Instant::now() >= self.next))
        {
            self.refresh();
        }
        if !self.busy && self.seconds != 0 {
            ctx.request_repaint_after(self.next.saturating_duration_since(Instant::now()));
        }
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let close = ctx.input(|i| i.viewport().close_requested())
            || ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::W));
        if !self.quit && close && self.tray.as_ref().is_some_and(status::Status::visible) {
            self.hidden = true;
            self.schedule();
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        if self.hidden && !self.quit {
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            return;
        }
        if self.dialog.is_none() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::R)) {
                self.refresh();
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                if !self.query.is_empty() {
                    self.query.clear();
                } else {
                    self.inspector = None;
                }
            }
        }
        self.render(ui);
    }
}
fn main() -> eframe::Result {
    use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
    i18n::init();
    let background = std::env::args_os().any(|arg| arg == "--background");
    let options = eframe::NativeOptions {
        event_loop_builder: Some(Box::new(move |builder| {
            builder
                .with_activation_policy(ActivationPolicy::Accessory)
                .with_activate_ignoring_other_apps(!background);
        })),
        viewport: ViewportBuilder::default()
            .with_title("Dockless Desk")
            .with_active(!background)
            .with_visible(!background)
            .with_inner_size([1190., 760.])
            .with_min_inner_size([960., 620.])
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false),
        ..Default::default()
    };
    eframe::run_native(
        "Dockless Desk",
        options,
        Box::new(move |cc| {
            let tray =
                status::Status::install(cc).map_err(|e| std::io::Error::other(e.to_string()))?;
            let mut desk = Desk::new(&cc.egui_ctx, Some(tray));
            desk.hidden = background;
            if background {
                status::window_alpha(0.0);
            }
            Ok(Box::new(desk))
        }),
    )
}

#[cfg(test)]
mod ui_tests;
