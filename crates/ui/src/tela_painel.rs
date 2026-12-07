//! O painel Narração: motor, voz, ritmo, formato e as ações principais.

use egui::{vec2, RichText, Ui};
use narrar_nucleo::caminhos::{Formato, Motor};

use crate::app::App;
use crate::formato::{megabytes, nome_do_motor, plural};
use crate::icones::Icone;
use crate::tema::paleta;
use crate::widgets::{self, Botao};

const RITMOS: [(&str, &str, &str); 3] = [
    ("ok", "ok", "cerca de 168 palavras por minuto"),
    (
        "pausado",
        "pausado",
        "cerca de 153 palavras por minuto, o ritmo de audiolivro",
    ),
    ("calmo", "calmo", "cerca de 145 palavras por minuto"),
];

impl App {
    pub(crate) fn painel(&mut self, ui: &mut Ui, compacto: bool) {
        let pal = paleta(ui);
        ui.label(RichText::new("Narração").size(22.0).color(pal.texto));
        ui.add_space(4.0);
        if compacto && ui.available_width() > 600.0 {
            ui.columns(2, |colunas| {
                self.bloco_motor(&mut colunas[0]);
                self.bloco_voz(&mut colunas[0]);
                self.bloco_ritmo(&mut colunas[1]);
                self.bloco_formato(&mut colunas[1]);
                self.bloco_opcoes(&mut colunas[1]);
            });
        } else {
            self.bloco_motor(ui);
            self.bloco_voz(ui);
            self.bloco_ritmo(ui);
            self.bloco_formato(ui);
            self.bloco_opcoes(ui);
        }
    }

