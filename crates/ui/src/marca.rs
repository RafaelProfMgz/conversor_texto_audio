//! A marca: três barras de onda sonora, alturas 1:2:3, em âmbar.

use egui::{Color32, CornerRadius, IconData, Pos2, Rect, Ui, Vec2};

use crate::tema::{paleta, Paleta};

pub fn barras(ui: &Ui, rect: Rect, cor: Color32) {
    let largura_barra = rect.width() * 0.22;
    let folga = (rect.width() - 3.0 * largura_barra) / 2.0;
    for (i, fator) in [1.0f32, 2.0, 3.0].into_iter().enumerate() {
        let h = rect.height() * fator / 3.0;
        let x = rect.left() + i as f32 * (largura_barra + folga);
        let barra = Rect::from_min_size(
            Pos2::new(x, rect.center().y - h / 2.0),
            Vec2::new(largura_barra, h),
        );
        ui.painter()
            .rect_filled(barra, CornerRadius::same((largura_barra / 2.0) as u8), cor);
    }
}

/// Marca + a palavra, para o canto do topo.
pub fn desenhar(ui: &mut Ui) {
    let pal = paleta(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(26.0, 28.0), egui::Sense::hover());
        barras(ui, rect, pal.acento);
        ui.label(egui::RichText::new("narrar").size(24.0).color(pal.texto));
    });
}

/// Ícone da janela: quadrado de cantos arredondados escuro com as três barras.
pub fn icone(lado: u32) -> IconData {
    let p = Paleta::ESCURO;
    let l = lado as f32;
    let mut rgba = vec![0u8; (lado * lado * 4) as usize];
    let barras = [(0.28f32, 0.20f32), (0.5, 0.40), (0.72, 0.60)];
    for y in 0..lado {
        for x in 0..lado {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let fundo = cobertura_retangulo(px, py, l / 2.0, l / 2.0, l / 2.0, l / 2.0, l * 0.22);
            let mut cor = [p.fundo.r(), p.fundo.g(), p.fundo.b()];
            let mut alfa = fundo;
            for (cx, altura) in barras {
                let c = cobertura_retangulo(
                    px,
                    py,
                    cx * l,
                    l / 2.0,
                    l * 0.055,
                    altura * l / 2.0,
                    l * 0.055,
                );
                if c > 0.0 {
                    let a = p.acento;
                    for (k, v) in [a.r(), a.g(), a.b()].into_iter().enumerate() {
                        cor[k] = (cor[k] as f32 * (1.0 - c) + v as f32 * c) as u8;
                    }
                    alfa = alfa.max(c);
                }
            }
            let i = ((y * lado + x) * 4) as usize;
            rgba[i] = cor[0];
            rgba[i + 1] = cor[1];
            rgba[i + 2] = cor[2];
            rgba[i + 3] = (alfa * 255.0) as u8;
        }
    }
    IconData {
        rgba,
        width: lado,
        height: lado,
    }
}

/// Cobertura (0..1) de um retângulo de cantos arredondados, com borda suavizada.
fn cobertura_retangulo(
    px: f32,
    py: f32,
    cx: f32,
    cy: f32,
    meia_l: f32,
    meia_a: f32,
    raio: f32,
) -> f32 {
    let raio = raio.min(meia_l).min(meia_a);
    let dx = (px - cx).abs() - (meia_l - raio);
    let dy = (py - cy).abs() - (meia_a - raio);
    let fora = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    let dentro = dx.max(dy).min(0.0);
    let dist = fora + dentro - raio;
    (0.5 - dist).clamp(0.0, 1.0)
}
