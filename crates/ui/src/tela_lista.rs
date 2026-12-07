//! A biblioteca: migalhas, lista de pastas e arquivos, marcação e ações em lote.

use std::path::{Path, PathBuf};

use egui::{
    pos2, vec2, Align, CornerRadius, CursorIcon, Frame, Id, LayerId, Layout, Margin, Order, Panel,
    Popup, Rect, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, TextStyle, Ui, WidgetInfo,
};

use crate::app::{App, Dialogo};
use crate::formato::{plural, tamanho};
use crate::icones::{self, Icone};
use crate::marca;
use crate::tema::{mistura, paleta, Paleta};
use crate::widgets::{self, anel_de_foco, texto_cortado, Botao, Estilo, ALVO};

const ALTURA_LINHA: f32 = 60.0;

#[derive(Clone)]
enum Linha {
    Pasta {
        rel: PathBuf,
        caminho: PathBuf,
        nome: String,
        arquivos: usize,
    },
    Arquivo {
        caminho: PathBuf,
        nome: String,
        bytes: u64,
        onde: Option<String>,
    },
}

#[derive(Clone)]
enum AcaoPasta {
    Abrir(PathBuf),
    Renomear(PathBuf, String),
    Apagar(PathBuf),
}

impl App {
    pub(crate) fn biblioteca(&mut self, ui: &mut Ui, estreito: bool) {
        let ctx = ui.ctx().clone();
        let pal = paleta(ui);
        let ocupado = self.ocupado();

        ui.horizontal(|ui| {
            ui.label(RichText::new("Biblioteca").size(22.0).color(pal.texto));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if Botao::novo("")
                    .icone(Icone::Atualizar)
                    .rotulo("Atualizar a lista")
                    .mostrar(ui)
                    .on_hover_text("Atualizar a lista")
                    .clicked()
                {
                    self.atualizar();
                }
                if Botao::novo("Adicionar")
                    .icone(Icone::Mais)
                    .ativo(!ocupado)
                    .mostrar(ui)
                    .clicked()
                {
                    self.abrir_seletor_de_arquivos(&ctx);
                }
                if Botao::novo("Nova pasta")
                    .icone(Icone::Pasta)
                    .ativo(!self.buscando())
                    .mostrar(ui)
                    .clicked()
                {
                    self.dialogo = Some(Dialogo::NovaPasta {
                        nome: String::new(),
                        erro: None,
                    });
                    self.dialogo_novo = true;
                }
            });
        });

        self.faixa_de_aviso(ui, &pal);
        self.migalhas(ui, &pal);

        let linhas = self.linhas_visiveis();
        let arquivos_a_vista: Vec<PathBuf> = linhas
            .iter()
            .filter_map(|l| match l {
                Linha::Arquivo { caminho, .. } => Some(caminho.clone()),
                _ => None,
            })
            .collect();

        Panel::bottom("acoes_da_lista")
            .frame(Frame::new().inner_margin(Margin {
                top: 12,
                ..Default::default()
            }))
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| {
                self.acoes_em_lote(ui, &pal, &arquivos_a_vista, estreito)
            });

        if linhas.is_empty() {
            self.estado_vazio(ui, &pal);
        } else {
            self.lista(ui, &pal, &linhas);
        }
        self.sobreposicao_de_soltar(&ctx, &pal);
    }

    fn linhas_visiveis(&self) -> Vec<Linha> {
        if self.buscando() {
            return self
                .indice
                .buscar(&self.busca)
                .into_iter()
                .map(|a| Linha::Arquivo {
                    caminho: a.caminho.clone(),
                    nome: a.nome.clone(),
                    bytes: a.bytes,
                    onde: Some(
                        a.rel
                            .parent()
                            .filter(|p| !p.as_os_str().is_empty())
                            .map_or("entrada".to_string(), |p| p.display().to_string()),
                    ),
                })
                .collect();
        }
        let (pastas, arquivos) = self.indice.conteudo(&self.pasta);
        let mut v: Vec<Linha> = pastas
            .into_iter()
            .map(|p| Linha::Pasta {
                rel: p.rel.clone(),
                caminho: p.caminho.clone(),
                nome: p.nome.clone(),
                arquivos: p.arquivos,
            })
            .collect();
        v.extend(arquivos.into_iter().map(|a| Linha::Arquivo {
            caminho: a.caminho.clone(),
            nome: a.nome.clone(),
            bytes: a.bytes,
            onde: None,
        }));
        v
    }

    fn faixa_de_aviso(&mut self, ui: &mut Ui, pal: &Paleta) {
        let Some(aviso) = self.aviso.clone() else {
            return;
        };
        let mut fechar = false;
        Frame::new()
            .fill(mistura(pal.superficie, pal.erro, 0.10))
            .stroke(Stroke::new(1.0, pal.erro))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 120.0).max(120.0));
                        ui.label(RichText::new(&aviso.titulo).color(pal.texto).strong());
                        let corpo = [aviso.detalhe.as_str(), aviso.proximo.as_str()]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" ");
                        if !corpo.is_empty() {
                            ui.label(RichText::new(corpo).color(pal.texto_suave));
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if Botao::novo("Entendi").mostrar(ui).clicked() {
                            fechar = true;
                        }
                    });
                });
            });
        if fechar {
            self.aviso = None;
        }
        ui.add_space(4.0);
    }

    fn migalhas(&mut self, ui: &mut Ui, pal: &Paleta) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if self.buscando() {
                ui.label(
                    RichText::new(format!(
                        "Resultados para “{}” em toda a biblioteca",
                        self.busca.trim()
                    ))
                    .color(pal.texto_suave),
                );
                if Botao::novo("Limpar busca")
                    .estilo(Estilo::Texto)
                    .mostrar(ui)
                    .clicked()
                {
                    self.busca.clear();
                }
                return;
            }
            let mut degraus = vec![("entrada".to_string(), PathBuf::new())];
            let mut acumulado = PathBuf::new();
            for parte in self.pasta.components() {
                acumulado.push(parte);
                degraus.push((
                    parte.as_os_str().to_string_lossy().into_owned(),
                    acumulado.clone(),
                ));
            }
            let ultimo = degraus.len() - 1;
            for (i, (nome, rel)) in degraus.into_iter().enumerate() {
                if i > 0 {
                    let (r, _) = ui.allocate_exact_size(vec2(18.0, ALVO), Sense::hover());
                    icones::desenhar(ui, Icone::Seta, r.center(), pal.texto_fraco, 14.0);
                }
                if i == ultimo {
                    ui.label(RichText::new(nome).color(pal.texto).strong());
                } else if Botao::novo(&nome)
                    .estilo(Estilo::Texto)
                    .rotulo(&format!("Voltar para {nome}"))
                    .mostrar(ui)
                    .clicked()
                {
                    self.entrar(rel);
                }
            }
        });
        ui.add_space(4.0);
    }

    fn acoes_em_lote(&mut self, ui: &mut Ui, pal: &Paleta, visiveis: &[PathBuf], estreito: bool) {
        let ocupado = self.ocupado();
        let marcados = self.marcados_ordenados();
        let n = marcados.len();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let texto = if n == 0 {
                "Nada marcado".to_string()
            } else {
                format!(
                    "{} · {}",
                    plural(n, "marcado", "marcados"),
                    tamanho(self.tamanho_marcado())
                )
            };
            let largura = if estreito { 150.0 } else { 190.0 };
            ui.allocate_ui_with_layout(
                vec2(largura, ALVO),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(texto)
                            .color(if n == 0 { pal.texto_suave } else { pal.texto })
                            .strong(),
                    );
                },
            );
            let todos = !visiveis.is_empty() && visiveis.iter().all(|p| self.marcados.contains(p));
            let rotulo = if todos {
                "Desmarcar todos"
            } else {
                "Marcar todos"
            };
            if Botao::novo(rotulo)
                .ativo(!visiveis.is_empty())
                .mostrar(ui)
                .clicked()
            {
                self.marcar_visiveis(visiveis);
            }
            if Botao::novo("Mover…")
                .ativo(n > 0 && !ocupado)
                .mostrar(ui)
                .clicked()
            {
                let destinos = self.indice.destinos();
                self.dialogo = Some(Dialogo::Mover {
                    alvos: marcados.clone(),
                    destinos,
                    escolhido: 0,
                });
                self.dialogo_novo = true;
            }
            if Botao::novo("Apagar origem")
                .estilo(Estilo::Perigo)
                .ativo(n > 0 && !ocupado)
                .mostrar(ui)
                .clicked()
            {
                self.dialogo = Some(Dialogo::ApagarOrigem {
                    alvos: marcados.clone(),
                });
                self.dialogo_novo = true;
            }
            if Botao::novo("Limpar marcação")
                .ativo(n > 0)
                .mostrar(ui)
                .clicked()
            {
                self.marcados.clear();
            }
        });
    }

    fn lista(&mut self, ui: &mut Ui, pal: &Paleta, linhas: &[Linha]) {
        let mut acao: Option<AcaoPasta> = None;
        let mut alternar: Option<PathBuf> = None;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(ui, ALTURA_LINHA, linhas.len(), |ui, faixa| {
                for linha in &linhas[faixa] {
                    match linha {
                        Linha::Pasta {
                            rel,
                            caminho,
                            nome,
                            arquivos,
                        } => {
                            if let Some(a) = linha_de_pasta(ui, pal, rel, caminho, nome, *arquivos)
                            {
                                acao = Some(a);
                            }
                        }
                        Linha::Arquivo {
                            caminho,
                            nome,
                            bytes,
                            onde,
                        } => {
                            let marcado = self.marcados.contains(caminho);
                            if linha_de_arquivo(ui, pal, nome, *bytes, onde.as_deref(), marcado) {
                                alternar = Some(caminho.clone());
                            }
                        }
                    }
                }
            });
        if let Some(p) = alternar {
            self.alternar_marca(&p);
        }
        match acao {
            Some(AcaoPasta::Abrir(rel)) => self.entrar(rel),
            Some(AcaoPasta::Renomear(caminho, nome)) => {
                self.dialogo = Some(Dialogo::RenomearPasta {
                    caminho,
                    nome,
                    erro: None,
                });
                self.dialogo_novo = true;
            }
            Some(AcaoPasta::Apagar(caminho)) => {
                let dentro = self
                    .indice
                    .arquivos
                    .iter()
                    .filter(|a| a.caminho.starts_with(&caminho))
                    .count();
                self.dialogo = Some(Dialogo::ApagarPasta { caminho, dentro });
                self.dialogo_novo = true;
            }
            None => {}
        }
    }

    fn estado_vazio(&mut self, ui: &mut Ui, pal: &Paleta) {
        let ctx = ui.ctx().clone();
        let ocupado = self.ocupado();
        let (titulo, texto) = if self.buscando() {
            (
                format!("Nada encontrado para “{}”", self.busca.trim()),
                "A busca olha todas as pastas e ignora maiúsculas e acentos. Tente um pedaço menor do nome.".to_string(),
            )
        } else if self.indice.arquivos.is_empty() && self.pasta.as_os_str().is_empty() {
            (
                "Sua biblioteca está vazia".to_string(),
                "Adicione PDFs, Markdown ou textos. Eles ficam copiados na pasta entrada/. Depois é só marcar o que você quer ouvir e clicar em Narrar. Também dá para soltar arquivos aqui na janela.".to_string(),
            )
        } else {
            (
                "Esta pasta está vazia".to_string(),
                "Adicione arquivos aqui, ou use as migalhas acima para voltar.".to_string(),
            )
        };
        let buscando = self.buscando();
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.12).min(48.0));
            let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
            marca::barras(ui, r, pal.texto_fraco);
            ui.add_space(8.0);
            ui.label(RichText::new(titulo).size(22.0).color(pal.texto));
            ui.scope(|ui| {
                ui.set_max_width(440.0);
                ui.label(RichText::new(texto).color(pal.texto_suave));
            });
            ui.add_space(8.0);
            if buscando {
                if Botao::novo("Limpar busca")
                    .principal()
                    .mostrar(ui)
                    .clicked()
                {
                    self.busca.clear();
                }
            } else {
                if Botao::novo("Adicionar arquivos")
                    .principal()
                    .icone(Icone::Mais)
                    .ativo(!ocupado)
                    .mostrar(ui)
                    .clicked()
                {
                    self.abrir_seletor_de_arquivos(&ctx);
                }
                if Botao::novo("Criar uma pasta")
                    .icone(Icone::Pasta)
                    .mostrar(ui)
                    .clicked()
                {
                    self.dialogo = Some(Dialogo::NovaPasta {
                        nome: String::new(),
                        erro: None,
                    });
                    self.dialogo_novo = true;
                }
            }
        });
    }

    fn sobreposicao_de_soltar(&self, ctx: &egui::Context, pal: &Paleta) {
        if ctx.input(|i| i.raw.hovered_files.is_empty()) {
            return;
        }
        let tela = ctx.content_rect();
        let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("soltar")));
        p.rect_filled(tela, 0.0, pal.fundo.gamma_multiply(0.88));
        p.rect_stroke(
            tela.shrink(12.0),
            CornerRadius::same(16),
            Stroke::new(3.0, pal.acento),
            StrokeKind::Inside,
        );
        let destino = self.svc.curto(&self.pasta_aberta());
        p.text(
            tela.center(),
            egui::Align2::CENTER_CENTER,
            format!("Solte para adicionar em {destino}/"),
            TextStyle::Heading.resolve(&ctx.global_style()),
            pal.texto,
        );
    }
}

