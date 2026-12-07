//! Caixas de diálogo (modais). Esc fecha; o foco começa no campo ou no botão mais seguro.

use std::path::Path;

use egui::{
    vec2, Align, Color32, Context, CornerRadius, Frame, Id, Layout, Margin, Modal, RichText,
    ScrollArea, Stroke, TextEdit, Ui,
};

use crate::app::{App, Dialogo};
use crate::colisao::Acao;
use crate::formato::{megabytes, nome_do_motor, plural};
use crate::tema::{paleta, Paleta, ESCALA_MAX, ESCALA_MIN};
use crate::widgets::{self, Botao, Estilo};
use narrar_nucleo::caminhos::Tema;

enum Saida {
    Nada,
    Fechar,
    Confirmar,
}

fn modal<R>(
    ctx: &Context,
    id: &str,
    largura: f32,
    conteudo: impl FnOnce(&mut Ui) -> R,
) -> egui::ModalResponse<R> {
    let pal = Paleta::de(ctx.theme());
    let largura = largura.min(ctx.content_rect().width() - 48.0);
    Modal::new(Id::unique(id))
        .backdrop_color(Color32::from_black_alpha(if pal.escuro { 170 } else { 90 }))
        .frame(
            Frame::new()
                .fill(pal.superficie)
                .stroke(Stroke::new(1.0, pal.linha))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(24))
                .shadow(ctx.global_style().visuals.window_shadow),
        )
        .show(ctx, |ui| {
            ui.set_width(largura);
            conteudo(ui)
        })
}

fn titulo(ui: &mut Ui, texto: &str) {
    let pal = paleta(ui);
    ui.label(RichText::new(texto).size(22.0).color(pal.texto));
    ui.add_space(4.0);
}

fn texto(ui: &mut Ui, t: impl Into<String>) {
    let pal = paleta(ui);
    ui.label(RichText::new(t.into()).color(pal.texto_suave));
}

fn botoes(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    ui.add_space(12.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        f(ui);
    });
}

