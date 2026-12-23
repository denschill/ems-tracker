use super::*;
pub(super) fn icon(p: &Painter, kind: usize, o: Pos2, s: f32, col: Color32) {
    let pt = |x: f32, y: f32| o + vec2(x, y) * s;
    let line = |xy: &[(f32, f32)], c: Color32, w: f32| {
        p.add(Shape::line(
            xy.iter().map(|&(x, y)| pt(x, y)).collect(),
            Stroke::new(w * s, c),
        ));
    };
    let fill = |xy: &[(f32, f32)], c: Color32| {
        p.add(Shape::convex_polygon(
            xy.iter().map(|&(x, y)| pt(x, y)).collect(),
            c,
            Stroke::NONE,
        ));
    };
    match kind {
        0 => {
            let a = pt(-3.5, 3.5);
            let b = pt(3.5, -3.5);
            p.line_segment([a, b], Stroke::new(10. * s, col));
            for m in [a, b] {
                p.circle_filled(m, 5. * s, col);
            }
            p.circle_filled(b, 3.2 * s, DARK);
            fill(&[(1., -5.5), (5.5, -1.), (2.8, 1.7), (-1.7, -2.8)], DARK);
            line(&[(-5., 2.), (-3.7, 0.7)], Color32::WHITE, 1.);
        }
        1 => {
            let mut path = Vec::new();
            for i in 0..=64 {
                let t = i as f32 * std::f32::consts::TAU / 64.;
                path.push(pt(
                    9.5 * t.sin().powi(3),
                    -0.7 - 0.55
                        * (13. * t.cos()
                            - 5. * (2. * t).cos()
                            - 2. * (3. * t).cos()
                            - (4. * t).cos()),
                ))
            }
            p.add(Shape::line(path, Stroke::new(1.6 * s, col)));
            line(
                &[
                    (-8., 0.),
                    (-4., 0.),
                    (-2., -3.),
                    (0., 3.),
                    (2., -1.),
                    (3., 0.),
                    (8., 0.),
                ],
                col,
                1.5,
            );
        }
        2 => {
            p.rect_stroke(
                Rect::from_center_size(pt(0., 1.), vec2(14., 16.) * s),
                2. * s,
                Stroke::new(1.6 * s, col),
                StrokeKind::Middle,
            );
            p.rect_filled(
                Rect::from_center_size(pt(0., -7.), vec2(7., 4.) * s),
                1.4 * s,
                col,
            );
            line(&[(-3., 1.), (3., 1.)], col, 2.);
            line(&[(0., -2.), (0., 4.)], col, 2.);
        }
        3 => {
            for d in [-1., 1.] {
                let mut points = vec![];
                for (x, y, r, from, to) in [
                    (3., -5., 3., 180., 315.),
                    (5., -2., 3.6, -78., 26.),
                    (5., 2., 3.6, -26., 74.),
                    (3., 5., 3., 45., 180.),
                ] {
                    for i in 0..=9 {
                        let a = (from + (to - from) * i as f32 / 9.).to_radians();
                        points.push(pt(d * (x + r * a.cos()), y + r * a.sin()));
                    }
                }
                points.push(pt(0., -5.));
                p.add(Shape::line(points, Stroke::new(1.55 * s, col)));
                line(&[(d * 8., 0.), (d * 5., 0.), (d * 4., 2.)], col, 1.4);
                line(&[(0., -1.), (d * 3., -3.)], col, 1.4);
            }
        }
        4 => {
            p.circle_stroke(o, 8. * s, Stroke::new(1.7 * s, col));
            line(&[(0., -5.), (0., 0.), (4., 2.)], col, 1.65);
        }
        5 => {
            fill(&[(-10., 0.), (10., -8.), (-4., 3.)], col);
            fill(&[(-2., 4.), (10., -8.), (7., 9.)], col);
            fill(
                &[(-4., 3.), (10., -8.), (-3., 7.)],
                col.gamma_multiply(0.68),
            );
        }
        6 => line(&[(-6., 0.), (-2., 4.), (6., -5.)], col, 2.35),
        7 => fill(&[(-5., -7.), (7., 0.), (-5., 7.)], col),
        8 => {
            line(
                &[
                    (-9., -6.),
                    (-3., -6.),
                    (-1., -4.),
                    (9., -4.),
                    (9., 7.),
                    (-9., 7.),
                    (-9., -6.),
                ],
                col,
                1.6,
            );
            line(&[(-9., -1.), (9., -1.)], col, 1.5);
        }
        9 => {
            line(&[(-6., -6.), (6., 6.)], col, 1.7);
            line(&[(-6., 6.), (6., -6.)], col, 1.7);
        }
        _ => line(&[(-6., 0.), (6., 0.)], col, 1.6),
    }
}
