use super::*;
use dialog::Dialog;
use model::Container;
use stats::bytes;

fn pct(n: f32) -> String {
    format!("{n:.1} %").replace('.', crate::i18n::decimal())
}
fn short(id: &str) -> String {
    id.trim_start_matches("sha256:").chars().take(12).collect()
}
fn state(v: &str) -> (&str, Color32, Color32) {
    match v {
        "running" => (crate::i18n::tr("Läuft"), GREEN, rgb(0xe4f8ef)),
        "paused" => (crate::i18n::tr("Pausiert"), rgb(0x9b6507), rgb(0xfff3d8)),
        "restarting" => (crate::i18n::tr("Neustart"), BLUE, SKY),
        "created" => (crate::i18n::tr("Erstellt"), SUB, rgb(0xeff2f7)),
        "exited" | "dead" => (crate::i18n::tr("Gestoppt"), SUB, rgb(0xeff2f7)),
        _ => (v, SUB, PALE),
    }
}
fn badge(p: &Painter, x: f32, y: f32, v: &str) {
    let (text, fg, bg) = state(v);
    let w = p.layout_no_wrap(text.into(), font(12., true), fg).size().x + 28.;
    box_fill(p, rect(x, y - 11., w, 22.), 11, bg);
    p.circle_filled(pos2(x + 11., y), 3., fg);
    label(p, x + 19., y, text, 12., fg, true);
}
fn tab(ui: &mut Ui, r: Rect, name: &str, active: bool) -> bool {
    let res = hit(ui, r, name);
    let p = ui.painter();
    if active {
        box_fill(p, r, 7, WHITE);
        border(p, r, 7, LINE);
    }
    center(
        p,
        r.center(),
        name,
        13.,
        if active {
            INK
        } else if res.hovered() {
            BLUE
        } else {
            SUB
        },
        true,
    );
    res.clicked()
}
fn blank(p: &Painter, r: Rect, ic: I, title: &str, subtitle: &str) {
    let c = r.center() - vec2(0., 19.);
    p.circle_filled(c, 24., SKY);
    icon(p, c, ic, 25., BLUE);
    center(p, c + vec2(0., 45.), title, 16., INK, true);
    center(p, c + vec2(0., 69.), subtitle, 13., SUB, false);
}
fn shown(s: &str) -> &str {
    if s.is_empty() { "—" } else { s }
}