impl App {
    pub(crate) fn dialogos(&mut self, ctx: &Context) {
        let Some(mut d) = self.dialogo.take() else {
            return;
        };
        let novo = std::mem::take(&mut self.dialogo_novo);
        let mut manter = true;
        match &mut d {
            Dialogo::NovaPasta { nome, erro } => {
                let dentro = format!("Dentro de {}/", self.svc.curto(&self.pasta_aberta()));
                match campo_de_nome(
                    ctx,
                    "nova_pasta",
                    "Nova pasta",
                    &dentro,
                    "Criar pasta",
                    nome,
                    erro,
                    novo,
                ) {
                    Saida::Fechar => manter = false,
                    Saida::Confirmar => match self.criar_pasta(nome) {
                        Ok(()) => manter = false,
                        Err(e) => *erro = Some(e),
                    },
                    Saida::Nada => {}
                }
            }
            Dialogo::RenomearPasta {
                caminho,
                nome,
                erro,
            } => {
                match campo_de_nome(
                    ctx,
                    "renomear",
                    "Renomear a pasta",
                    "Escolha o novo nome.",
                    "Renomear",
                    nome,
                    erro,
                    novo,
                ) {
                    Saida::Fechar => manter = false,
                    Saida::Confirmar => {
                        let c = caminho.clone();
                        match self.renomear_pasta(&c, nome) {
                            Ok(()) => manter = false,
                            Err(e) => *erro = Some(e),
                        }
                    }
                    Saida::Nada => {}
                }
            }
            Dialogo::ApagarPasta { caminho, dentro } => {
                let nome = caminho
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let aviso = if *dentro == 0 {
                    format!("Apagar a pasta vazia “{nome}”? Isso não pode ser desfeito.")
                } else {
                    format!(
                        "Apagar a pasta “{nome}” e {} dentro dela? Isso não pode ser desfeito.",
                        plural(*dentro, "arquivo", "arquivos")
                    )
                };
                match confirmar(
                    ctx,
                    "apagar_pasta",
                    "Apagar pasta",
                    &aviso,
                    "Apagar pasta",
                    novo,
                ) {
                    Saida::Fechar => manter = false,
                    Saida::Confirmar => {
                        let c = caminho.clone();
                        self.apagar_pasta(&c);
                        manter = false;
                    }
                    Saida::Nada => {}
                }
            }
            Dialogo::ApagarOrigem { alvos } => {
                let mut aviso = format!(
                    "Apagar {} de origem do disco? Isso não pode ser desfeito. O áudio já gerado em saida/ fica.\n",
                    plural(alvos.len(), "arquivo", "arquivos")
                );
                for a in alvos.iter().take(6) {
                    aviso += &format!("\n  {}", self.svc.curto(a));
                }
                if alvos.len() > 6 {
                    aviso += &format!("\n  … e mais {}", alvos.len() - 6);
                }
                match confirmar(
                    ctx,
                    "apagar_origem",
                    "Apagar arquivos de origem",
                    &aviso,
                    "Apagar origem",
                    novo,
                ) {
                    Saida::Fechar => manter = false,
                    Saida::Confirmar => {
                        let a = alvos.clone();
                        self.apagar_origem(&a);
                        manter = false;
                    }
                    Saida::Nada => {}
                }
            }
            Dialogo::Mover {
                alvos,
                destinos,
                escolhido,
            } => {
                let rotulos: Vec<(String, usize)> =
                    destinos.iter().map(|p| self.rotulo_de_pasta(p)).collect();
                match escolher_pasta(ctx, alvos.len(), &rotulos, escolhido) {
                    Saida::Fechar => manter = false,
                    Saida::Confirmar => {
                        let (a, destino) = (alvos.clone(), destinos[*escolhido].clone());
                        self.mover(&a, &destino);
                        manter = false;
                    }
                    Saida::Nada => {}
                }
            }
            Dialogo::Colisao {
                destino,
                com_indice,
                restantes,
                todos,
            } => {
                if let Some(acao) = perguntar_colisao(ctx, destino, com_indice, *restantes, todos) {
                    let t = *todos;
                    manter = false;
                    self.seguir_colisoes(Some((acao, t)));
                }
            }
            Dialogo::ConfirmarModelo { motor, bytes, .. } => {
                let voz = nome_do_motor(*motor);
                let msg = format!(
                    "A voz {voz} precisa baixar o modelo dela ({}), uma única vez. Depois funciona sem internet.",
                    megabytes(*bytes)
                );
                let titulo = format!("Baixar o modelo da voz {voz}?");
                match confirmar_neutro(
                    ctx,
                    "modelo",
                    &titulo,
                    &msg,
                    "Baixar agora",
                    "Agora não",
                    novo,
                ) {
                    Saida::Fechar => manter = false,
                    Saida::Confirmar => {
                        if let Dialogo::ConfirmarModelo { depois, motor, .. } = d {
                            self.modelo_confirmado(ctx, depois, motor);
                        }
                        return;
                    }
                    Saida::Nada => {}
                }
            }
            Dialogo::Ajustes => {
                if self.ajustes(ctx) {
                    manter = false;
                }
            }
        }
        if manter && self.dialogo.is_none() {
            self.dialogo = Some(d);
        }
    }

    fn rotulo_de_pasta(&self, p: &Path) -> (String, usize) {
        let raiz = &self.svc.pastas().entrada;
        if p == raiz {
            ("entrada (raiz)".into(), self.indice.arquivos.len())
        } else {
            let rel = p.strip_prefix(raiz).unwrap_or(p);
            let n = self
                .indice
                .pastas
                .iter()
                .find(|x| x.caminho == p)
                .map_or(0, |x| x.arquivos);
            (rel.display().to_string(), n)
        }
    }

