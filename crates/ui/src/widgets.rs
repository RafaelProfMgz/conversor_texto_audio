//! Peças visuais da identidade: botões, segmentos, caixas, cartões e a barra.
//! Todas têm nome acessível, alvo de pelo menos 40 px e contorno de foco em âmbar.

use std::sync::Arc;

use egui::{
    pos2, vec2, Color32, CornerRadius, CursorIcon, FontId, Frame, Galley, Margin, Rect, Response,
    Role, Sense, Shape, Stroke, StrokeKind, TextStyle, Ui, WidgetInfo,
};

use crate::icones::{self, Icone};
use crate::tema::{mistura, paleta, Paleta};

pub const ALVO: f32 = 40.0;

/// Contorno de 2 px em âmbar. `fora` desenha com folga, para botões; sem ele
/// o anel fica dentro do retângulo, para linhas que encostam na borda da rolagem.
pub fn anel_de_foco(ui: &Ui, rect: Rect, raio: u8, fora: bool, pal: &Paleta) {
    let (r, tipo, raio) = if fora {
        (
            rect.expand(3.0),
            StrokeKind::Outside,
            raio.saturating_add(3),
        )
    } else {
        (rect, StrokeKind::Inside, raio)
    };
    ui.painter().rect_stroke(
        r,
        CornerRadius::same(raio),
        Stroke::new(2.0, pal.acento),
        tipo,
    );
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Estilo {
    Principal,
    Discreto,
    Perigo,
    Texto,
}

pub struct Botao<'a> {
    texto: &'a str,
    estilo: Estilo,
    icone: Option<Icone>,
    ativo: bool,
    cheio: bool,
    altura: f32,
    rotulo: Option<&'a str>,
}

impl<'a> Botao<'a> {
    pub fn novo(texto: &'a str) -> Self {
        Self {
            texto,
            estilo: Estilo::Discreto,
            icone: None,
            ativo: true,
            cheio: false,
            altura: ALVO,
            rotulo: None,
        }
    }
    pub fn estilo(mut self, e: Estilo) -> Self {
        self.estilo = e;
        self
    }
    pub fn principal(self) -> Self {
        self.estilo(Estilo::Principal)
    }
    pub fn icone(mut self, i: Icone) -> Self {
        self.icone = Some(i);
        self
    }
    pub fn ativo(mut self, a: bool) -> Self {
        self.ativo = a;
        self
    }
    pub fn cheio(mut self) -> Self {
        self.cheio = true;
        self
    }
    pub fn altura(mut self, a: f32) -> Self {
        self.altura = a;
        self
    }
    /// Nome para leitor de tela quando o texto visível é curto ou não existe.
    pub fn rotulo(mut self, r: &'a str) -> Self {
        self.rotulo = Some(r);
        self
    }

