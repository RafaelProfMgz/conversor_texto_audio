//! Janela do narrar (egui). A lógica de áudio e de arquivos vem de `narrar-nucleo` e
//! `narrar-voz`, sempre por `Servico`.

pub mod app;
pub mod biblioteca;
pub mod colisao;
pub mod demo;
pub mod formato;
pub mod icones;
pub mod marca;
pub mod mensagens;
pub mod servico;
pub mod tela;
mod tela_dialogos;
mod tela_lista;
mod tela_painel;
mod tela_rodape;
pub mod tema;
pub mod trabalho;
pub mod widgets;

#[cfg(test)]
mod testes_de_tela;

use std::sync::Arc;

use app::App;
use servico::{Servico, ServicoReal};

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.desenhar(ui);
    }
}

/// `NARRAR_DEMO=1` troca o núcleo e a voz por dados falsos.
pub fn criar_servico() -> Result<Arc<dyn Servico>, String> {
    if demo::ativo() {
        return Ok(Arc::new(demo::DemoServico::novo()));
    }
    ServicoReal::novo()
        .map(|s| Arc::new(s) as Arc<dyn Servico>)
        .map_err(|e| format!("Não consegui preparar as pastas do narrar: {e}"))
}

pub fn executar(servico: Arc<dyn Servico>) -> eframe::Result {
    let opcoes = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("narrar")
            .with_app_id("narrar-ui")
            .with_inner_size([1180.0, 780.0])
            .with_min_inner_size([560.0, 560.0])
            .with_icon(marca::icone(128)),
        ..Default::default()
    };
    eframe::run_native(
        "narrar",
        opcoes,
        Box::new(move |cc| Ok(Box::new(App::novo(&cc.egui_ctx, servico)))),
    )
}