    fn ajustes(&mut self, ctx: &Context) -> bool {
        let mut fechar = false;
        let pasta = self.svc.pastas().raiz.display().to_string();
        let r = modal(ctx, "ajustes", 460.0, |ui| {
            titulo(ui, "Ajustes");
            widgets::rotulo_de_campo(ui, "Tema");
            widgets::segmento(
                ui,
                &[
                    (Tema::Sistema, "Sistema"),
                    (Tema::Escuro, "Escuro"),
                    (Tema::Claro, "Claro"),
                ],
                &mut self.cfg.tema,
                true,
            );
            ui.add_space(12.0);
            widgets::rotulo_de_campo(ui, "Tamanho do texto");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let pct = (self.cfg.escala_texto * 100.0).round() as i32;
                if Botao::novo("A−")
                    .rotulo("Diminuir o texto")
                    .ativo(self.cfg.escala_texto > ESCALA_MIN + 0.001)
                    .mostrar(ui)
                    .clicked()
                {
                    self.cfg.escala_texto =
                        ((self.cfg.escala_texto * 10.0).round() / 10.0 - 0.1).max(ESCALA_MIN);
                }
                let pal = paleta(ui);
                ui.label(RichText::new(format!("{pct}%")).color(pal.texto).size(18.0));
                if Botao::novo("A+")
                    .rotulo("Aumentar o texto")
                    .ativo(self.cfg.escala_texto < ESCALA_MAX - 0.001)
                    .mostrar(ui)
                    .clicked()
                {
                    self.cfg.escala_texto =
                        ((self.cfg.escala_texto * 10.0).round() / 10.0 + 0.1).min(ESCALA_MAX);
                }
                if Botao::novo("Normal")
                    .ativo((self.cfg.escala_texto - 1.0).abs() > 0.001)
                    .mostrar(ui)
                    .clicked()
                {
                    self.cfg.escala_texto = 1.0;
                }
            });
            ui.add_space(8.0);
            widgets::caixa(
                ui,
                &mut self.reduzir_movimento,
                "Reduzir movimento (sem ondas animadas)",
            );
            ui.add_space(4.0);
            widgets::legenda(ui, format!("Seus arquivos ficam em {pasta}"));
            botoes(ui, |ui| {
                let r = Botao::novo("Fechar").principal().mostrar(ui);
                if r.clicked() {
                    fechar = true;
                }
            });
        });
        fechar || r.should_close()
    }
}

#[allow(clippy::too_many_arguments)]
fn campo_de_nome(
    ctx: &Context,
    id: &str,
    titulo_: &str,
    dica: &str,
    acao: &str,
    nome: &mut String,
    erro: &mut Option<String>,
    novo: bool,
) -> Saida {
    let mut saida = Saida::Nada;
    let r = modal(ctx, id, 420.0, |ui| {
        let pal = paleta(ui);
        titulo(ui, titulo_);
        texto(ui, dica);
        ui.add_space(8.0);
        let edit = TextEdit::singleline(nome)
            .hint_text("Nome da pasta")
            .desired_width(f32::INFINITY)
            .min_size(vec2(0.0, 40.0))
            .margin(Margin::symmetric(12, 10));
        let resp = ui.add(edit);
        if novo {
            resp.request_focus();
        }
        if resp.has_focus() {
            widgets::anel_de_foco(ui, resp.rect, 8, true, &pal);
        }
        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            saida = Saida::Confirmar;
        }
        if let Some(e) = erro.as_ref() {
            ui.add_space(4.0);
            ui.label(RichText::new(e).color(pal.erro));
        }
        botoes(ui, |ui| {
            if Botao::novo(acao).principal().mostrar(ui).clicked() {
                saida = Saida::Confirmar;
            }
            if Botao::novo("Cancelar").mostrar(ui).clicked() {
                saida = Saida::Fechar;
            }
        });
    });
    if r.should_close() {
        saida = Saida::Fechar;
    }
    saida
}

