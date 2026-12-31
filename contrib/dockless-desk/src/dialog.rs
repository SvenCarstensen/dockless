use super::*;

pub struct Dialog {
    pub action: Action,
    title: String,
    confirm: &'static str,
    destructive: bool,
    help: String,
    error: String,
}
impl Dialog {
    pub fn new(
        action: Action,
        title: impl Into<String>,
        confirm: &'static str,
        help: impl Into<String>,
    ) -> Self {
        Self {
            action,
            title: title.into(),
            confirm,
            destructive: false,
            help: help.into(),
            error: String::new(),
        }
    }
    pub fn delete(action: Action, name: &str, kind: &str) -> Self {
        let help = match action {
            Action::RemoveVolume(_) => {
                crate::i18n::tr("Alle im Volume gespeicherten Daten werden dauerhaft gelöscht.")
            }
            Action::Remove(_) => crate::i18n::tr(
                "Die beschreibbare Containerschicht geht verloren. Benannte Volumes bleiben erhalten.",
            ),
            _ => crate::i18n::tr("Dieser Vorgang lässt sich nicht rückgängig machen."),
        };
        let mut d = Self::new(
            action,
            crate::localized!("{kind} entfernen?", kind),
            crate::i18n::tr("Entfernen"),
            format!("„{name}“\n\n{help}"),
        );
        d.destructive = true;
        d
    }
    pub fn run(image: String) -> Self {
        Self::new(
            Action::Run {
                image,
                name: String::new(),
                port: String::new(),
                cpu: String::new(),
                ram: String::new(),
            },
            crate::i18n::tr("Neuer Container"),
            crate::i18n::tr("Starten"),
            crate::i18n::tr(
                "Fehlende Images werden geladen. Freigegebene Ports sind nur auf diesem Mac erreichbar.",
            ),
        )
    }
}
fn field(ui: &mut Ui, title: &str, hint: &str, value: &mut String) {
    ui.label(RichText::new(title).font(font(13., true)).color(INK));
    ui.add(
        TextEdit::singleline(value)
            .id_salt(title)
            .hint_text(hint.to_owned())
            .char_limit(512)
            .font(FontId::proportional(14.))
            .desired_width(f32::INFINITY)
            .frame(
                Frame::NONE
                    .corner_radius(7)
                    .fill(PALE)
                    .stroke(Stroke::new(1., LINE))
                    .inner_margin(Margin::symmetric(10, 9)),
            ),
    );
}
fn resources(ui: &mut Ui, cpu: &mut String, ram: &mut String, edit: bool) {
    ui.columns(2, |cols| {
        field(
            &mut cols[0],
            crate::i18n::tr("CPU-Kerne"),
            if edit {
                crate::i18n::tr("Unverändert")
            } else {
                crate::i18n::tr("z. B. 0,5")
            },
            cpu,
        );
        field(
            &mut cols[1],
            crate::i18n::tr("RAM in MiB"),
            if edit {
                crate::i18n::tr("Unverändert")
            } else {
                crate::i18n::tr("z. B. 512")
            },
            ram,
        );
    });
}
impl Desk {
    pub fn show_dialog(&mut self, ctx: &Context) {
        let Some(mut d) = self.dialog.take() else {
            return;
        };
        let mut send = false;
        let mut cancel = false;
        let modal = Modal::new(Id::new("edit"))
            .backdrop_color(Color32::from_rgba_unmultiplied(13, 27, 55, 90))
            .frame(
                Frame::window(&ctx.global_style())
                    .inner_margin(24)
                    .corner_radius(16)
                    .fill(WHITE)
                    .stroke(Stroke::NONE),
            )
            .show(ctx, |ui| {
                ui.set_width(410.);
                ui.label(RichText::new(&d.title).font(font(21., true)).color(INK));
                ui.add_space(2.);
                ui.label(RichText::new(&d.help).size(14.).color(SUB));
                ui.add_space(6.);
                match &mut d.action {
                    Action::Run {
                        image,
                        name,
                        port,
                        cpu,
                        ram,
                    } => {
                        field(ui, crate::i18n::tr("Image"), "nginx:alpine", image);
                        field(
                            ui,
                            crate::i18n::tr("Name (optional)"),
                            crate::i18n::tr("Automatisch vergeben"),
                            name,
                        );
                        field(ui, crate::i18n::tr("Port (optional)"), "8080:80", port);
                        resources(ui, cpu, ram, false);
                    }
                    Action::Pull(img) => {
                        field(ui, crate::i18n::tr("Name und Tag"), "alpine:3.22", img)
                    }
                    Action::NewVolume(s) => field(ui, crate::i18n::tr("Name"), "app-data", s),
                    Action::NewNetwork(s) => field(ui, crate::i18n::tr("Name"), "app-net", s),
                    Action::Limits { cpu, ram, .. } => resources(ui, cpu, ram, true),
                    _ => {}
                }
                if !d.error.is_empty() {
                    ui.colored_label(RED, &d.error);
                }
                ui.add_space(9.);
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 37.), Sense::hover());
                cancel = button(
                    ui,
                    rect(r.right() - 238., r.top(), 108., 37.),
                    None,
                    crate::i18n::tr("Abbrechen"),
                    WHITE,
                );
                send = button(
                    ui,
                    rect(r.right() - 120., r.top(), 120., 37.),
                    None,
                    d.confirm,
                    if d.destructive { RED } else { BLUE },
                );
            });
        if cancel || modal.should_close() {
            return;
        }
        if send {
            let result = d.action.args().and_then(|_| {
                if let Action::Run { cpu, .. } | Action::Limits { cpu, .. } = &d.action
                    && cpu
                        .trim()
                        .replace(',', ".")
                        .parse::<f64>()
                        .unwrap_or_default()
                        > self.data.info.cpus as f64
                {
                    return Err(crate::localized!(
                        "Dieser Mac hat {} CPU-Kerne.",
                        self.data.info.cpus
                    ));
                }
                if let Action::Limits { ram, .. } = &d.action
                    && ram.trim() == "0"
                {
                    return Err(crate::i18n::tr(
                        "Für RAM 6 bis 16384 MiB eingeben oder das Feld leer lassen.",
                    )
                    .into());
                }
                if self.operation.is_some() {
                    return Err(crate::i18n::tr("Eine andere Aktion läuft noch.").into());
                }
                Ok(())
            });
            match result {
                Ok(()) => {
                    self.act(d.action);
                    return;
                }
                Err(e) => d.error = e,
            }
        }
        self.dialog = Some(d);
    }
}
