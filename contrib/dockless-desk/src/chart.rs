use eframe::egui::{
    self, Color32, Mesh, Pos2, Rect, Shape, Stroke,
    epaint::{Vertex, WHITE_UV},
};
const SUB: usize = 10;
fn scale(values: &[f32], floor: f32) -> (f32, f32) {
    let mut hi = f32::EPSILON.max(floor);
    for &v in values {
        hi = hi.max(v);
    }
    (0.0, hi)
}
fn x_at(i: usize, n: usize, r: Rect) -> f32 {
    if n <= 1 {
        r.right()
    } else {
        r.left() + i as f32 / (n - 1) as f32 * r.width()
    }
}
fn y_at(v: f32, hi: f32, r: Rect) -> f32 {
    let t = (v / hi).clamp(0.0, 1.0);
    (r.bottom() - t * r.height()).clamp(r.top(), r.bottom())
}
fn smooth(pts: &[Pos2]) -> Vec<Pos2> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let d: Vec<f32> = (0..n - 1)
        .map(|i| {
            let dx = pts[i + 1].x - pts[i].x;
            if dx.abs() < f32::EPSILON {
                0.0
            } else {
                (pts[i + 1].y - pts[i].y) / dx
            }
        })
        .collect();
    let mut m = vec![0.0; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..n - 1 {
        m[i] = if d[i - 1] * d[i] <= 0.0 {
            0.0
        } else {
            2.0 / (1.0 / d[i - 1] + 1.0 / d[i])
        };
    }
    let mut out = Vec::with_capacity((n - 1) * SUB + 1);
    for i in 0..n - 1 {
        let (p0, p1, dx) = (pts[i], pts[i + 1], pts[i + 1].x - pts[i].x);
        for s in 0..SUB {
            let t = s as f32 / SUB as f32;
            let (t2, t3) = (t * t, t * t * t);
            let y = (2.0 * t3 - 3.0 * t2 + 1.0) * p0.y
                + (t3 - 2.0 * t2 + t) * m[i] * dx
                + (-2.0 * t3 + 3.0 * t2) * p1.y
                + (t3 - t2) * m[i + 1] * dx;
            let (lo, up) = (p0.y.min(p1.y), p0.y.max(p1.y));
            out.push(Pos2::new(p0.x + dx * t, y.clamp(lo, up)));
        }
    }
    out.push(*pts.last().unwrap());
    out
}
pub fn spark(p: &egui::Painter, rect: Rect, values: &[f32], color: Color32, floor: f32) {
    if values.is_empty() {
        return;
    }
    let (_, hi) = scale(values, floor);
    let pts: Vec<Pos2> = values
        .iter()
        .enumerate()
        .map(|(i, &v)| Pos2::new(x_at(i, values.len(), rect), y_at(v, hi, rect)))
        .collect();
    let line = smooth(&pts);
    let last = *line.last().unwrap();
    let n = line.len() as u32;
    if n > 1 {
        let mut mesh = Mesh::default();
        let top = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 70);
        mesh.vertices.extend(line.iter().map(|&pt| Vertex {
            pos: pt,
            uv: WHITE_UV,
            color: top,
        }));
        mesh.vertices.extend(line.iter().map(|&pt| Vertex {
            pos: Pos2::new(pt.x, rect.bottom()),
            uv: WHITE_UV,
            color: Color32::TRANSPARENT,
        }));
        for i in 0..n - 1 {
            mesh.indices
                .extend_from_slice(&[i, n + i, i + 1, i + 1, n + i, n + i + 1]);
        }
        p.add(mesh);
        p.add(Shape::line(line, Stroke::new(2.0, color)));
    }
    p.add(Shape::circle_filled(last, 2.5, color));
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};
    fn r() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(90.0, 38.0))
    }
    #[test]
    fn scale_zero_based() {
        assert_eq!(scale(&[1.0, 3.0], 5.0), (0.0, 5.0));
        assert_eq!(scale(&[], 2.0), (0.0, 2.0));
        assert_eq!(scale(&[7.0], 0.0), (0.0, 7.0));
        assert_eq!(scale(&[-5.0], 0.0), (0.0, f32::EPSILON));
    }
    #[test]
    fn geometry_basics() {
        assert_eq!(x_at(0, 1, r()), 90.0);
        assert_eq!(x_at(1, 2, r()), 90.0);
        assert_eq!(x_at(0, 2, r()), 0.0);
        assert_eq!(y_at(0.0, 1.0, r()), 38.0);
        assert_eq!(y_at(1.0e9, 1.0, r()), 0.0);
        assert_eq!(y_at(-1.0e9, 1.0, r()), 38.0);
    }
    #[test]
    fn smooth_endpoints_and_no_overshoot() {
        let pts = vec![pos2(0.0, 0.0), pos2(45.0, 10.0), pos2(90.0, 0.0)];
        let out = smooth(&pts);
        assert_eq!(out.len(), 2 * SUB + 1);
        assert_eq!((out[0], *out.last().unwrap()), (pts[0], pts[2]));
        assert!(out.iter().all(|p| (0.0..=10.0).contains(&p.y)));
        assert_eq!(smooth(&[pos2(1.0, 2.0)]), vec![pos2(1.0, 2.0)]);
    }
}
