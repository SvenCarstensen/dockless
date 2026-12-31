use super::*;

fn raw_input_for(w: f32, h: f32) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, h))),
        ..Default::default()
    }
}

fn synth_snapshot() -> Snapshot {
    let mut s = Snapshot::default();
    s.containers.push(model::Container {
        id: "abc123def456".into(),
        name: "webserver".into(),
        image: "nginx:latest".into(),
        state: "running".into(),
        ..Default::default()
    });
    s.images.push(model::Image::default());
    s.volumes.push(model::Volume::default());
    s.networks.push(model::Network::default());
    s
}

fn new_test_desk(ctx: &egui::Context, snap: Snapshot) -> Desk {
    let mut desk = Desk::new(ctx, None);
    desk.ready = true;
    desk.data = Arc::new(snap);
    desk
}

fn frame_shapes(desk: &mut Desk, ctx: &egui::Context, w: f32, h: f32) -> usize {
    ctx.run_ui(raw_input_for(w, h), |ui| desk.render(ui))
        .shapes
        .len()
}

#[test]
fn alle_seiten_rendern_shapes_in_beiden_groessen() {
    for (w, h) in [(960.0, 620.0), (1280.0, 800.0)] {
        let ctx = egui::Context::default();
        let mut desk = new_test_desk(&ctx, synth_snapshot());
        for language in ["fr", "en", "es", "de"] {
            i18n::test_language(language);
            for seite in [
                Page::Containers,
                Page::Images,
                Page::Volumes,
                Page::Networks,
                Page::Settings,
            ] {
                desk.navigate(seite);
                assert!(
                    frame_shapes(&mut desk, &ctx, w, h) > 0,
                    "Keine Shapes bei {w}x{h}"
                );
            }
        }
    }
}

#[test]
fn leere_daten_rendern_bei_minimalgroesse() {
    let ctx = egui::Context::default();
    let mut desk = new_test_desk(&ctx, Snapshot::default());
    desk.navigate(Page::Containers);
    assert!(frame_shapes(&mut desk, &ctx, 960.0, 620.0) > 0);
}

#[test]
fn dialog_rendert_ueber_seite() {
    let ctx = egui::Context::default();
    let mut desk = new_test_desk(&ctx, synth_snapshot());
    desk.dialog = Some(dialog::Dialog::run(String::new()));
    assert!(frame_shapes(&mut desk, &ctx, 1280.0, 800.0) > 0);
}

#[test]
fn historie_stoppt_bei_40_eintraegen() {
    let mut h = History::default();
    for i in 0..45_u64 {
        h.push(i as f32, i * 1024);
    }
    assert_eq!(h.cpu.len(), 40);
    assert_eq!(h.ram.len(), 40);
}

#[test]
fn veraltete_details_aendern_keine_andere_auswahl() {
    let ctx = egui::Context::default();
    let mut desk = new_test_desk(&ctx, synth_snapshot());
    desk.inspector = Some(Inspector {
        id: "abc123def456".into(),
        tab: Tab::Logs,
        details: None,
        logs: None,
        loading: true,
        log_loading: true,
        error: None,
    });
    desk.worker
        .tx
        .send(Event::Logs("000000000000".into(), Ok("alt".into())))
        .unwrap();
    desk.worker
        .tx
        .send(Event::Detail("000000000000".into(), Ok(Box::default())))
        .unwrap();
    desk.receive();
    let current = desk.inspector.unwrap();
    assert!(current.logs.is_none() && current.details.is_none());
    assert!(current.loading && current.log_loading);
}

#[test]
fn settings_labels_translated_across_four_languages_while_service_offline() {
    let ctx = egui::Context::default();
    let mut desk = new_test_desk(&ctx, synth_snapshot());

    // Service offline: no live data available on the Settings page.
    desk.ready = false;
    desk.page = Page::Settings;

    let cases: [(&str, &str); 4] = [
        ("en", "Language"),
        ("de", "Sprache"),
        ("es", "Idioma"),
        ("fr", "Langue"),
    ];

    for (code, expected) in cases {
        crate::i18n::test_language(code);

        // Warm-up frame so fonts/layout settle after the language switch.
        let _ = ctx.run_ui(raw_input_for(960.0, 620.0), |ui| desk.render(ui));

        let out = ctx.run_ui(raw_input_for(960.0, 620.0), |ui| desk.render(ui));

        // Inspect emitted text shapes from the frame output.
        let texts: Vec<String> = out
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(ts) => Some(ts.galley.text().to_owned()),
                _ => None,
            })
            .collect();

        assert!(
            texts.iter().any(|t| t.trim() == expected),
            "language {code}: settings label {expected:?} not rendered; texts = {texts:?}"
        );
    }

    // Restore default language for other tests.
    crate::i18n::test_language("de");
}