fn fundo_da_linha(ui: &Ui, pal: &Paleta, rect: Rect, resp: &egui::Response, marcado: bool) {
    let (fundo, borda) = if marcado {
        (pal.acento_suave(), Stroke::new(2.0, pal.acento))
    } else if resp.hovered() {
        (pal.superficie_2, Stroke::new(1.0, pal.linha))
    } else {
        (pal.superficie, Stroke::new(1.0, pal.linha))
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(10),
        fundo,
        borda,
        StrokeKind::Inside,
    );
    if resp.has_focus() {
        anel_de_foco(ui, rect, 10, false, pal);
    }
}

fn textos_da_linha(
    ui: &Ui,
    pal: &Paleta,
    rect: Rect,
    esquerda: f32,
    direita: f32,
    titulo: &str,
    legenda: &str,
) {
    let largura = (rect.right() - direita - (rect.left() + esquerda)).max(40.0);
    let g1 = texto_cortado(
        ui,
        titulo,
        TextStyle::Body.resolve(ui.style()),
        pal.texto,
        largura,
    );
    let g2 = texto_cortado(
        ui,
        legenda,
        TextStyle::Small.resolve(ui.style()),
        pal.texto_suave,
        largura,
    );
    let topo = rect.center().y - (g1.size().y + 2.0 + g2.size().y) / 2.0;
    let abaixo = topo + g1.size().y + 2.0;
    ui.painter()
        .galley(pos2(rect.left() + esquerda, topo), g1, pal.texto);
    ui.painter()
        .galley(pos2(rect.left() + esquerda, abaixo), g2, pal.texto_suave);
}