impl Desk {
    pub fn render(&mut self, ui: &mut Ui) {
        let win = ui.max_rect();
        let sidebar = if win.width() < 1080. { 197. } else { 219. };
        let area = rect(
            win.left() + sidebar + 30.,
            win.top() + 39.,
            win.width() - sidebar - 60.,
            win.height() - 65.,
        );
        let p = ui.painter().clone();
        box_fill(&p, win, 0, rgb(0xfbfcfe));
        self.sidebar(
            ui,
            Rect::from_min_size(win.min, vec2(sidebar, win.height())),
        );
        let drag = ui.interact(
            rect(win.left() + 90., win.top(), win.width() - 90., 31.),
            ui.id().with("drag"),
            Sense::drag(),
        );
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if self.inspector.is_some() {
            self.detail_view(ui, area);
        } else {
            self.heading(ui, area);
            let mut body = area;
            body.min.y += 70.;
            if self.page == Page::Settings {
                self.settings(ui, body);
            } else if self.error.is_some() {
                let e = self.error.clone().unwrap_or_default();
                card(&p, body);
                blank(
                    &p,
                    body,
                    I::Drive,
                    crate::i18n::tr("Dockless ist nicht erreichbar"),
                    crate::i18n::tr("Prüfe den Dienst und den Datenspeicher."),
                );
                let msg = rect(
                    body.left() + 34.,
                    body.center().y + 70.,
                    body.width() - 68.,
                    60.,
                );
                fit(
                    &p,
                    msg.left(),
                    msg.center().y,
                    msg.width(),
                    &e,
                    13.,
                    RED,
                    false,
                );
                ui.interact(msg, ui.id().with("error"), Sense::hover())
                    .on_hover_text(e);
                if button(
                    ui,
                    Rect::from_center_size(body.center() + vec2(0., 145.), vec2(171., 36.)),
                    Some(I::Refresh),
                    crate::i18n::tr("Erneut versuchen"),
                    BLUE,
                ) {
                    self.refresh();
                }
            } else if !self.ready {
                blank(
                    &p,
                    body,
                    I::Cube,
                    crate::i18n::tr("Verbinde mit Dockless …"),
                    crate::i18n::tr("Lokale Ressourcen werden geladen."),
                );
            } else {
                if self.page == Page::Containers {
                    self.summary(ui, body);
                    body.min.y += 149.;
                }
                self.table(ui, body);
            }
        }
        if let Some((_, _, until)) = &self.toast
            && *until <= Instant::now()
        {
            self.toast = None;
        }
        let notice = self
            .operation
            .clone()
            .map(|s| (s, false))
            .or_else(|| self.toast.as_ref().map(|(s, e, _)| (s.clone(), *e)));
        if let Some((s, e)) = notice {
            let width = (p.layout_no_wrap(s.clone(), font(14., true), WHITE).size().x + 81.)
                .clamp(240., area.width());
            let r = rect(area.right() - width, area.bottom() - 49., width, 46.);
            let mut overlay = zone(ui, r, "notice");
            let g = overlay.painter();
            box_fill(g, r, 11, if e { rgb(0x9b273a) } else { INK });
            icon(
                g,
                r.left_center() + vec2(21., 0.),
                if self.operation.is_some() {
                    I::Refresh
                } else if e {
                    I::Close
                } else {
                    I::Check
                },
                18.,
                WHITE,
            );
            fit(
                g,
                r.left() + 39.,
                r.center().y,
                r.width() - 75.,
                &s,
                14.,
                WHITE,
                true,
            );
            if self.operation.is_none() {
                if ib(
                    &mut overlay,
                    rect(r.right() - 33., r.top() + 9., 27., 27.),
                    I::Close,
                    crate::i18n::tr("Schließen"),
                    WHITE,
                ) {
                    self.toast = None;
                }
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            }
            ui.interact(
                r.shrink2(vec2(32., 0.)),
                ui.id().with("message"),
                Sense::hover(),
            )
            .on_hover_text(s);
        }
        self.show_dialog(ui.ctx());
    }
    fn sidebar(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().clone();
        box_fill(&p, r, 0, rgb(0xeff3f9));
        p.vline(r.right(), r.y_range(), Stroke::new(1., LINE));
        p.image(
            self.logo.id(),
            rect(r.left() + 15., r.top() + 37., 48., 48.),
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            WHITE,
        );
        label(
            &p,
            r.left() + 68.,
            r.top() + 60.,
            "Dockless Desk",
            17.,
            INK,
            true,
        );
        label(
            &p,
            r.left() + 23.,
            r.top() + 117.,
            crate::i18n::tr("VERWALTUNG"),
            11.,
            SUB,
            true,
        );
        let counts = [
            self.data.containers.len(),
            self.data.images.len(),
            self.data.volumes.len(),
            self.data.networks.len(),
        ];
        for (i, page) in [
            Page::Containers,
            Page::Images,
            Page::Volumes,
            Page::Networks,
            Page::Settings,
        ]
        .into_iter()
        .enumerate()
        {
            let y = if page == Page::Settings {
                r.bottom() - 151.
            } else {
                r.top() + 137. + i as f32 * 46.
            };
            let b = rect(r.left() + 12., y, r.width() - 24., 40.);
            let res = hit(ui, b, page);
            let active = self.page == page;
            let col = if active { BLUE } else { rgb(0x41536d) };
            if active {
                box_fill(&p, b, 9, rgb(0xdce9ff));
            } else if res.hovered() {
                box_fill(&p, b, 9, rgb(0xe6ecf5));
            }
            let (s, ic) = page.meta();
            icon(&p, b.left_center() + vec2(21., 0.), ic, 19., col);
            label(&p, b.left() + 40., b.center().y, s, 14.5, col, true);
            if self.ready && i < 4 {
                center(
                    &p,
                    b.right_center() - vec2(19., 0.),
                    &counts[i].to_string(),
                    12.,
                    if active { BLUE } else { SUB },
                    true,
                );
            }
            if res.clicked() {
                self.navigate(page);
            }
        }
        rule(&p, r.left() + 20., r.bottom() - 95., r.width() - 40.);
        let y = r.bottom() - 58.;
        let (txt, col) = if self.error.is_some() {
            (crate::i18n::tr("Nicht verbunden"), RED)
        } else if self.ready {
            (crate::i18n::tr("Verbunden"), GREEN)
        } else {
            (crate::i18n::tr("Verbinde …"), SUB)
        };
        p.circle_filled(pos2(r.left() + 31., y), 8., col.gamma_multiply(0.13));
        p.circle_filled(pos2(r.left() + 31., y), 4., col);
        label(&p, r.left() + 49., y, "Dockless", 14., INK, true);
        label(&p, r.left() + 49., y + 21., txt, 13., col, false);
    }
    fn heading(&mut self, ui: &mut Ui, r: Rect) {
        let (x, y) = (r.left(), r.top() + 21.);
        let p = ui.painter().clone();
        label(&p, x, y, self.page.meta().0, 29., INK, true);
        let (s, ic) = match self.page {
            Page::Containers => (crate::i18n::tr("Neuer Container"), I::Plus),
            Page::Images => (crate::i18n::tr("Image laden"), I::Down),
            Page::Volumes => (crate::i18n::tr("Neues Volume"), I::Plus),
            Page::Networks => (crate::i18n::tr("Neues Netzwerk"), I::Plus),
            Page::Settings => ("", I::Settings),
        };
        let right = r.right() - if s.is_empty() { 0. } else { 211. };
        let status = if self.busy {
            crate::i18n::tr("Aktualisiere …").to_owned()
        } else if let Some(at) = self.last {
            let secs = at.elapsed().as_secs();
            if secs <= 5 {
                crate::i18n::tr("Gerade aktualisiert").to_owned()
            } else {
                crate::localized!("Vor {secs} s aktualisiert", secs)
            }
        } else {
            String::new()
        };
        p.text(
            pos2(right - 49., y),
            Align2::RIGHT_CENTER,
            status,
            font(12.5, false),
            SUB,
        );
        if ib(
            ui,
            rect(right - 37., y - 17., 34., 34.),
            I::Refresh,
            crate::i18n::tr("Aktualisieren  ⌘R"),
            SUB,
        ) {
            self.refresh();
        }
        if !s.is_empty()
            && self.ready
            && self.error.is_none()
            && button(
                ui,
                rect(r.right() - 196., y - 19., 196., 38.),
                Some(ic),
                s,
                BLUE,
            )
        {
            self.dialog = Some(match self.page {
                Page::Containers => Dialog::run(String::new()),
                Page::Images => Dialog::new(
                    Action::Pull(String::new()),
                    s,
                    crate::i18n::tr("Laden"),
                    crate::i18n::tr("Ein Image aus einer Registry laden."),
                ),
                Page::Volumes => Dialog::new(
                    Action::NewVolume(String::new()),
                    s,
                    crate::i18n::tr("Erstellen"),
                    crate::i18n::tr("Das Volume wird im Datenspeicher von Dockless angelegt."),
                ),
                Page::Networks => Dialog::new(
                    Action::NewNetwork(String::new()),
                    s,
                    crate::i18n::tr("Erstellen"),
                    crate::i18n::tr("Erstellt ein lokales Bridge-Netzwerk."),
                ),
                _ => return,
            });
        }
    }
    fn summary(&self, ui: &mut Ui, r: Rect) {
        let p = ui.painter();
        let data = &self.data;
        let (cpu, ram) = data.totals();
        let active = data.running();
        let n = data.containers.len();
        let w = (r.width() - 32.) / 3.;
        let series = [&self.history.cpu, &self.history.ram];
        for (i, (ic, title, color)) in [
            (I::Cube, crate::i18n::tr("Aktive Container"), GREEN),
            (I::Cpu, crate::i18n::tr("CPU-Auslastung"), BLUE),
            (I::Memory, crate::i18n::tr("Arbeitsspeicher"), PURPLE),
        ]
        .into_iter()
        .enumerate()
        {
            let b = rect(r.left() + i as f32 * (w + 16.), r.top(), w, 125.);
            card(p, b);
            let (x, y) = (b.left() + 17., b.top());
            icon(p, pos2(x + 8., y + 25.), ic, 17., color);
            label(p, x + 25., y + 25., title, 13.5, SUB, true);
            let val = if i != 0 && !data.valid_stats() {
                "—".into()
            } else {
                match i {
                    0 => active.to_string(),
                    1 => pct(cpu),
                    _ => bytes(ram),
                }
            };
            label(
                p,
                x,
                y + 64.,
                &val,
                if w < 250. { 22. } else { 25. },
                INK,
                true,
            );
            let sub = match i {
                0 => crate::localized!("{} insgesamt", n),
                1 => crate::localized!("{} CPU-Kerne", data.info.cpus),
                _ => crate::localized!("von {}", bytes(data.info.memory)),
            };
            label(p, x, y + 99., &sub, 12.5, SUB, false);
            if i == 0 {
                let c = pos2(b.right() - 43., y + 69.);
                p.circle_stroke(c, 23., Stroke::new(6., rgb(0xe9eff5)));
                let fraction = active as f32 / n.max(1) as f32;
                if active > 0 {
                    let pts = (0..=72)
                        .map(|k| {
                            c + Vec2::angled(
                                std::f32::consts::TAU * (fraction * k as f32 / 72. - 0.25),
                            ) * 23.
                        })
                        .collect();
                    p.add(Shape::line(pts, Stroke::new(6., rgb(0x18ad86))));
                }
                center(p, c, &format!("{:.0}%", fraction * 100.), 11., INK, true);
            } else {
                let graph = rect(b.right() - w * 0.34, y + 52., w * 0.34 - 17., 43.);
                for l in [0., 0.5, 1.] {
                    rule(
                        p,
                        graph.left(),
                        graph.top() + graph.height() * l,
                        graph.width(),
                    );
                }
                if data.valid_stats() {
                    chart::spark(
                        p,
                        graph,
                        series[i - 1],
                        color,
                        if i == 1 { 1. } else { 1024. * 1024. },
                    );
                }
                if let Some(e) = &data.stats_error {
                    ui.interact(b, ui.id().with(i), Sense::hover())
                        .on_hover_text(e);
                }
            }
        }
    }
}

