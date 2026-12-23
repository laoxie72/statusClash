use super::{View, theme::*};
use crate::traffic::{Bytes, Traffic};
use eframe::egui::*;

fn series(
    p: &Painter,
    rect: Rect,
    points: &[(f32, [f64; 2])],
    index: usize,
    max: f64,
    color: Color32,
) {
    let mut mesh = Mesh::default();
    let mut line = Vec::new();
    for &(age, rate) in points {
        let x = rect.right() - age * rect.width() / 60.;
        let y = rect.bottom() - rect.height() * (rate[index] / max) as f32;
        let top = pos2(x, y);
        if line
            .last()
            .is_some_and(|prev: &Pos2| x - prev.x > rect.width() / 30.)
        {
            p.add(Shape::line(
                std::mem::take(&mut line),
                Stroke::new(1.6_f32, color),
            ));
        }
        let n = mesh.vertices.len() as u32;
        mesh.colored_vertex(top, color.gamma_multiply(0.32));
        mesh.colored_vertex(pos2(x, rect.bottom()), color.gamma_multiply(0.015));
        if !line.is_empty() {
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n, n - 1, n + 1);
        }
        line.push(top);
    }
    p.add(Shape::mesh(mesh));
    if let Some(end) = line.last().copied() {
        p.add(Shape::line(line, Stroke::new(1.6_f32, color)));
        p.circle_filled(end, 2.5, color);
    }
}
pub fn draw(p: &Painter, y: f32, v: &View, proxy: bool) {
    let (name, colors, get): (&str, [Color32; 2], fn(Traffic) -> Bytes) = if proxy {
        ("PROXY", [BLUE, PURPLE], |t| t.proxy)
    } else {
        ("DIRECT", [GREEN, ORANGE], |t| t.direct)
    };
    label(p, 16., y, Align2::LEFT_CENTER, name, 13., WHITE);
    label(
        p,
        284.,
        y,
        Align2::RIGHT_CENTER,
        &amount(get(v.totals).total() as f64),
        13.,
        MUTED,
    );
    let mut peak = 1f64;
    let mut points = Vec::new();
    if let Some(last) = v.history.last() {
        for pt in &v.history {
            let b = get(pt.bytes);
            let rates = [b.down as f64 / pt.elapsed, b.up as f64 / pt.elapsed];
            peak = peak.max(rates[0]).max(rates[1]);
            points.push((last.at.duration_since(pt.at).as_secs_f32(), rates));
        }
    }
    for (i, color) in colors.into_iter().enumerate() {
        let x = 21. + i as f32 * 135.;
        let mid = y + 24.;
        let d = if i == 0 { 1. } else { -1. };
        let tip = pos2(x, mid + 5. * d);
        let stroke = Stroke::new(1.7_f32, color);
        p.line_segment([pos2(x, mid - 5. * d), tip], stroke);
        p.add(Shape::line(
            vec![tip + vec2(-4., -4. * d), tip, tip + vec2(4., -4. * d)],
            stroke,
        ));
        let speed = if v.live {
            points.last().map(|pt| format!("{}/s", amount(pt.1[i])))
        } else {
            None
        };
        label(
            p,
            x + 10.,
            mid,
            Align2::LEFT_CENTER,
            speed.as_deref().unwrap_or("—"),
            15.,
            color,
        );
    }
    let r = Rect::from_min_max(pos2(17., y + 43.), pos2(283., y + 98.));
    for i in 0..=4 {
        let x = r.left() + r.width() * i as f32 / 4.;
        p.vline(
            x,
            r.y_range(),
            Stroke::new(1.0_f32, Color32::from_white_alpha(13)),
        );
    }
    for i in 0..=2 {
        let h = r.top() + r.height() * i as f32 / 2.;
        p.hline(
            r.x_range(),
            h,
            Stroke::new(1.0_f32, Color32::from_white_alpha(22)),
        );
    }
    for (i, c) in colors.into_iter().enumerate() {
        series(p, r, &points, i, peak * 1.06, c)
    }
}
