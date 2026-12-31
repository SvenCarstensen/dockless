use eframe::egui::*;
use std::sync::Arc;

pub const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
pub const INK: Color32 = rgb(0x19283e);
pub const SUB: Color32 = rgb(0x60718b);
pub const LINE: Color32 = rgb(0xe0e6ef);
pub const BLUE: Color32 = rgb(0x2165e8);
pub const SKY: Color32 = rgb(0xeaf2ff);
pub const GREEN: Color32 = rgb(0x07835f);
pub const RED: Color32 = rgb(0xcf3c4b);
pub const WHITE: Color32 = Color32::WHITE;
pub const PURPLE: Color32 = rgb(0x8155d9);
pub const PALE: Color32 = rgb(0xf6f8fc);
pub fn fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    let mut fallback = defs.families[&FontFamily::Proportional].clone();
    if let Ok(data) = std::fs::read("/System/Library/Fonts/Apple Symbols.ttf") {
        defs.font_data
            .insert("symbols".into(), Arc::new(FontData::from_owned(data)));
        fallback.push("symbols".into());
    }
    let font = std::fs::read("/System/Library/Fonts/HelveticaNeue.ttc").ok();
    for (name, index) in [("regular", 0), ("medium", 10), ("bold", 1)] {
        let mut names = fallback.clone();
        if let Some(data) = &font {
            let mut f = FontData::from_owned(data.clone());
            f.index = index;
            defs.font_data.insert(name.into(), Arc::new(f));
            names.insert(0, name.into());
        }
        let family = if index == 0 {
            FontFamily::Proportional
        } else {
            FontFamily::Name(name.into())
        };
        defs.families.insert(family, names);
    }
    ctx.set_fonts(defs);
    ctx.set_visuals(Visuals::light());
    ctx.global_style_mut(|style| {
        style.visuals.selection.bg_fill = rgb(0xc5ddff);
        style.visuals.override_text_color = Some(INK);
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, BLUE);
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BLUE);
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(14.));
        style.spacing.item_spacing = vec2(8., 8.);
        style.spacing.scroll.floating = true;
    });
}
pub fn font(size: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(
            size,
            FontFamily::Name(if size >= 18. {
                "bold".into()
            } else {
                "medium".into()
            }),
        )
    } else {
        FontId::proportional(size)
    }
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn label(p: &Painter, x: f32, y: f32, s: &str, size: f32, color: Color32, bold: bool) {
    p.text(pos2(x, y), Align2::LEFT_CENTER, s, font(size, bold), color);
}
pub fn center(p: &Painter, c: Pos2, s: &str, size: f32, col: Color32, bold: bool) {
    p.text(c, Align2::CENTER_CENTER, s, font(size, bold), col);
}
#[allow(clippy::too_many_arguments)]
pub fn fit(p: &Painter, x: f32, y: f32, w: f32, s: &str, size: f32, color: Color32, bold: bool) {
    if w < 7. {
        return;
    }
    let mut job = text::LayoutJob::simple_singleline(s.to_owned(), font(size, bold), color);
    job.wrap = text::TextWrapping::truncate_at_width(w);
    let g = p.layout_job(job);
    p.galley(pos2(x, y - 0.5 * g.size().y), g, color);
}
pub fn box_fill(p: &Painter, r: Rect, radius: u8, color: Color32) {
    p.rect_filled(r, radius, color);
}
pub fn border(p: &Painter, r: Rect, radius: u8, col: Color32) {
    p.rect_stroke(r, radius, Stroke::new(1., col), StrokeKind::Inside);
}
pub fn card(p: &Painter, r: Rect) {
    box_fill(
        p,
        r.translate(vec2(0., 2.)),
        13,
        Color32::from_black_alpha(4),
    );
    box_fill(p, r, 13, WHITE);
    border(p, r, 13, LINE);
}
pub fn rule(p: &Painter, x: f32, y: f32, w: f32) {
    p.hline(x..=x + w, y, Stroke::new(1., LINE));
}
pub fn zone(ui: &mut Ui, r: Rect, salt: impl std::hash::Hash + std::fmt::Debug) -> Ui {
    let mut z = ui.new_child(
        UiBuilder::new()
            .id_salt(salt)
            .max_rect(r)
            .layout(Layout::top_down(Align::Min)),
    );
    z.set_clip_rect(r.intersect(ui.clip_rect()));
    z
}
pub fn hit(ui: &mut Ui, r: Rect, id: impl std::hash::Hash + std::fmt::Debug) -> Response {
    ui.interact(r, ui.id().with(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum I {
    Cube,
    Layers,
    Disk,
    Net,
    Settings,
    Plus,
    Refresh,
    Search,
    Play,
    Stop,
    Pause,
    Trash,
    Next,
    Back,
    Copy,
    Down,
    Logs,
    Cpu,
    Memory,
    Close,
    Check,
    Drive,
    Sliders,
    Folder,
}
pub fn icon(p: &Painter, c: Pos2, i: I, size: f32, color: Color32) {
    let k = size / 24.;
    let pt = |x: f32, y: f32| c + vec2(x - 12., y - 12.) * k;
    let st = Stroke::new((1.85 * k).max(1.3), color);
    let line = |a: &[(f32, f32)]| {
        p.add(Shape::line(a.iter().map(|(x, y)| pt(*x, *y)).collect(), st));
    };
    let circle = |x, y, r| {
        p.circle_stroke(pt(x, y), k * r, st);
    };
    let bx = |x, y, w, h| {
        p.rect_stroke(
            Rect::from_min_size(pt(x, y), vec2(w, h) * k),
            2,
            st,
            StrokeKind::Middle,
        );
    };
    use I::*;
    match i {
        Cube => {
            line(&[
                (12., 1.5),
                (21., 6.5),
                (21., 17.5),
                (12., 22.5),
                (3., 17.5),
                (3., 6.5),
                (12., 1.5),
            ]);
            line(&[(3., 6.5), (12., 12.), (21., 6.5)]);
            line(&[(12., 12.), (12., 22.)]);
            line(&[(7.5, 4.), (16.5, 9.)]);
        }
        Layers => {
            line(&[(12., 2.), (22., 7.5), (12., 13.), (2., 7.5), (12., 2.)]);
            for y in [12., 16.5] {
                line(&[(2., y), (12., y + 5.5), (22., y)]);
            }
        }
        Disk => {
            for y in [6., 17.] {
                let points = (0..=32)
                    .map(|a| {
                        let v = std::f32::consts::TAU * a as f32 / 32.;
                        pt(12. + 8.5 * v.cos(), y + 3.6 * v.sin())
                    })
                    .collect();
                p.add(Shape::line(points, st));
            }
            for x in [3.5, 20.5] {
                line(&[(x, 6.), (x, 17.)]);
            }
        }
        Net => {
            bx(9., 2., 6., 6.);
            bx(2., 16., 6., 6.);
            bx(16., 16., 6., 6.);
            line(&[(12., 8.), (12., 12.)]);
            line(&[(5., 16.), (5., 12.), (19., 12.), (19., 16.)]);
        }
        Plus => {
            line(&[(4., 12.), (20., 12.)]);
            line(&[(12., 4.), (12., 20.)]);
        }
        Close => {
            line(&[(5., 5.), (19., 19.)]);
            line(&[(5., 19.), (19., 5.)]);
        }
        Refresh => {
            // The arc continues along its tangent to the corner of the arrow.
            let end = 7. * std::f32::consts::FRAC_PI_4;
            let mut points: Vec<_> = (0..=40)
                .map(|a| {
                    let v = 0.48 + (end - 0.48) * a as f32 / 40.;
                    pt(11.7 + 8.6 * v.cos(), 12.2 + 8.6 * v.sin())
                })
                .collect();
            p.circle_filled(points[0], st.width / 2., color);
            points.push(pt(20.8, 9.1));
            p.add(Shape::line(points, st));
            line(&[(14.5, 9.1), (20.8, 9.1), (20.8, 2.8)]);
            for point in [pt(14.5, 9.1), pt(20.8, 2.8)] {
                p.circle_filled(point, st.width / 2., color);
            }
        }
        Search => {
            circle(10., 10., 7.);
            line(&[(15., 15.), (21.5, 21.5)]);
        }
        Play => {
            p.add(Shape::convex_polygon(
                vec![pt(6., 3.), pt(21., 12.), pt(6., 21.)],
                color,
                Stroke::NONE,
            ));
        }
        Stop => box_fill(p, Rect::from_two_pos(pt(4., 4.), pt(20., 20.)), 2, color),
        Pause => {
            for x in [5., 14.] {
                box_fill(p, Rect::from_two_pos(pt(x, 4.), pt(x + 5., 20.)), 1, color);
            }
        }
        Trash => {
            line(&[(5., 6.), (6.5, 21.), (17.5, 21.), (19., 6.)]);
            line(&[(2., 6.), (22., 6.)]);
            line(&[(9., 5.), (9., 2.5), (15., 2.5), (15., 5.)]);
            for x in [10., 14.] {
                line(&[(x, 9.), (x, 17.)]);
            }
        }
        Next => line(&[(9., 5.), (16., 12.), (9., 19.)]),
        Back => line(&[(15., 5.), (8., 12.), (15., 19.)]),
        Copy => {
            bx(8., 8., 13., 13.);
            line(&[(4., 15.), (3., 15.), (3., 3.), (15., 3.), (15., 5.)]);
        }
        Down => {
            line(&[(12., 2.), (12., 16.)]);
            line(&[(6., 10.), (12., 16.), (18., 10.)]);
            line(&[(3., 16.), (3., 21.), (21., 21.), (21., 16.)]);
        }
        Logs => {
            bx(2., 3., 20., 18.);
            line(&[(6., 8.), (10., 12.), (6., 16.)]);
            line(&[(12., 16.), (17., 16.)]);
        }
        Cpu => {
            bx(5., 5., 14., 14.);
            bx(9., 9., 6., 6.);
            for x in [8., 12., 16.] {
                for (a, b) in [(1., 5.), (19., 23.)] {
                    line(&[(a, x), (b, x)]);
                    line(&[(x, a), (x, b)]);
                }
            }
        }
        Memory => {
            bx(2., 5., 20., 13.);
            for x in [6., 10., 14., 18.] {
                line(&[(x, 9.), (x, 14.)]);
                line(&[(x, 18.), (x, 21.)]);
            }
        }
        Drive => {
            bx(2., 12., 20., 8.);
            line(&[(2., 13.), (6., 4.), (18., 4.), (22., 13.)]);
            circle(17., 16., 0.7);
        }
        Settings => {
            circle(12., 12., 3.);
            circle(12., 12., 8.);
            for a in 0..8 {
                let d = Vec2::angled(a as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment(
                    [c + d * 7.5 * k, c + d * 11. * k],
                    Stroke::new(k * 3.4, color),
                );
            }
        }
        Sliders => {
            for (y, x) in [(5., 16.), (12., 8.), (19., 15.)] {
                line(&[(2., y), (x - 2.5, y)]);
                circle(x, y, 2.5);
                line(&[(x + 2.5, y), (22., y)]);
            }
        }
        Check => line(&[(3., 12.), (9., 18.), (21., 5.)]),
        Folder => line(&[
            (2., 5.),
            (9., 5.),
            (11., 8.),
            (22., 8.),
            (22., 20.),
            (2., 20.),
            (2., 5.),
        ]),
    }
}
pub fn ib(ui: &mut Ui, r: Rect, i: I, title: &str, color: Color32) -> bool {
    let resp = hit(ui, r, (i, title));
    if resp.hovered() || resp.has_focus() {
        box_fill(
            ui.painter(),
            r,
            7,
            if color == RED {
                rgb(0xffebee)
            } else {
                rgb(0xe5edfb)
            },
        );
    }
    icon(
        ui.painter(),
        r.center(),
        i,
        17.,
        if resp.hovered() && color != RED {
            BLUE
        } else {
            color
        },
    );
    resp.on_hover_text(title).clicked()
}
pub fn button(ui: &mut Ui, r: Rect, i: Option<I>, s: &str, col: Color32) -> bool {
    let resp = hit(ui, r, s);
    let hover = resp.hovered() || resp.has_focus();
    let p = ui.painter();
    let secondary = col == WHITE;
    let fg = if secondary { INK } else { WHITE };
    box_fill(
        p,
        r,
        8,
        if hover {
            if secondary {
                PALE
            } else {
                col.gamma_multiply(0.87)
            }
        } else {
            col
        },
    );
    if secondary {
        border(p, r, 8, LINE);
    }
    let w = p.layout_no_wrap(s.to_owned(), font(14., true), fg).size().x;
    if let Some(ic) = i {
        icon(p, r.center() - vec2(w * 0.5 + 5., 0.), ic, 17., fg);
    }
    center(
        p,
        r.center() + vec2(if i.is_some() { 11. } else { 0. }, 0.),
        s,
        14.,
        fg,
        true,
    );
    resp.clicked()
}