    pub fn mostrar(self, ui: &mut Ui) -> Response {
        let pal = paleta(ui);
        let fonte = TextStyle::Button.resolve(ui.style());
        let galley = (!self.texto.is_empty()).then(|| {
            ui.painter()
                .layout_no_wrap(self.texto.to_owned(), fonte, Color32::PLACEHOLDER)
        });
        let lado_icone = 18.0;
        let folga = if galley.is_some() && self.icone.is_some() {
            8.0
        } else {
            0.0
        };
        let conteudo = self.icone.map_or(0.0, |_| lado_icone)
            + folga
            + galley.as_ref().map_or(0.0, |g| g.size().x);
        let mut largura = (conteudo + 32.0).max(ALVO);
        if self.cheio {
            largura = largura.max(ui.available_width());
        }
        let sentido = if self.ativo {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(vec2(largura, self.altura), sentido);

        let premido = self.ativo && resp.is_pointer_button_down_on();
        let sobre = self.ativo && resp.hovered();
        let suave = |normal: Color32, hover: Color32, press: Color32| {
            if premido {
                press
            } else if sobre {
                hover
            } else {
                normal
            }
        };
        let nada = Color32::TRANSPARENT;
        let (fundo, borda, cor) = if !self.ativo {
            let fundo = if self.estilo == Estilo::Principal {
                pal.superficie_2
            } else {
                nada
            };
            (fundo, pal.linha, pal.texto_fraco)
        } else {
            match self.estilo {
                Estilo::Principal => (
                    suave(pal.acento, pal.acento_forte(), pal.acento_pressionado()),
                    nada,
                    pal.sobre_acento,
                ),
                Estilo::Discreto => (
                    suave(nada, pal.superficie_2, pal.linha),
                    pal.linha,
                    pal.texto,
                ),
                Estilo::Perigo => (
                    suave(
                        nada,
                        mistura(pal.superficie, pal.erro, 0.14),
                        mistura(pal.superficie, pal.erro, 0.30),
                    ),
                    pal.erro,
                    pal.erro,
                ),
                Estilo::Texto => (suave(nada, pal.superficie_2, pal.linha), nada, pal.acento),
            }
        };
        let raio = 8u8;
        ui.painter().rect(
            rect,
            CornerRadius::same(raio),
            fundo,
            Stroke::new(1.0, borda),
            StrokeKind::Inside,
        );

        let mut x = rect.center().x - conteudo / 2.0;
        if let Some(i) = self.icone {
            icones::desenhar(
                ui,
                i,
                pos2(x + lado_icone / 2.0, rect.center().y),
                cor,
                lado_icone,
            );
            x += lado_icone + folga;
        }
        if let Some(g) = galley {
            let pos = pos2(x, rect.center().y - g.size().y / 2.0);
            ui.painter().galley(pos, g, cor);
        }
        if resp.has_focus() {
            anel_de_foco(ui, rect, raio, true, &pal);
        }
        let nome = self.rotulo.unwrap_or(self.texto).to_owned();
        let ativo = self.ativo;
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, ativo, nome.clone()));
        if self.ativo {
            resp.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            resp
        }
    }
}

/// Seletor de uma opção entre poucas (motor, formato, ritmo, tema).
pub fn segmento<T: Copy + PartialEq>(
    ui: &mut Ui,
    opcoes: &[(T, &str)],
    atual: &mut T,
    esticar: bool,
) -> bool {
    let pal = paleta(ui);
    let mut mudou = false;
    let fonte = TextStyle::Button.resolve(ui.style());
    let total = if esticar {
        ui.available_width() - 8.0
    } else {
        0.0
    };
    Frame::new()
        .fill(pal.superficie_2)
        .stroke(Stroke::new(1.0, pal.linha))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                let n = opcoes.len() as f32;
                for (valor, texto) in opcoes {
                    let galley = ui.painter().layout_no_wrap(
                        (*texto).to_owned(),
                        fonte.clone(),
                        Color32::PLACEHOLDER,
                    );
                    let largura = if esticar {
                        (total - 2.0 * (n - 1.0)) / n
                    } else {
                        galley.size().x + 36.0
                    };
                    let (rect, resp) = ui.allocate_exact_size(vec2(largura, ALVO), Sense::click());
                    let marcado = *atual == *valor;
                    let fundo = if marcado {
                        pal.acento_suave()
                    } else if resp.hovered() {
                        pal.linha
                    } else {
                        Color32::TRANSPARENT
                    };
                    let contorno = if marcado {
                        Stroke::new(2.0, pal.acento)
                    } else {
                        Stroke::NONE
                    };
                    ui.painter().rect(
                        rect,
                        CornerRadius::same(8),
                        fundo,
                        contorno,
                        StrokeKind::Inside,
                    );
                    let cor = if marcado { pal.texto } else { pal.texto_suave };
                    let pos = pos2(
                        rect.center().x - galley.size().x / 2.0,
                        rect.center().y - galley.size().y / 2.0,
                    );
                    ui.painter().galley(pos, galley, cor);
                    if resp.has_focus() {
                        anel_de_foco(ui, rect, 8, true, &pal);
                    }
                    let nome = (*texto).to_owned();
                    resp.widget_info(|| {
                        WidgetInfo::selected(Role::RadioButton, true, marcado, nome.clone())
                    });
                    if resp.clicked() && !marcado {
                        *atual = *valor;
                        mudou = true;
                    }
                    resp.on_hover_cursor(CursorIcon::PointingHand);
                }
            });
        });
    mudou
}

