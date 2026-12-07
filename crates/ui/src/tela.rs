//! Distribuição da janela: topo, biblioteca à esquerda, painel Narração à direita
//! (ou numa faixa embaixo, em janela estreita) e a barra de progresso no pé.

use egui::{vec2, Align, Frame, Id, Layout, Margin, Panel, ScrollArea, TextEdit, Ui};
use narrar_nucleo::caminhos::Tema;

use crate::app::App;
use crate::icones::Icone;
use crate::marca;
use crate::tema::{paleta, Paleta};
use crate::widgets::{Botao, ALVO};

pub const LARGURA_ESTREITA: f32 = 900.0;
pub const ID_BUSCA: &str = "campo_de_busca";

impl App {
    pub fn desenhar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.preparar(&ctx);
        let pal = Paleta::de(ctx.theme());
        let estreito = ctx.content_rect().width() < LARGURA_ESTREITA;

        Panel::top("topo")
            .frame(
                Frame::new()
                    .fill(pal.fundo)
                    .inner_margin(Margin::symmetric(20, 12)),
            )
            .show_separator_line(false)
            .show(ui, |ui| self.topo(ui, estreito));

        Panel::bottom("rodape")
            .frame(
                Frame::new()
                    .fill(pal.superficie)
                    .inner_margin(Margin::symmetric(20, 12)),
            )
            .show(ui, |ui| self.rodape(ui));

        let painel = Frame::new()
            .fill(pal.superficie)
            .inner_margin(Margin::same(20));
        let acoes = Frame::new().inner_margin(Margin {
            top: 12,
            ..Default::default()
        });
        if estreito {
            Panel::bottom("narracao_faixa")
                .frame(painel)
                .resizable(true)
                .default_size(360.0)
                .size_range(220.0..=560.0)
                .show(ui, |ui| self.conteudo_do_painel(ui, true, acoes));
        } else {
            Panel::right("narracao")
                .frame(painel)
                .resizable(false)
                .exact_size(400.0)
                .show(ui, |ui| self.conteudo_do_painel(ui, false, acoes));
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(pal.fundo).inner_margin(Margin::same(20)))
            .show(ui, |ui| self.biblioteca(ui, estreito));

        self.dialogos(&ctx);
        self.fim_do_quadro(&ctx);
    }

    fn conteudo_do_painel(&mut self, ui: &mut Ui, compacto: bool, acoes: Frame) {
        Panel::bottom("narracao_acoes")
            .frame(acoes)
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| self.bloco_acoes(ui, compacto));
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| self.painel(ui, compacto));
    }

    fn topo(&mut self, ui: &mut Ui, estreito: bool) {
        let pal = paleta(ui);
        let escuro = ui.ctx().theme() == egui::Theme::Dark;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            marca::desenhar(ui);
            let reservado = if estreito { 230.0 } else { 280.0 };
            let largura = (ui.available_width() - reservado).clamp(150.0, 440.0);
            ui.add_space(8.0);
            let id = Id::unique(ID_BUSCA);
            let edit = TextEdit::singleline(&mut self.busca)
                .id(id)
                .hint_text("Buscar em toda a biblioteca")
                .desired_width(largura)
                .min_size(vec2(largura, ALVO))
                .margin(Margin::symmetric(12, 10));
            let resp = ui.add(edit);
            if self.pedir_foco_busca {
                self.pedir_foco_busca = false;
                resp.request_focus();
                if let Some(mut estado) = egui::TextEdit::load_state(ui.ctx(), id) {
                    estado
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(self.busca.chars().count()),
                        )));
                    estado.store(ui.ctx(), id);
                }
            }
            if resp.has_focus() {
                crate::widgets::anel_de_foco(ui, resp.rect, 8, true, &pal);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if Botao::novo("Ajustes")
                    .icone(Icone::Ajustes)
                    .mostrar(ui)
                    .clicked()
                {
                    self.dialogo = Some(crate::app::Dialogo::Ajustes);
                    self.dialogo_novo = true;
                }
                let (icone, nome) = if escuro {
                    (Icone::Sol, "Mudar para o tema claro")
                } else {
                    (Icone::Lua, "Mudar para o tema escuro")
                };
                let r = Botao::novo("")
                    .icone(icone)
                    .rotulo(nome)
                    .mostrar(ui)
                    .on_hover_text(nome);
                if r.clicked() {
                    self.cfg.tema = if escuro { Tema::Claro } else { Tema::Escuro };
                }
            });
        });
    }
}