fn confirmar(ctx: &Context, id: &str, titulo_: &str, msg: &str, acao: &str, novo: bool) -> Saida {
    let mut saida = Saida::Nada;
    let r = modal(ctx, id, 460.0, |ui| {
        titulo(ui, titulo_);
        texto(ui, msg);
        botoes(ui, |ui| {
            if Botao::novo(acao)
                .estilo(Estilo::Perigo)
                .mostrar(ui)
                .clicked()
            {
                saida = Saida::Confirmar;
            }
            let cancelar = Botao::novo("Cancelar").mostrar(ui);
            if novo {
                cancelar.request_focus();
            }
            if cancelar.clicked() {
                saida = Saida::Fechar;
            }
        });
    });
    if r.should_close() {
        saida = Saida::Fechar;
    }
    saida
}

fn confirmar_neutro(
    ctx: &Context,
    id: &str,
    titulo_: &str,
    msg: &str,
    acao: &str,
    recusa: &str,
    novo: bool,
) -> Saida {
    let mut saida = Saida::Nada;
    let r = modal(ctx, id, 460.0, |ui| {
        titulo(ui, titulo_);
        texto(ui, msg);
        botoes(ui, |ui| {
            let ok = Botao::novo(acao).principal().mostrar(ui);
            if novo {
                ok.request_focus();
            }
            if ok.clicked() {
                saida = Saida::Confirmar;
            }
            if Botao::novo(recusa).mostrar(ui).clicked() {
                saida = Saida::Fechar;
            }
        });
    });
    if r.should_close() {
        saida = Saida::Fechar;
    }
    saida
}

fn escolher_pasta(
    ctx: &Context,
    quantos: usize,
    pastas: &[(String, usize)],
    escolhido: &mut usize,
) -> Saida {
    let mut saida = Saida::Nada;
    let r = modal(ctx, "mover", 460.0, |ui| {
        titulo(
            ui,
            &format!(
                "Mover {} para qual pasta?",
                plural(quantos, "arquivo", "arquivos")
            ),
        );
        ScrollArea::vertical()
            .max_height(300.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (i, (nome, n)) in pastas.iter().enumerate() {
                    let legenda = plural(*n, "arquivo", "arquivos");
                    let largura = ui.available_width() - 12.0;
                    if widgets::cartao_de_escolha(ui, largura, *escolhido == i, nome, &legenda)
                        .clicked()
                    {
                        *escolhido = i;
                    }
                }
            });
        botoes(ui, |ui| {
            if Botao::novo("Mover").principal().mostrar(ui).clicked() {
                saida = Saida::Confirmar;
            }
            if Botao::novo("Cancelar").mostrar(ui).clicked() {
                saida = Saida::Fechar;
            }
        });
    });
    if r.should_close() {
        saida = Saida::Fechar;
    }
    saida
}

fn perguntar_colisao(
    ctx: &Context,
    destino: &Path,
    com_indice: &Path,
    restantes: usize,
    todos: &mut bool,
) -> Option<Acao> {
    let mut resposta = None;
    let r = modal(ctx, "colisao", 480.0, |ui| {
        titulo(ui, "Esse arquivo já existe");
        let pal = paleta(ui);
        ui.label(
            RichText::new(destino.file_name().unwrap_or_default().to_string_lossy())
                .color(pal.texto),
        );
        texto(
            ui,
            format!(
                "Com índice ele vira: {}",
                com_indice.file_name().unwrap_or_default().to_string_lossy()
            ),
        );
        if restantes > 0 {
            ui.add_space(8.0);
            widgets::caixa(
                ui,
                todos,
                &format!("Fazer o mesmo com os próximos {restantes}"),
            );
        }
        botoes(ui, |ui| {
            let indice = Botao::novo("Salvar com índice").principal().mostrar(ui);
            if indice.clicked() {
                resposta = Some(Acao::Indice);
            }
            if Botao::novo("Sobrescrever").mostrar(ui).clicked() {
                resposta = Some(Acao::Sobrescrever);
            }
            if Botao::novo("Cancelar").mostrar(ui).clicked() {
                resposta = Some(Acao::Cancelar);
            }
        });
    });
    if r.should_close() {
        *todos = false;
        resposta = Some(Acao::Cancelar);
    }
    resposta
}