/// Caixa de seleção com a linha inteira clicável.
pub fn caixa(ui: &mut Ui, marcado: &mut bool, texto: &str) -> Response {
    let pal = paleta(ui);
    let fonte = TextStyle::Body.resolve(ui.style());
    let largura = ui.available_width();
    let galley = ui.painter().layout(
        texto.to_owned(),
        fonte,
        pal.texto,
        (largura - 40.0).max(60.0),
    );
    let altura = (galley.size().y + 16.0).max(ALVO);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(largura, altura), Sense::click());
    if resp.clicked() {
        *marcado = !*marcado;
        resp.mark_changed();
    }
    let lado = 22.0;
    let quadro = Rect::from_min_size(
        pos2(rect.left() + 3.0, rect.center().y - lado / 2.0),
        vec2(lado, lado),
    );
    if *marcado {
        ui.painter()
            .rect_filled(quadro, CornerRadius::same(6), pal.acento);
        let c = quadro.center();
        let pts = vec![
            c + vec2(-5.0, 0.5),
            c + vec2(-1.5, 4.0),
            c + vec2(5.5, -4.0),
        ];
        ui.painter()
            .add(Shape::line(pts, Stroke::new(2.4, pal.sobre_acento)));
    } else {
        ui.painter().rect(
            quadro,
            CornerRadius::same(6),
            pal.superficie,
            Stroke::new(2.0, pal.texto_fraco),
            StrokeKind::Inside,
        );
    }
    let pos = pos2(rect.left() + 40.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, pal.texto);
    if resp.has_focus() {
        anel_de_foco(ui, rect, 8, false, &pal);
    }
    let (nome, estado) = (texto.to_owned(), *marcado);
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, estado, nome.clone()));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Texto numa linha só, com reticências no fim se não couber.
pub fn texto_cortado(
    ui: &Ui,
    texto: &str,
    fonte: FontId,
    cor: Color32,
    largura: f32,
) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(texto.to_owned(), fonte, cor);
    job.wrap = egui::text::TextWrapping {
        max_width: largura.max(10.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.fonts_mut(|f| f.layout_job(job))
}

pub fn marca_de_certo(ui: &Ui, centro: egui::Pos2, cor: Color32, escala: f32) {
    let pts = vec![
        centro + vec2(-5.0, 0.5) * escala,
        centro + vec2(-1.5, 4.0) * escala,
        centro + vec2(5.5, -4.0) * escala,
    ];
    ui.painter().add(Shape::line(pts, Stroke::new(2.2, cor)));
}

/// Cartão selecionável, usado nas vozes.
pub fn cartao_de_escolha(
    ui: &mut Ui,
    largura: f32,
    selecionado: bool,
    titulo: &str,
    legenda: &str,
) -> Response {
    let pal = paleta(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(largura, 64.0), Sense::click());
    let fundo = if selecionado {
        pal.acento_suave()
    } else if resp.hovered() {
        pal.superficie_2
    } else {
        pal.superficie
    };
    let contorno = if selecionado {
        Stroke::new(2.0, pal.acento)
    } else {
        Stroke::new(1.0, pal.linha)
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(10),
        fundo,
        contorno,
        StrokeKind::Inside,
    );
    let interno = rect.shrink2(vec2(14.0, 0.0));
    let g1 = texto_cortado(
        ui,
        titulo,
        TextStyle::Body.resolve(ui.style()),
        pal.texto,
        interno.width() - 28.0,
    );
    let g2 = texto_cortado(
        ui,
        legenda,
        TextStyle::Small.resolve(ui.style()),
        pal.texto_suave,
        interno.width(),
    );
    let topo = rect.center().y - (g1.size().y + 2.0 + g2.size().y) / 2.0;
    let baixo = topo + g1.size().y + 2.0;
    ui.painter()
        .galley(pos2(interno.left(), topo), g1, pal.texto);
    ui.painter()
        .galley(pos2(interno.left(), baixo), g2, pal.texto_suave);
    if selecionado {
        let c = pos2(rect.right() - 18.0, rect.top() + 18.0);
        ui.painter().circle_filled(c, 9.0, pal.acento);
        marca_de_certo(ui, c, pal.sobre_acento, 0.7);
    }
    if resp.has_focus() {
        anel_de_foco(ui, rect, 10, false, &pal);
    }
    let nome = format!("{titulo}. {legenda}");
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selecionado, nome.clone()));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Quadro de superfície com contorno, o "cartão" da identidade.
pub fn cartao(pal: &Paleta) -> Frame {
    Frame::new()
        .fill(pal.superficie)
        .stroke(Stroke::new(1.0, pal.linha))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(16))
}