enum Row<'a> {
    C(&'a Container),
    Image(&'a model::Image),
    Volume(&'a model::Volume),
    Network(&'a model::Network),
}
impl Row<'_> {
    fn matches(&self, text: &str, filter: Filter) -> bool {
        let matches = |v: &str| v.to_lowercase().contains(text);
        match self {
            Row::C(c) => {
                let status =
                    filter == Filter::All || (filter == Filter::Running) == (c.state == "running");
                status
                    && [
                        &c.name,
                        &c.image,
                        &c.ports,
                        &c.id,
                        &c.networks,
                        c.project().unwrap_or(""),
                        state(&c.state).0,
                    ]
                    .iter()
                    .any(|v| matches(v))
            }
            Row::Image(v) => matches(&v.reference()) || matches(&v.id),
            Row::Volume(v) => matches(&v.name) || matches(&v.mountpoint),
            Row::Network(v) => matches(&v.name) || matches(&v.driver) || matches(&v.id),
        }
    }
}
impl Desk {
    fn table(&mut self, ui: &mut Ui, r: Rect) {
        let data = self.data.clone();
        let p = ui.painter().clone();
        let (x, y, w) = (r.left(), r.top(), r.width());
        let search = rect(r.right() - 238., y, 238., 34.);
        box_fill(&p, search, 8, WHITE);
        let id = ui.id().with("search");
        let focused = ui.memory(|m| m.has_focus(id));
        border(&p, search, 8, if focused { BLUE } else { LINE });
        icon(
            &p,
            search.left_center() + vec2(17., 0.),
            I::Search,
            16.,
            SUB,
        );
        let input = ui.place(
            rect(search.left() + 31., y + 8., 178., 18.),
            TextEdit::singleline(&mut self.query)
                .id(id)
                .hint_text(crate::i18n::tr("Suchen …"))
                .font(FontId::proportional(14.))
                .frame(Frame::NONE)
                .char_limit(180),
        );
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            input.request_focus();
        }
        if !self.query.is_empty()
            && ib(
                ui,
                rect(search.right() - 29., y + 4., 26., 26.),
                I::Close,
                crate::i18n::tr("Suche löschen"),
                SUB,
            )
        {
            self.query.clear();
        }
        if self.page == Page::Containers {
            let choices = [
                (Filter::All, crate::i18n::tr("Alle"), 55.),
                (Filter::Running, crate::i18n::tr("Laufend"), 83.),
                (Filter::Other, crate::i18n::tr("Inaktiv"), 77.),
            ];
            box_fill(&p, rect(x, y, 221., 34.), 9, rgb(0xeef2f8));
            let mut dx = x + 3.;
            for (f, s, width) in choices {
                if tab(ui, rect(dx, y + 3., width, 28.), s, self.filter == f) {
                    self.filter = f;
                }
                dx += width;
            }
        }
        let query = self.query.trim().to_lowercase();
        let rows: Vec<_> = match self.page {
            Page::Containers => data.containers.iter().map(Row::C).collect(),
            Page::Images => data.images.iter().map(Row::Image).collect(),
            Page::Volumes => data.volumes.iter().map(Row::Volume).collect(),
            Page::Networks => data.networks.iter().map(Row::Network).collect(),
            _ => return,
        };
        let empty = rows.is_empty();
        let rows: Vec<_> = rows
            .into_iter()
            .filter(|row| row.matches(&query, self.filter))
            .collect();
        if self.page != Page::Containers {
            label(
                &p,
                x,
                y + 17.,
                &crate::localized!("{} Einträge", rows.len()),
                14.,
                SUB,
                false,
            );
        }
        let table = rect(x, y + 48., w, r.height() - 48.);
        card(&p, table);
        let cols: &[(f32, &str)] = match self.page {
            Page::Containers => &[
                (18., crate::i18n::tr("Name / Image")),
                (w * 0.32, crate::i18n::tr("Status")),
                (w * 0.47, crate::i18n::tr("Ports")),
                (w * 0.62, "CPU"),
                (w * 0.72, "RAM"),
            ],
            Page::Images => &[
                (18., crate::i18n::tr("Repository / Tag")),
                (w * 0.39, crate::i18n::tr("Image-ID")),
                (w * 0.59, crate::i18n::tr("Größe")),
                (w * 0.72, crate::i18n::tr("Erstellt")),
            ],
            Page::Volumes => &[
                (18., crate::i18n::tr("Volume")),
                (w * 0.34, crate::i18n::tr("Treiber")),
                (w * 0.49, crate::i18n::tr("Speicherort")),
            ],
            Page::Networks => &[
                (18., crate::i18n::tr("Netzwerk")),
                (w * 0.34, crate::i18n::tr("Treiber")),
                (w * 0.52, crate::i18n::tr("Bereich")),
                (w * 0.68, crate::i18n::tr("Netzwerk-ID")),
            ],
            _ => return,
        };
        let head = table.top();
        box_fill(&p, rect(x + 1., head + 1., w - 2., 39.), 12, PALE);
        box_fill(&p, rect(x + 1., head + 20., w - 2., 20.), 0, PALE);
        for &(dx, s) in cols {
            label(&p, x + dx, head + 21., s, 12.5, SUB, true);
        }
        p.text(
            pos2(r.right() - 19., head + 21.),
            Align2::RIGHT_CENTER,
            crate::i18n::tr("Aktionen"),
            font(12.5, true),
            SUB,
        );
        rule(&p, x, head + 40., w);
        let body = rect(x + 1., head + 41., w - 2., table.height() - 44.);
        if rows.is_empty() {
            let (msg, tip) = if !empty {
                (
                    crate::i18n::tr("Keine Treffer"),
                    crate::i18n::tr("Ändere den Filter oder den Suchbegriff."),
                )
            } else {
                match self.page {
                    Page::Containers => (
                        crate::i18n::tr("Noch keine Container"),
                        crate::i18n::tr("Erstelle einen Container aus einem Image."),
                    ),
                    Page::Images => (
                        crate::i18n::tr("Noch keine Images"),
                        crate::i18n::tr("Lade dein erstes Image aus einer Registry."),
                    ),
                    Page::Volumes => (
                        crate::i18n::tr("Noch keine Volumes"),
                        crate::i18n::tr("Lege ein Volume für persistente Daten an."),
                    ),
                    _ => (
                        crate::i18n::tr("Noch keine Netzwerke"),
                        crate::i18n::tr("Erstelle ein lokales Netzwerk."),
                    ),
                }
            };
            blank(&p, body, self.page.meta().1, msg, tip);
            return;
        }
        let mut list = zone(ui, body, ("list", self.page, self.filter));
        list.spacing_mut().item_spacing.y = 0.;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(&mut list, 67., rows.len(), |ui, range| {
                for n in range {
                    let (r, _) = ui.allocate_exact_size(vec2(body.width(), 67.), Sense::hover());
                    let mut row_ui = zone(ui, r, ("row", n));
                    let p = row_ui.painter().clone();
                    if row_ui.rect_contains_pointer(r) {
                        box_fill(&p, r, 5, rgb(0xf6faff));
                    }
                    if n > 0 {
                        rule(&p, r.left(), r.top(), r.width());
                    }
                    let at = r.center().y;
                    let right = r.right() - 12.;
                    let (ic, col, bg) = match self.page {
                        Page::Containers => (I::Cube, BLUE, SKY),
                        Page::Images => (I::Layers, PURPLE, rgb(0xf1edff)),
                        Page::Volumes => (I::Disk, GREEN, rgb(0xe8f8f2)),
                        _ => (I::Net, BLUE, SKY),
                    };
                    box_fill(&p, rect(x + 16., at - 17., 34., 34.), 9, bg);
                    icon(&p, pos2(x + 33., at), ic, 19., col);
                    let primary = |name: &str, sub: &str| {
                        let width = cols[1].0 - 72.;
                        fit(
                            &p,
                            x + 61.,
                            at - if sub.is_empty() { 0. } else { 10. },
                            width,
                            name,
                            14.,
                            INK,
                            true,
                        );
                        if !sub.is_empty() {
                            fit(&p, x + 61., at + 11., width, sub, 12., SUB, false);
                        }
                    };
                    let mut action = |index: usize, ic: I, title: &str, col: Color32| {
                        ib(
                            &mut row_ui,
                            rect(right - 30. - 31. * index as f32, at - 15., 30., 30.),
                            ic,
                            title,
                            col,
                        )
                    };
                    match &rows[n] {
                        Row::C(c) => {
                            primary(&c.name, &c.image);
                            badge(&p, x + w * 0.32, at, &c.state);
                            let ports = c
                                .ports
                                .replace("127.0.0.1:", "")
                                .replace("0.0.0.0:", "")
                                .replace("->", ":")
                                .replace("/tcp", "");
                            fit(
                                &p,
                                x + w * 0.47,
                                at,
                                0.145 * w - 7.,
                                shown(&ports),
                                13.,
                                if c.ports.is_empty() { SUB } else { BLUE },
                                false,
                            );
                            let m = data.metric(&c.id);
                            let cpu = m.map(|s| pct(s.cpu as f32)).unwrap_or_else(|| "—".into());
                            let ram = m.map(|s| bytes(s.ram)).unwrap_or_else(|| "—".into());
                            fit(&p, x + w * 0.62, at, 0.1 * w - 7., &cpu, 13., INK, false);
                            fit(&p, x + w * 0.72, at, 0.28 * w - 109., &ram, 13., INK, false);
                            match c.state.as_str() {
                                "running" | "restarting" => {
                                    if action(2, I::Stop, crate::i18n::tr("Stoppen"), SUB) {
                                        self.act(Action::Stop(c.id.clone()));
                                    }
                                    if action(1, I::Refresh, crate::i18n::tr("Neu starten"), SUB) {
                                        self.act(Action::Restart(c.id.clone()));
                                    }
                                }
                                "paused" => {
                                    if action(1, I::Play, crate::i18n::tr("Fortsetzen"), GREEN) {
                                        self.act(Action::Resume(c.id.clone()));
                                    }
                                }
                                _ => {
                                    if action(2, I::Play, crate::i18n::tr("Starten"), GREEN) {
                                        self.act(Action::Start(c.id.clone()));
                                    }
                                    if action(1, I::Trash, crate::i18n::tr("Entfernen"), RED) {
                                        self.dialog = Some(Dialog::delete(
                                            Action::Remove(c.id.clone()),
                                            &c.name,
                                            crate::i18n::tr("Container"),
                                        ));
                                    }
                                }
                            }
                            let more = action(0, I::Next, crate::i18n::tr("Details anzeigen"), SUB);
                            let select = hit(
                                &mut row_ui,
                                rect(r.left(), r.top(), r.width() - 110., r.height()),
                                &c.id,
                            )
                            .on_hover_text(format!("{}\n{}\n{}", c.name, c.image, c.ports));
                            if more || select.clicked() {
                                self.open_container(c.id.clone(), Tab::Overview);
                            }
                        }
                        Row::Image(v) => {
                            primary(&v.repository, &v.tag);
                            label(&p, x + w * 0.39, at, &short(&v.id), 13., SUB, false);
                            fit(
                                &p,
                                x + w * 0.59,
                                at,
                                w * 0.13 - 6.,
                                &v.size,
                                13.,
                                INK,
                                false,
                            );
                            let date = v.created.split_whitespace().next().unwrap_or("");
                            fit(&p, x + w * 0.72, at, w * 0.28 - 89., date, 13., SUB, false);
                            if action(1, I::Play, crate::i18n::tr("Container erstellen"), GREEN) {
                                self.dialog = Some(Dialog::run(v.reference()));
                            }
                            if action(0, I::Trash, crate::i18n::tr("Image entfernen"), RED) {
                                self.dialog = Some(Dialog::delete(
                                    Action::RemoveImage(v.reference()),
                                    &v.reference(),
                                    crate::i18n::tr("Image"),
                                ));
                            }
                            if hit(
                                &mut row_ui,
                                rect(x + 3., at - 29., w - 94., 58.),
                                "copy-ref",
                            )
                            .on_hover_text(crate::localized!("{} kopieren", v.reference()))
                            .clicked()
                            {
                                ui.ctx().copy_text(v.reference());
                                self.notify(crate::i18n::tr("Image-Name kopiert"), false);
                            }
                        }
                        Row::Volume(v) => {
                            primary(&v.name, "");
                            label(&p, x + w * 0.34, at, &v.driver, 13., SUB, false);
                            fit(
                                &p,
                                x + w * 0.49,
                                at,
                                w * 0.51 - 87.,
                                shown(&v.mountpoint),
                                13.,
                                SUB,
                                false,
                            );
                            if action(1, I::Copy, crate::i18n::tr("Pfad kopieren"), SUB) {
                                ui.ctx().copy_text(v.mountpoint.clone());
                                self.notify(crate::i18n::tr("Pfad kopiert"), false);
                            }
                            if action(0, I::Trash, crate::i18n::tr("Volume entfernen"), RED) {
                                self.dialog = Some(Dialog::delete(
                                    Action::RemoveVolume(v.name.clone()),
                                    &v.name,
                                    crate::i18n::tr("Volume"),
                                ));
                            }
                            row_ui
                                .interact(
                                    rect(x, at - 28., w - 86., 56.),
                                    row_ui.id().with("tooltip"),
                                    Sense::hover(),
                                )
                                .on_hover_text(format!("{}\n{}", v.name, v.mountpoint));
                        }
                        Row::Network(v) => {
                            primary(&v.name, "");
                            label(&p, x + w * 0.34, at, &v.driver, 13., INK, false);
                            label(&p, x + w * 0.52, at, &v.scope, 13., SUB, false);
                            label(&p, x + w * 0.68, at, &short(&v.id), 13., SUB, false);
                            if !matches!(v.name.as_str(), "host" | "bridge" | "none")
                                && action(0, I::Trash, crate::i18n::tr("Netzwerk entfernen"), RED)
                            {
                                self.dialog = Some(Dialog::delete(
                                    Action::RemoveNetwork(v.id.clone()),
                                    &v.name,
                                    crate::i18n::tr("Netzwerk"),
                                ));
                            }
                        }
                    }
                }
            });
    }
}

fn kv(ui: &mut Ui, key: &str, val: &str) {
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(vec2(164., 21.), Layout::top_down(Align::Min), |ui| {
            ui.set_min_width(164.);
            ui.label(RichText::new(key).size(14.).color(SUB));
        });
        ui.add(
            Label::new(RichText::new(shown(val)).size(14.).color(INK))
                .wrap()
                .selectable(true),
        );
    });
    ui.add_space(4.);
}
fn section(ui: &mut Ui, name: &str) {
    ui.label(RichText::new(name).font(font(16., true)).color(INK));
    ui.add_space(6.);
}
impl Desk {
    fn settings(&mut self, ui: &mut Ui, r: Rect) {
        let data = &self.data;
        let p = ui.painter().clone();
        let top = rect(r.left(), r.top(), r.width(), 245.);
        card(&p, top);
        let mut u = zone(ui, top.shrink(23.), "service");
        section(&mut u, crate::i18n::tr("Lokaler Dienst"));
        kv(
            &mut u,
            crate::i18n::tr("Docker-API"),
            &format!("Dockless  ·  {}", data.info.version),
        );
        kv(
            &mut u,
            crate::i18n::tr("Prozessor"),
            &crate::localized!("Apple Silicon  ·  {} Kerne", data.info.cpus),
        );
        kv(
            &mut u,
            crate::i18n::tr("Arbeitsspeicher"),
            &bytes(data.info.memory),
        );
        kv(
            &mut u,
            crate::i18n::tr("Socket"),
            cli::docker_host()
                .unwrap_or_default()
                .trim_start_matches("unix://"),
        );
        kv(&mut u, crate::i18n::tr("Datenordner"), &data.info.root);
        if self.ready
            && self.error.is_none()
            && !data.info.root.is_empty()
            && button(
                ui,
                rect(top.right() - 208., top.top() + 15., 185., 34.),
                Some(I::Folder),
                crate::i18n::tr("Im Finder anzeigen"),
                WHITE,
            )
            && let Err(e) = std::process::Command::new("/usr/bin/open")
                .args(["--", &data.info.root])
                .spawn()
        {
            self.notify(e.to_string(), true);
        }
        let bottom = rect(r.left(), top.bottom() + 18., r.width(), 200.);
        card(&p, bottom);
        let mut u = zone(ui, bottom.shrink(23.), "settings");
        section(&mut u, crate::i18n::tr("Automatische Aktualisierung"));
        let choices = rect(r.left() + 23., bottom.top() + 54., 454., 35.);
        box_fill(&p, choices, 10, PALE);
        for (i, s) in INTERVALS.iter().copied().enumerate() {
            let name = if s == 0 {
                crate::i18n::tr("Manuell").into()
            } else {
                crate::localized!("Alle {s} s", s)
            };
            if tab(
                ui,
                rect(
                    choices.left() + 3. + 112. * i as f32,
                    choices.top() + 3.,
                    112.,
                    29.,
                ),
                &name,
                s == self.seconds,
            ) {
                self.save_interval(s);
            }
        }
        let mut enabled = login::enabled();
        let launch = rect(choices.left(), bottom.top() + 102., 455., 25.);
        let mut launch_ui = zone(ui, launch, "launch-at-login");
        if launch_ui
            .add(egui::Checkbox::new(
                &mut enabled,
                RichText::new(i18n::tr("Bei Anmeldung im Hintergrund starten"))
                    .color(INK)
                    .size(14.),
            ))
            .changed()
        {
            match login::set(enabled) {
                Ok(()) => self.notify(
                    if enabled {
                        i18n::tr("Anmeldestart aktiviert")
                    } else {
                        i18n::tr("Anmeldestart deaktiviert")
                    },
                    false,
                ),
                Err(e) => self.notify(e, true),
            }
        }
        let languages = rect(choices.left() + 100., bottom.top() + 143., 406., 35.);
        label(
            &p,
            choices.left(),
            languages.center().y,
            i18n::tr("Sprache"),
            14.,
            INK,
            true,
        );
        box_fill(&p, languages, 10, PALE);
        for (i, (_, name)) in i18n::LANGUAGES.iter().enumerate() {
            let item = rect(
                languages.left() + 3. + 100. * i as f32,
                languages.top() + 3.,
                100.,
                29.,
            );
            if tab(ui, item, name, i18n::current() == i) && i18n::current() != i {
                match i18n::select(i) {
                    Ok(()) => {
                        self.toast = None;
                        if let Some(tray) = &self.tray {
                            tray.refresh_language();
                        }
                        self.refresh();
                        ui.ctx().request_repaint();
                    }
                    Err(e) => self.notify(e, true),
                }
            }
        }
        label(
            &p,
            r.left(),
            bottom.bottom() + 17.,
            concat!("Dockless Desk   ·   ", env!("CARGO_PKG_VERSION")),
            12.,
            SUB,
            false,
        );
    }
    fn detail_view(&mut self, ui: &mut Ui, r: Rect) {
        let Some(inspector) = self.inspector.as_ref() else {
            return;
        };
        let data = self.data.clone();
        let Some(c) = data.containers.iter().find(|c| c.id == inspector.id) else {
            return;
        };
        let p = ui.painter().clone();
        let (x, y, right) = (r.left(), r.top(), r.right());
        if ib(
            ui,
            rect(x, y + 3., 31., 32.),
            I::Back,
            crate::i18n::tr("Zurück zu den Containern"),
            SUB,
        ) {
            self.inspector = None;
            return;
        }
        fit(
            &p,
            x + 39.,
            y + 19.,
            r.width() - 388.,
            &c.name,
            25.,
            INK,
            true,
        );
        fit(
            &p,
            x + 40.,
            y + 47.,
            r.width() - 197.,
            &c.image,
            14.,
            SUB,
            false,
        );
        badge(&p, right - 323., y + 18., &c.state);
        let status = c.state.as_str();
        if status == "running" {
            if ib(
                ui,
                rect(right - 217., y + 2., 31., 31.),
                I::Pause,
                crate::i18n::tr("Pausieren"),
                SUB,
            ) {
                self.act(Action::Pause(c.id.clone()));
            }
            if ib(
                ui,
                rect(right - 179., y + 2., 31., 31.),
                I::Refresh,
                crate::i18n::tr("Neu starten"),
                SUB,
            ) {
                self.act(Action::Restart(c.id.clone()));
            }
            if button(
                ui,
                rect(right - 137., y, 137., 36.),
                Some(I::Stop),
                crate::i18n::tr("Stoppen"),
                WHITE,
            ) {
                self.act(Action::Stop(c.id.clone()));
            }
        } else if status == "paused" {
            if button(
                ui,
                rect(right - 137., y, 137., 36.),
                Some(I::Play),
                crate::i18n::tr("Fortsetzen"),
                BLUE,
            ) {
                self.act(Action::Resume(c.id.clone()));
            }
        } else {
            if ib(
                ui,
                rect(right - 179., y + 2., 31., 31.),
                I::Trash,
                crate::i18n::tr("Entfernen"),
                RED,
            ) {
                self.dialog = Some(Dialog::delete(
                    Action::Remove(c.id.clone()),
                    &c.name,
                    crate::i18n::tr("Container"),
                ));
            }
            if button(
                ui,
                rect(right - 137., y, 137., 36.),
                Some(I::Play),
                crate::i18n::tr("Starten"),
                BLUE,
            ) {
                self.act(Action::Start(c.id.clone()));
            }
        }
        let i = self.inspector.as_mut().unwrap();
        let mut changed = false;
        for (n, (t, name, ic)) in [
            (Tab::Overview, crate::i18n::tr("Übersicht"), I::Cube),
            (Tab::Logs, crate::i18n::tr("Protokoll"), I::Logs),
            (Tab::Resources, crate::i18n::tr("Ressourcen"), I::Sliders),
        ]
        .into_iter()
        .enumerate()
        {
            let tx = x + n as f32 * 143.;
            let res = hit(ui, rect(tx, y + 75., 136., 43.), name);
            if res.clicked() {
                i.tab = t;
                changed = true;
            }
            let col = if i.tab == t { BLUE } else { SUB };
            icon(&p, pos2(tx + 17., y + 95.), ic, 17., col);
            label(&p, tx + 35., y + 95., name, 14., col, true);
            if i.tab == t {
                box_fill(&p, rect(tx, y + 114., 133., 3.), 1, BLUE);
            }
        }
        if changed {
            self.load_inspector();
        }
        if ib(
            ui,
            rect(right - 35., y + 79., 33., 33.),
            I::Refresh,
            crate::i18n::tr("Neu laden"),
            SUB,
        ) {
            self.refresh();
        }
        let i = self.inspector.as_ref().unwrap();
        let area = rect(x, y + 131., r.width(), r.height() - 131.);
        let logs = i.tab == Tab::Logs;
        if logs {
            box_fill(&p, area, 12, rgb(0x142137));
            label(
                &p,
                x + 18.,
                area.top() + 22.,
                crate::i18n::tr("Letzte 300 Zeilen"),
                13.,
                rgb(0xadc2e4),
                true,
            );
            let text = i
                .logs
                .as_deref()
                .unwrap_or(crate::i18n::tr("Lade Protokoll …"));
            if ib(
                ui,
                rect(right - 46., area.top() + 6., 32., 32.),
                I::Copy,
                crate::i18n::tr("Protokoll kopieren"),
                WHITE,
            ) {
                ui.ctx().copy_text(text.to_owned());
            }
            let mut u = zone(
                ui,
                Rect::from_min_max(area.min + vec2(17., 44.), area.max - vec2(17., 17.)),
                ("logs", &c.id),
            );
            ScrollArea::both().stick_to_bottom(true).show(&mut u, |ui| {
                ui.add(
                    Label::new(
                        RichText::new(if text.is_empty() {
                            crate::i18n::tr("Keine Protokolleinträge")
                        } else {
                            text
                        })
                        .monospace()
                        .size(13.)
                        .color(rgb(0xd4e7fd)),
                    )
                    .selectable(true)
                    .extend(),
                );
            });
            return;
        }
        card(&p, area);
        if let Some(e) = &i.error {
            fit(
                &p,
                x + 22.,
                area.top() + 30.,
                area.width() - 44.,
                e,
                14.,
                RED,
                false,
            );
            return;
        }
        let Some(d) = &i.details else {
            blank(&p, area, I::Cube, crate::i18n::tr("Lade Details …"), "");
            return;
        };
        let mut u = zone(ui, area.shrink(23.), ("details", &c.id, i.tab as u8));
        if i.tab == Tab::Resources {
            if button(
                ui,
                rect(right - 191., area.top() + 14., 172., 35.),
                Some(I::Sliders),
                crate::i18n::tr("Limits anpassen"),
                BLUE,
            ) {
                self.dialog = Some(Dialog::new(
                    Action::Limits {
                        id: c.id.clone(),
                        cpu: String::new(),
                        ram: String::new(),
                    },
                    crate::i18n::tr("Limits anpassen"),
                    crate::i18n::tr("Übernehmen"),
                    crate::i18n::tr(
                        "Leere Felder bleiben unverändert. CPU 0 hebt das CPU-Limit auf. Ein RAM-Limit unter dem aktuellen Verbrauch kann den Container beenden.",
                    ),
                ));
            }
            ScrollArea::vertical().show(&mut u, |ui| {
                section(ui, crate::i18n::tr("Ressourcenlimits"));
                kv(
                    ui,
                    crate::i18n::tr("CPU-Kerne"),
                    &if d.cpus > 0. {
                        d.cpus.to_string().replace('.', crate::i18n::decimal())
                    } else {
                        crate::i18n::tr("Unbegrenzt").into()
                    },
                );
                kv(
                    ui,
                    crate::i18n::tr("Arbeitsspeicher"),
                    &if d.memory > 0 {
                        bytes(d.memory)
                    } else {
                        crate::i18n::tr("Kein eigenes Limit").into()
                    },
                );
                kv(
                    ui,
                    crate::i18n::tr("RAM überschritten"),
                    if d.oom {
                        crate::i18n::tr("Ja")
                    } else {
                        crate::i18n::tr("Nein")
                    },
                );
                ui.add_space(8.);
                section(ui, crate::i18n::tr("Aktuelle Nutzung"));
                if let Some(s) = data.metric(&c.id) {
                    kv(
                        ui,
                        "CPU",
                        &crate::localized!("{}   (100 % je Kern)", pct(s.cpu as f32)),
                    );
                    kv(ui, "RAM", &format!("{} / {}", bytes(s.ram), bytes(s.limit)));
                    kv(ui, crate::i18n::tr("Netzwerk"), &s.net);
                    kv(ui, crate::i18n::tr("Datenträger"), &s.io);
                    kv(ui, crate::i18n::tr("Prozesse"), &s.pids);
                } else {
                    ui.label(crate::i18n::tr("Keine aktuellen Messwerte verfügbar."));
                }
            });
        } else {
            ScrollArea::vertical().show(&mut u, |ui| {
                section(ui, crate::i18n::tr("Containerdetails"));
                kv(ui, "ID", &c.id);
                if let Some(project) = c.project() {
                    kv(ui, crate::i18n::tr("Compose-Projekt"), project);
                }
                kv(ui, crate::i18n::tr("Status"), &c.status);
                kv(ui, crate::i18n::tr("Plattform"), &d.platform);
                kv(
                    ui,
                    crate::i18n::tr("Erstellt"),
                    if d.created == "-" {
                        &c.created
                    } else {
                        &d.created
                    },
                );
                kv(ui, crate::i18n::tr("Letzter Start"), &d.started);
                kv(
                    ui,
                    crate::i18n::tr("Neustartregel"),
                    match d.restart.as_str() {
                        "no" => crate::i18n::tr("Nie"),
                        "always" => crate::i18n::tr("Immer"),
                        "on-failure" => crate::i18n::tr("Bei Fehler"),
                        "unless-stopped" => crate::i18n::tr("Außer bei manuellem Stopp"),
                        s => s,
                    },
                );
                if status == "exited" {
                    kv(ui, crate::i18n::tr("Exit-Code"), &d.exit.to_string());
                }
                ui.add_space(6.);
                section(ui, crate::i18n::tr("Verbindungen und Speicher"));
                kv(ui, crate::i18n::tr("Ports"), &d.ports.join("\n"));
                kv(ui, crate::i18n::tr("Netzwerke"), &d.networks.join("\n"));
                kv(ui, crate::i18n::tr("Mounts"), &d.mounts.join("\n"));
            });
        }
    }
}