    fn bloco_motor(&mut self, ui: &mut Ui) {
        let pal = paleta(ui);
        widgets::rotulo_de_campo(ui, "Motor");
        widgets::segmento(
            ui,
            &[
                (Motor::Piper, nome_do_motor(Motor::Piper)),
                (Motor::Ia, nome_do_motor(Motor::Ia)),
                (Motor::Qwen3, nome_do_motor(Motor::Qwen3)),
            ],
            &mut self.cfg.engine,
            true,
        );
        match self.cfg.engine {
            Motor::Piper => widgets::legenda(
                ui,
                "Piper, cerca de 25 vezes mais rápida que o áudio. Já vem instalada.",
            ),
            Motor::Ia if self.ia_pronta => widgets::legenda(
                ui,
                "Voz de IA, mais natural. Cerca de 4 vezes o tempo real.",
            ),
            Motor::Qwen3 if self.qwen3_pronta => widgets::legenda(
                ui,
                "Voz expressiva (Qwen3-TTS). Mais lenta que o áudio: cerca de 0,7 vez o tempo real na CPU.",
            ),
            motor => {
                let falta = self.modelo_falta(motor);
                let voz = nome_do_motor(motor);
                widgets::cartao(&pal)
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(format!("Falta baixar o modelo ({}).", megabytes(falta)))
                                .color(pal.texto)
                                .strong(),
                        );
                        widgets::legenda(
                            ui,
                            format!("É só uma vez. Depois a voz {voz} funciona sem internet."),
                        );
                        if motor == Motor::Qwen3 {
                            widgets::legenda(
                                ui,
                                "Expressiva é a mais lenta: cerca de 0,7 vez o tempo real na CPU.",
                            );
                        }
                        let rotulo = format!("Baixar modelo ({})", megabytes(falta));
                        if Botao::novo(&rotulo)
                            .ativo(!self.ocupado())
                            .mostrar(ui)
                            .clicked()
                        {
                            self.iniciar_download();
                        }
                    });
            }
        }
        ui.add_space(8.0);
    }

    fn bloco_voz(&mut self, ui: &mut Ui) {
        let pal = paleta(ui);
        widgets::rotulo_de_campo(ui, "Voz");
        let vozes: Vec<(String, String, String)> = self
            .vozes_do_motor()
            .into_iter()
            .map(|v| (v.id.clone(), v.nome.clone(), v.descricao.clone()))
            .collect();
        if vozes.is_empty() {
            match self.cfg.engine {
                Motor::Piper => {
                    widgets::legenda(
                        ui,
                        "Nenhuma voz instalada. Copie os modelos .onnx para a pasta vozes/.",
                    );
                    if Botao::novo("Abrir a pasta de vozes").mostrar(ui).clicked() {
                        let p = self.svc.pastas().vozes.clone();
                        self.abrir_pasta(&p);
                    }
                }
                Motor::Ia | Motor::Qwen3 => {
                    widgets::legenda(
                        ui,
                        format!(
                            "As vozes {} aparecem depois que o modelo for baixado.",
                            nome_do_motor(self.cfg.engine)
                        ),
                    );
                }
            }
            ui.add_space(8.0);
            return;
        }
        let atual = self.voz_atual().to_string();
        let vao = ui.spacing().item_spacing.x;
        let largura = ((ui.available_width() - vao) / 2.0).floor().max(120.0);
        let mut escolhida = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(vao, 8.0);
            for (id, nome, descricao) in &vozes {
                if widgets::cartao_de_escolha(ui, largura, *id == atual, nome, descricao).clicked()
                {
                    escolhida = Some(id.clone());
                }
            }
        });
        if let Some(id) = escolhida {
            match self.cfg.engine {
                Motor::Piper => self.cfg.voz = id,
                Motor::Ia => self.cfg.voz_ia = id,
                Motor::Qwen3 => self.cfg.voz_qwen3 = id,
            }
        }
        let _ = pal;
        ui.add_space(8.0);
    }

    fn bloco_ritmo(&mut self, ui: &mut Ui) {
        if self.cfg.engine == Motor::Piper {
            return;
        }
        widgets::rotulo_de_campo(ui, "Ritmo");
        let opcoes: Vec<(&str, &str)> = RITMOS.iter().map(|(v, r, _)| (*v, *r)).collect();
        let mut atual = RITMOS
            .iter()
            .find(|(v, _, _)| *v == self.cfg.ritmo)
            .map_or("pausado", |(v, _, _)| *v);
        if widgets::segmento(ui, &opcoes, &mut atual, true) {
            self.cfg.ritmo = atual.to_string();
        }
        let dica = RITMOS
            .iter()
            .find(|(v, _, _)| *v == atual)
            .map_or("", |(_, _, d)| *d);
        if self.cfg.engine == Motor::Qwen3 {
            widgets::legenda(ui, format!("{atual}: muda só as pausas entre as frases"));
        } else {
            widgets::legenda(ui, format!("{atual}: {dica}"));
        }
        ui.add_space(8.0);
    }

    fn bloco_formato(&mut self, ui: &mut Ui) {
        widgets::rotulo_de_campo(ui, "Formato do áudio");
        widgets::segmento(
            ui,
            &[(Formato::Mp3, "MP3"), (Formato::Wav, "WAV")],
            &mut self.cfg.formato,
            true,
        );
        if !self.ffmpeg && self.cfg.formato == Formato::Mp3 {
            widgets::legenda(
                ui,
                "Sem o ffmpeg nesta máquina, o MP3 sai como WAV. Instale o ffmpeg para gerar MP3.",
            );
        }
        ui.add_space(8.0);
    }

    fn bloco_opcoes(&mut self, ui: &mut Ui) {
        widgets::caixa(
            ui,
            &mut self.guardar_texto,
            "Salvar também o texto limpo em texto/",
        );
        let rotulo = format!(
            "Aplicar a tabela de pronúncia ({})",
            plural(self.pronuncia_n, "entrada", "entradas")
        );
        widgets::caixa(ui, &mut self.cfg.aplicar_pronuncia, &rotulo);
        ui.add_space(8.0);
    }

    pub(crate) fn bloco_acoes(&mut self, ui: &mut Ui, compacto: bool) {
        let ctx = ui.ctx().clone();
        let n = self.marcados.len();
        let ocupado = self.ocupado();
        let rotulo = if self.trabalho.is_some() {
            "Trabalhando…".to_string()
        } else {
            match n {
                0 => "Narrar".to_string(),
                1 => "Narrar 1 arquivo".to_string(),
                n => format!("Narrar {n} arquivos"),
            }
        };
        let mut narrar = false;
        let mut amostra = false;
        let mut converter = false;
        let em_linha = compacto && ui.available_width() > 560.0;
        let principal = Botao::novo(&rotulo)
            .principal()
            .icone(Icone::Tocar)
            .altura(48.0)
            .ativo(self.pode_narrar());
        let secundarios = |ui: &mut Ui, amostra: &mut bool, converter: &mut bool| {
            *amostra = Botao::novo("Ouvir amostra")
                .icone(Icone::Tocar)
                .ativo(!ocupado)
                .mostrar(ui)
                .clicked();
            *converter = Botao::novo("Só converter para texto")
                .ativo(!ocupado && n > 0)
                .mostrar(ui)
                .clicked();
        };
        if em_linha {
            ui.horizontal(|ui| {
                narrar = principal.mostrar(ui).clicked();
                secundarios(ui, &mut amostra, &mut converter);
            });
        } else {
            narrar = principal.cheio().mostrar(ui).clicked();
            let dica = if n == 0 && !ocupado {
                "Marque arquivos na biblioteca para narrar."
            } else {
                "Ctrl+Enter narra. Esc cancela."
            };
            widgets::legenda(ui, dica);
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| secundarios(ui, &mut amostra, &mut converter));
        }
        if narrar {
            self.iniciar_narrar();
        }
        if amostra {
            self.iniciar_amostra(&ctx);
        }
        if converter {
            self.iniciar_conversao();
        }
    }
}
