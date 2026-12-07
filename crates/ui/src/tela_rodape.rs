//! Pé da janela: progresso, último áudio e o registro de eventos.

use egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Stroke, Ui};

use crate::app::App;
use crate::formato::restante;
use crate::icones::Icone;
use crate::tema::paleta;
use crate::trabalho::Nivel;
use crate::widgets::{self, Botao, Estilo};

impl App {
    pub(crate) fn rodape(&mut self, ui: &mut Ui) {
        let pal = paleta(ui);
        let movimento = !self.reduzir_movimento;
        if self.trabalho.is_some() {
            self.faixa_de_progresso(ui, movimento);
            ui.add_space(8.0);
        }

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            if self.trabalho.is_none() {
                ui.label(RichText::new("Pronto").color(pal.texto_suave));
                ui.label(RichText::new("·").color(pal.texto_fraco));
            }
            let nome = self
                .ultimo_audio
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned());
            match &nome {
                Some(n) => {
                    ui.label(RichText::new("Último áudio:").color(pal.texto_suave));
                    ui.label(RichText::new(n).color(pal.texto));
                }
                None => {
                    ui.label(RichText::new("Nenhum áudio gerado ainda").color(pal.texto_suave));
                }
            }
            if Botao::novo("Tocar")
                .icone(Icone::Tocar)
                .ativo(nome.is_some())
                .rotulo("Tocar o último áudio")
                .mostrar(ui)
                .clicked()
            {
                self.tocar_ultimo();
            }
            if Botao::novo("Abrir pasta de saída")
                .icone(Icone::Abrir)
                .mostrar(ui)
                .clicked()
            {
                let p = self.svc.pastas().saida.clone();
                self.abrir_pasta(&p);
            }
            let rotulo = if self.registro_aberto {
                "Esconder registro"
            } else {
                "Registro"
            };
            if Botao::novo(rotulo)
                .estilo(Estilo::Texto)
                .mostrar(ui)
                .clicked()
            {
                self.registro_aberto = !self.registro_aberto;
            }
        });

        if self.registro_aberto {
            ui.add_space(4.0);
            Frame::new()
                .fill(pal.superficie_2)
                .stroke(Stroke::new(1.0, pal.linha))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ScrollArea::vertical()
                        .max_height(150.0)
                        .stick_to_bottom(true)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for (nivel, texto) in &self.registro {
                                let cor = match nivel {
                                    Nivel::Titulo => pal.texto,
                                    Nivel::Ok => pal.sucesso,
                                    Nivel::Erro => pal.erro,
                                    Nivel::Aviso => pal.acento,
                                    Nivel::Suave => pal.texto_suave,
                                };
                                let t = RichText::new(texto).monospace().color(cor);
                                ui.label(if *nivel == Nivel::Titulo {
                                    t.strong()
                                } else {
                                    t
                                });
                            }
                        });
                });
        }
    }

    fn faixa_de_progresso(&mut self, ui: &mut Ui, movimento: bool) {
        let pal = paleta(ui);
        let Some(t) = &self.trabalho else { return };
        let titulo = if t.status.is_empty() {
            t.etapa.clone()
        } else {
            t.status.clone()
        };
        let pct = t.fracao.map(|f| (f * 100.0).round() as u32);
        let mut partes = Vec::new();
        if let Some(p) = pct {
            partes.push(format!("{p}%"));
        }
        if !t.detalhe.is_empty() {
            partes.push(t.detalhe.clone());
        }
        if let Some(s) = t.restante() {
            partes.push(restante(s));
        }
        let lado = partes.join(" · ");
        let cancelando = t.cancelando;
        let rotulo_barra = match pct {
            Some(p) => format!("{}: {p}%", t.etapa),
            None => format!("{}: em andamento", t.etapa),
        };
        let fracao = t.fracao;
        let mut cancelar = false;
        ui.horizontal(|ui| {
            widgets::onda(ui, movimento);
            ui.label(RichText::new(titulo).color(pal.texto));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let rotulo = if cancelando {
                    "Cancelando…"
                } else {
                    "Cancelar"
                };
                if Botao::novo(rotulo)
                    .icone(Icone::Parar)
                    .ativo(!cancelando)
                    .mostrar(ui)
                    .clicked()
                {
                    cancelar = true;
                }
                ui.label(RichText::new(lado).color(pal.texto_suave));
            });
        });
        ui.add_space(4.0);
        widgets::barra(ui, fracao, movimento, &rotulo_barra);
        if cancelar {
            if let Some(t) = &mut self.trabalho {
                t.pedir_cancelamento();
            }
        }
    }
}
