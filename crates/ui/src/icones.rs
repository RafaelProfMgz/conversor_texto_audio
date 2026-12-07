//! Ícones desenhados com o pincel, sem fonte de símbolos: o egui embutido não cobre todos.

use egui::{vec2, Color32, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind, Ui};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icone {
    Mais,
    Pasta,
    Tocar,
    Parar,
    Lupa,
    Sol,
    Lua,
    Ajustes,
    Fechar,
    Seta,
    Reticencias,
    Atualizar,
    Abrir,
}

pub fn desenhar(ui: &Ui, qual: Icone, centro: Pos2, cor: Color32, lado: f32) {
    let p = ui.painter();
    let u = lado / 2.0;
    let traco = Stroke::new(2.0, cor);
    let fino = Stroke::new(1.8, cor);
    match qual {
        Icone::Mais => {
            p.line_segment(
                [centro - vec2(u * 0.7, 0.0), centro + vec2(u * 0.7, 0.0)],
                traco,
            );
            p.line_segment(
                [centro - vec2(0.0, u * 0.7), centro + vec2(0.0, u * 0.7)],
                traco,
            );
        }
        Icone::Pasta => {
            let r = Rect::from_center_size(centro + vec2(0.0, u * 0.15), vec2(lado, lado * 0.7));
            p.rect_stroke(r, CornerRadius::same(3), traco, StrokeKind::Inside);
            let a = r.left_top();
            let aba = vec![
                a + vec2(0.0, 0.0),
                a + vec2(u * 0.1, -u * 0.3),
                a + vec2(u * 0.7, -u * 0.3),
                a + vec2(u * 0.95, 0.0),
            ];
            p.add(Shape::line(aba, traco));
        }
        Icone::Tocar => {
            let pts = vec![
                centro + vec2(-u * 0.45, -u * 0.7),
                centro + vec2(u * 0.75, 0.0),
                centro + vec2(-u * 0.45, u * 0.7),
            ];
            p.add(Shape::convex_polygon(pts, cor, Stroke::NONE));
        }
        Icone::Parar => {
            p.rect_filled(
                Rect::from_center_size(centro, vec2(u * 1.1, u * 1.1)),
                CornerRadius::same(2),
                cor,
            );
        }
        Icone::Lupa => {
            let c = centro - vec2(u * 0.15, u * 0.15);
            p.circle_stroke(c, u * 0.62, traco);
            p.line_segment(
                [c + vec2(u * 0.45, u * 0.45), c + vec2(u * 0.95, u * 0.95)],
                traco,
            );
        }
        Icone::Sol => {
            p.circle_stroke(centro, u * 0.42, traco);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([centro + d * (u * 0.72), centro + d * u], fino);
            }
        }
        Icone::Lua => {
            let n = 28;
            let r = u * 0.8;
            let mut pts = Vec::new();
            for i in 0..=n {
                let a = 0.9 + i as f32 / n as f32 * (std::f32::consts::TAU - 1.8);
                pts.push(centro + vec2(a.cos(), a.sin()) * r);
            }
            for i in (0..=n).rev() {
                let a = 0.9 + i as f32 / n as f32 * (std::f32::consts::TAU - 1.8);
                pts.push(centro + vec2(r * 0.5, -r * 0.1) + vec2(a.cos(), a.sin()) * r * 0.78);
            }
            p.add(Shape::line(pts[..=n].to_vec(), traco));
            p.add(Shape::line(pts[n + 1..].to_vec(), traco));
        }
        Icone::Ajustes => {
            for (y, x) in [(-0.55f32, -0.35f32), (0.0, 0.4), (0.55, -0.1)] {
                p.line_segment(
                    [
                        centro + vec2(-u * 0.9, u * y),
                        centro + vec2(u * 0.9, u * y),
                    ],
                    fino,
                );
                p.circle_filled(centro + vec2(u * x, u * y), u * 0.24, cor);
            }
        }
        Icone::Fechar => {
            let d = u * 0.6;
            p.line_segment([centro + vec2(-d, -d), centro + vec2(d, d)], traco);
            p.line_segment([centro + vec2(-d, d), centro + vec2(d, -d)], traco);
        }
        Icone::Seta => {
            let d = u * 0.5;
            p.add(Shape::line(
                vec![
                    centro + vec2(-d * 0.6, -d * 1.2),
                    centro + vec2(d * 0.6, 0.0),
                    centro + vec2(-d * 0.6, d * 1.2),
                ],
                traco,
            ));
        }
        Icone::Reticencias => {
            for x in [-0.7f32, 0.0, 0.7] {
                p.circle_filled(centro + vec2(u * x, 0.0), 2.2, cor);
            }
        }
        Icone::Atualizar => {
            let r = u * 0.7;
            let n = 22;
            let pts: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let a = -0.6 + i as f32 / n as f32 * (std::f32::consts::TAU * 0.78);
                    centro + vec2(a.cos(), a.sin()) * r
                })
                .collect();
            let ponta = *pts.last().unwrap();
            p.add(Shape::line(pts, traco));
            p.line_segment([ponta, ponta + vec2(-u * 0.05, -u * 0.55)], traco);
            p.line_segment([ponta, ponta + vec2(u * 0.5, u * 0.05)], traco);
        }
        Icone::Abrir => {
            let r = Rect::from_center_size(
                centro + vec2(-u * 0.1, u * 0.1),
                vec2(lado * 0.78, lado * 0.78),
            );
            p.rect_stroke(r, CornerRadius::same(3), traco, StrokeKind::Inside);
            let ponta = centro + vec2(u * 0.9, -u * 0.9);
            p.line_segment([centro, ponta], traco);
            p.add(Shape::line(
                vec![
                    ponta - vec2(u * 0.65, 0.0),
                    ponta,
                    ponta + vec2(0.0, u * 0.65),
                ],
                traco,
            ));
        }
    }
}