/// Barra fina. `fracao = None` é "em andamento, sem saber quanto falta".
pub fn barra(ui: &mut Ui, fracao: Option<f32>, movimento: bool, rotulo: &str) {
    let pal = paleta(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
    let raio = CornerRadius::same(5);
    ui.painter().rect_filled(rect, raio, pal.superficie_2);
    ui.painter()
        .rect_stroke(rect, raio, Stroke::new(1.0, pal.linha), StrokeKind::Inside);
    match fracao {
        Some(f) => {
            let f = f.clamp(0.0, 1.0);
            let mut r = rect;
            r.set_width((rect.width() * f).max(if f > 0.0 { 10.0 } else { 0.0 }));
            ui.painter().rect_filled(r, raio, pal.acento);
        }
        None => {
            let t = ui.input(|i| i.time) as f32;
            let largura = rect.width() * 0.3;
            let x = if movimento {
                rect.left() - largura + (rect.width() + largura) * (t * 0.7).fract()
            } else {
                rect.left() + rect.width() * 0.35
            };
            let r = Rect::from_min_max(
                pos2(x.max(rect.left()), rect.top()),
                pos2((x + largura).min(rect.right()), rect.bottom()),
            );
            if r.width() > 0.0 {
                ui.painter().rect_filled(r, raio, pal.acento);
            }
        }
    }
    let nome = rotulo.to_owned();
    resp.widget_info(|| WidgetInfo {
        value: fracao.map(|f| (f * 100.0).round() as f64),
        ..WidgetInfo::labeled(Role::ProgressIndicator, true, nome.clone())
    });
}

/// Barras de onda; mexem enquanto narra, a menos que "reduzir movimento" esteja ligado.
pub fn onda(ui: &mut Ui, movimento: bool) {
    let pal = paleta(ui);
    let n = 5;
    let (rect, _) = ui.allocate_exact_size(vec2(n as f32 * 7.0, 28.0), Sense::hover());
    let t = ui.input(|i| i.time) as f32;
    for i in 0..n {
        let alvo = if movimento {
            0.3 + 0.7 * (t * 4.0 + i as f32 * 1.1).sin().abs()
        } else {
            [0.35, 0.65, 1.0, 0.65, 0.35][i]
        };
        let h = rect.height() * alvo;
        let x = rect.left() + i as f32 * 7.0 + 1.5;
        let r = Rect::from_min_max(
            pos2(x, rect.center().y - h / 2.0),
            pos2(x + 4.0, rect.center().y + h / 2.0),
        );
        ui.painter()
            .rect_filled(r, CornerRadius::same(2), pal.acento);
    }
}

pub fn legenda(ui: &mut Ui, texto: impl Into<String>) {
    let pal = paleta(ui);
    ui.label(
        egui::RichText::new(texto.into())
            .size(13.0)
            .color(pal.texto_suave),
    );
}

pub fn rotulo_de_campo(ui: &mut Ui, texto: &str) {
    let pal = paleta(ui);
    ui.label(egui::RichText::new(texto).size(13.0).color(pal.texto_suave));
}