/// Devolve `true` quando a linha foi clicada.
fn linha_de_arquivo(
    ui: &mut Ui,
    pal: &Paleta,
    nome: &str,
    bytes: u64,
    onde: Option<&str>,
    marcado: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(
        vec2(ui.available_width(), ALTURA_LINHA - 8.0),
        Sense::click(),
    );
    fundo_da_linha(ui, pal, rect, &resp, marcado);

    let caixa = Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), vec2(22.0, 22.0));
    if marcado {
        ui.painter()
            .rect_filled(caixa, CornerRadius::same(6), pal.acento);
        widgets::marca_de_certo(ui, caixa.center(), pal.sobre_acento, 1.0);
    } else {
        ui.painter().rect(
            caixa,
            CornerRadius::same(6),
            pal.superficie,
            Stroke::new(2.0, pal.texto_fraco),
            StrokeKind::Inside,
        );
    }

    let ext = nome.rsplit('.').next().unwrap_or("").to_uppercase();
    let g = ui
        .painter()
        .layout_no_wrap(ext, TextStyle::Small.resolve(ui.style()), pal.texto_suave);
    let chip = Rect::from_center_size(
        pos2(
            rect.right() - 16.0 - (g.size().x + 16.0) / 2.0,
            rect.center().y,
        ),
        vec2(g.size().x + 16.0, 24.0),
    );
    ui.painter().rect(
        chip,
        CornerRadius::same(6),
        pal.superficie_2,
        Stroke::new(1.0, pal.linha),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(chip.center() - g.size() / 2.0, g, pal.texto_suave);

    let mut legenda = tamanho(bytes);
    if let Some(o) = onde {
        legenda = format!("{legenda} · {o}");
    }
    textos_da_linha(ui, pal, rect, 52.0, chip.width() + 28.0, nome, &legenda);

    let rotulo = format!("{nome}, {legenda}");
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, marcado, rotulo.clone()));
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn linha_de_pasta(
    ui: &mut Ui,
    pal: &Paleta,
    rel: &Path,
    caminho: &Path,
    nome: &str,
    arquivos: usize,
) -> Option<AcaoPasta> {
    let (rect, resp) = ui.allocate_exact_size(
        vec2(ui.available_width(), ALTURA_LINHA - 8.0),
        Sense::click(),
    );
    fundo_da_linha(ui, pal, rect, &resp, false);
    icones::desenhar(
        ui,
        Icone::Pasta,
        pos2(rect.left() + 28.0, rect.center().y),
        pal.acento,
        24.0,
    );

    let mais = Rect::from_center_size(pos2(rect.right() - 28.0, rect.center().y), vec2(40.0, 40.0));
    let legenda = format!("{} · abrir", plural(arquivos, "arquivo", "arquivos"));
    textos_da_linha(ui, pal, rect, 52.0, 60.0, nome, &legenda);

    let id_mais = Id::unique(("mais", caminho));
    let r_mais = ui.interact(mais, id_mais, Sense::click());
    if r_mais.hovered() || r_mais.has_focus() {
        ui.painter()
            .rect_filled(mais.shrink(2.0), CornerRadius::same(8), pal.linha);
    }
    icones::desenhar(ui, Icone::Reticencias, mais.center(), pal.texto_suave, 18.0);
    if r_mais.has_focus() {
        anel_de_foco(ui, mais, 8, false, pal);
    }
    let rotulo_mais = format!("Mais ações da pasta {nome}");
    r_mais.widget_info(|| WidgetInfo::labeled(Role::Button, true, rotulo_mais.clone()));

    let mut acao = None;
    let mut menu = |ui: &mut Ui| {
        if ui.button("Abrir").clicked() {
            acao = Some(AcaoPasta::Abrir(rel.to_path_buf()));
            ui.close();
        }
        if ui.button("Renomear…").clicked() {
            acao = Some(AcaoPasta::Renomear(caminho.to_path_buf(), nome.to_string()));
            ui.close();
        }
        if ui.button("Apagar pasta…").clicked() {
            acao = Some(AcaoPasta::Apagar(caminho.to_path_buf()));
            ui.close();
        }
    };
    Popup::menu(&r_mais).show(&mut menu);
    resp.context_menu(&mut menu);

    let rotulo = format!("Pasta {nome}, {legenda}");
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, rotulo.clone()));
    if acao.is_none()
        && resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
        && !r_mais.contains_pointer()
    {
        acao = Some(AcaoPasta::Abrir(rel.to_path_buf()));
    }
    acao
}
