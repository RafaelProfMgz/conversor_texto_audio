//! O trabalho pesado roda numa thread própria e fala com a janela por um canal;
//! a janela só lê eventos, então nunca trava.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;

use narrar_nucleo::caminhos::{Formato, Motor};
use narrar_voz::{FalaError, Pedido};

use crate::colisao::Item;
use crate::formato::{duracao, megabytes, nome_do_motor};
use crate::mensagens::{da_extracao, da_fala, linha_de_erro, Aviso};
use crate::servico::Servico;

pub const FRASE_AMOSTRA: &str = "Esta é uma amostra da voz. O rato roeu a roupa do rei de Roma, \
e a rainha, com raiva, resolveu remendar.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nivel {
    Titulo,
    Ok,
    Erro,
    Aviso,
    Suave,
}

#[derive(Debug, Clone)]
pub struct Opcoes {
    pub motor: Motor,
    pub voz: String,
    pub ritmo: String,
    pub formato: Formato,
    pub qualidade_mp3: u8,
    pub pronuncia: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub enum Tarefa {
    Narrar {
        itens: Vec<Item>,
        opcoes: Opcoes,
        baixar_modelo: bool,
    },
    Converter {
        itens: Vec<Item>,
    },
    Amostra {
        opcoes: Opcoes,
        baixar_modelo: bool,
    },
    BaixarModelo(Motor),
}

impl Tarefa {
    pub fn titulo(&self) -> &'static str {
        match self {
            Tarefa::Narrar { .. } => "Narrando",
            Tarefa::Converter { .. } => "Convertendo para texto",
            Tarefa::Amostra { .. } => "Gerando amostra",
            Tarefa::BaixarModelo(_) => "Baixando o modelo",
        }
    }
}

#[derive(Debug)]
pub enum Evento {
    Linha(Nivel, String),
    /// Começa uma etapa nova; zera o relógio do tempo restante.
    Etapa(String),
    Status(String),
    Andamento {
        fracao: Option<f32>,
        detalhe: String,
    },
    Audio(PathBuf),
    Erro(Aviso),
    Fim {
        cancelado: bool,
        erros: usize,
    },
}

pub struct Trabalho {
    pub titulo: &'static str,
    pub rx: Receiver<Evento>,
    pub cancelar: Arc<AtomicBool>,
    pub etapa: String,
    pub status: String,
    pub fracao: Option<f32>,
    pub detalhe: String,
    pub inicio_etapa: Instant,
    pub cancelando: bool,
}

impl Trabalho {
    pub fn pedir_cancelamento(&mut self) {
        self.cancelar.store(true, Ordering::SeqCst);
        self.cancelando = true;
    }

    /// Segundos que faltam, estimados pelo ritmo da etapa. Só depois de um pouco
    /// de progresso: no começo a conta oscila demais para valer.
    pub fn restante(&self) -> Option<f32> {
        let f = self.fracao?;
        let gasto = self.inicio_etapa.elapsed().as_secs_f32();
        ((0.03..1.0).contains(&f) && gasto >= 2.0).then(|| gasto * (1.0 - f) / f)
    }
}

pub fn iniciar(ctx: &egui::Context, svc: Arc<dyn Servico>, tarefa: Tarefa) -> Trabalho {
    let (tx, rx) = channel();
    let cancelar = Arc::new(AtomicBool::new(false));
    let titulo = tarefa.titulo();
    let saida = Saida {
        tx,
        ctx: ctx.clone(),
    };
    let flag = cancelar.clone();
    std::thread::spawn(move || {
        let (cancelado, erros) = executar(&*svc, tarefa, &saida, &flag);
        saida.enviar(Evento::Fim { cancelado, erros });
    });
    Trabalho {
        titulo,
        rx,
        cancelar,
        etapa: titulo.into(),
        status: String::new(),
        fracao: None,
        detalhe: String::new(),
        inicio_etapa: Instant::now(),
        cancelando: false,
    }
}

struct Saida {
    tx: Sender<Evento>,
    ctx: egui::Context,
}

impl Saida {
    fn enviar(&self, e: Evento) {
        let _ = self.tx.send(e);
        self.ctx.request_repaint();
    }
    fn linha(&self, n: Nivel, t: impl Into<String>) {
        self.enviar(Evento::Linha(n, t.into()));
    }
    fn status(&self, t: impl Into<String>) {
        self.enviar(Evento::Status(t.into()));
    }
    fn fracao(&self, f: Option<f32>, detalhe: impl Into<String>) {
        self.enviar(Evento::Andamento {
            fracao: f,
            detalhe: detalhe.into(),
        });
    }
}

fn executar(svc: &dyn Servico, tarefa: Tarefa, s: &Saida, cancelar: &AtomicBool) -> (bool, usize) {
    match tarefa {
        Tarefa::BaixarModelo(motor) => match baixar(svc, motor, s, cancelar) {
            Ok(()) => (false, 0),
            Err(cancelado) => (cancelado, usize::from(!cancelado)),
        },
        Tarefa::Converter { itens } => converter(svc, &itens, s, cancelar),
        Tarefa::Amostra {
            opcoes,
            baixar_modelo,
        } => {
            if baixar_modelo {
                if let Err(c) = baixar(svc, opcoes.motor, s, cancelar) {
                    return (c, usize::from(!c));
                }
            }
            amostra(svc, opcoes, s, cancelar)
        }
        Tarefa::Narrar {
            itens,
            opcoes,
            baixar_modelo,
        } => {
            if baixar_modelo {
                if let Err(c) = baixar(svc, opcoes.motor, s, cancelar) {
                    return (c, usize::from(!c));
                }
            }
            narrar(svc, &itens, &opcoes, s, cancelar)
        }
    }
}

/// `Err(true)` é cancelamento; `Err(false)`, falha já avisada.
fn baixar(svc: &dyn Servico, motor: Motor, s: &Saida, cancelar: &AtomicBool) -> Result<(), bool> {
    if svc.modelo_instalado(motor) {
        return Ok(());
    }
    let voz = nome_do_motor(motor);
    s.enviar(Evento::Etapa(format!("Baixando o modelo da voz {voz}")));
    s.linha(Nivel::Titulo, format!("Modelo da voz {voz}"));
    let cb = |feito: usize, total: usize| {
        let f = (total > 0).then(|| feito as f32 / total as f32);
        s.fracao(
            f,
            format!("{} de {}", megabytes(feito as u64), megabytes(total as u64)),
        );
    };
    match svc.baixar_modelo(motor, &cb, cancelar) {
        Ok(()) => {
            s.linha(Nivel::Ok, "  modelo pronto");
            Ok(())
        }
        Err(FalaError::Cancelado) => Err(true),
        Err(e) => {
            let aviso = Aviso::novo(
                format!("Não consegui baixar o modelo da voz {voz}"),
                e.to_string(),
                "Confira a conexão e tente de novo. A voz Rápida funciona sem o modelo.",
            );
            s.linha(Nivel::Erro, format!("  {}", linha_de_erro(&aviso)));
            s.enviar(Evento::Erro(aviso));
            Err(false)
        }
    }
}

fn nome_de(item: &Item) -> String {
    item.origem
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn narrar(
    svc: &dyn Servico,
    itens: &[Item],
    o: &Opcoes,
    s: &Saida,
    cancelar: &AtomicBool,
) -> (bool, usize) {
    s.enviar(Evento::Etapa("Narrando".into()));
    let (n, mut erros, mut cancelado) = (itens.len().max(1), 0, false);
    for (i, item) in itens.iter().enumerate() {
        if cancelar.load(Ordering::SeqCst) {
            cancelado = true;
            break;
        }
        let nome = nome_de(item);
        s.linha(Nivel::Titulo, nome.clone());
        s.status(format!("Lendo {nome}…"));
        s.fracao(Some(i as f32 / n as f32), format!("{} de {n}", i + 1));
        let lido = match svc.extrair(&item.origem) {
            Ok(l) => l,
            Err(e) => {
                s.linha(
                    Nivel::Erro,
                    format!("  {}", linha_de_erro(&da_extracao(&e))),
                );
                erros += 1;
                continue;
            }
        };
        s.linha(Nivel::Suave, format!("  lido   {}", lido.resumo));
        if let Some(destino) = item.saidas.get(1) {
            match escrever_texto(destino, &lido.texto) {
                Ok(()) => s.linha(Nivel::Suave, format!("  texto  {}", svc.curto(destino))),
                Err(e) => s.linha(Nivel::Aviso, format!("  não consegui salvar o texto: {e}")),
            }
        }
        let pedido = Pedido {
            texto: lido.texto,
            destino: item.saidas[0].clone(),
            motor: o.motor,
            voz: o.voz.clone(),
            ritmo: o.ritmo.clone(),
            formato: o.formato,
            qualidade_mp3: o.qualidade_mp3,
            pronuncia: o.pronuncia.clone(),
        };
        s.status(format!("Narrando {nome} ({} de {n})", i + 1));
        let cb = |feito: usize, total: usize| {
            let dentro = if total > 0 {
                feito as f32 / total as f32
            } else {
                0.0
            };
            s.fracao(
                Some((i as f32 + dentro) / n as f32),
                format!("{} de {n}", i + 1),
            );
        };
        match svc.sintetizar(&pedido, &cb, cancelar) {
            Ok(r) => {
                if r.virou_wav {
                    s.linha(
                        Nivel::Aviso,
                        "  sem ffmpeg nesta máquina: gravei WAV em vez de MP3",
                    );
                }
                let mut extra = String::new();
                if r.trocas_de_pronuncia > 0 {
                    extra += &format!(", {} trocas de pronúncia", r.trocas_de_pronuncia);
                }
                if r.emendas_de_pontuacao > 0 {
                    extra += &format!(", {} emendas de pontuação", r.emendas_de_pontuacao);
                }
                s.linha(
                    Nivel::Ok,
                    format!(
                        "  áudio  {}  ({}, {} KB{extra})",
                        svc.curto(&r.arquivo),
                        duracao(r.segundos),
                        r.kb
                    ),
                );
                s.enviar(Evento::Audio(r.arquivo));
                s.fracao(Some((i + 1) as f32 / n as f32), format!("{} de {n}", i + 1));
            }
            Err(FalaError::Cancelado) => {
                cancelado = true;
                break;
            }
            Err(e) => {
                s.linha(Nivel::Erro, format!("  {}", linha_de_erro(&da_fala(&e))));
                erros += 1;
            }
        }
    }
    if cancelado {
        s.linha(Nivel::Aviso, "Narração cancelada.");
    }
    (cancelado, erros)
}

fn escrever_texto(destino: &std::path::Path, texto: &str) -> std::io::Result<()> {
    if let Some(p) = destino.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(destino, format!("{texto}\n"))
}

fn converter(svc: &dyn Servico, itens: &[Item], s: &Saida, cancelar: &AtomicBool) -> (bool, usize) {
    s.enviar(Evento::Etapa("Convertendo para texto".into()));
    let (n, mut erros) = (itens.len().max(1), 0);
    for (i, item) in itens.iter().enumerate() {
        if cancelar.load(Ordering::SeqCst) {
            s.linha(Nivel::Aviso, "Conversão cancelada.");
            return (true, erros);
        }
        let nome = nome_de(item);
        s.status(format!("Lendo {nome} ({} de {n})", i + 1));
        s.fracao(Some(i as f32 / n as f32), format!("{} de {n}", i + 1));
        s.linha(Nivel::Titulo, nome);
        match svc.extrair(&item.origem) {
            Ok(l) => match escrever_texto(&item.saidas[0], &l.texto) {
                Ok(()) => s.linha(
                    Nivel::Ok,
                    format!("  texto  {}  ({})", svc.curto(&item.saidas[0]), l.resumo),
                ),
                Err(e) => {
                    s.linha(Nivel::Erro, format!("  Não consegui gravar o texto: {e}. Confira se a pasta aceita escrita."));
                    erros += 1;
                }
            },
            Err(e) => {
                s.linha(
                    Nivel::Erro,
                    format!("  {}", linha_de_erro(&da_extracao(&e))),
                );
                erros += 1;
            }
        }
    }
    s.fracao(Some(1.0), String::new());
    (false, erros)
}

fn amostra(svc: &dyn Servico, o: Opcoes, s: &Saida, cancelar: &AtomicBool) -> (bool, usize) {
    s.enviar(Evento::Etapa("Gerando a amostra".into()));
    s.status(format!("Gerando amostra da voz “{}”…", o.voz));
    let ext = match o.formato {
        Formato::Mp3 => "mp3",
        Formato::Wav => "wav",
    };
    let destino = svc
        .pastas()
        .saida
        .join("amostras")
        .join(format!("voz-{}.{ext}", o.voz));
    let pedido = Pedido {
        texto: FRASE_AMOSTRA.into(),
        destino,
        motor: o.motor,
        voz: o.voz.clone(),
        ritmo: o.ritmo,
        formato: o.formato,
        qualidade_mp3: o.qualidade_mp3,
        pronuncia: Vec::new(),
    };
    let cb = |feito: usize, total: usize| {
        s.fracao(
            (total > 0).then(|| feito as f32 / total as f32),
            String::new(),
        );
    };
    match svc.sintetizar(&pedido, &cb, cancelar) {
        Ok(r) => {
            s.linha(Nivel::Titulo, format!("Amostra da voz “{}”", o.voz));
            s.linha(
                Nivel::Ok,
                format!("  áudio  {}  ({:.0} s)", svc.curto(&r.arquivo), r.segundos),
            );
            s.status(format!("Tocando a amostra da voz “{}”", o.voz));
            svc.tocar(&r.arquivo);
            s.enviar(Evento::Audio(r.arquivo));
            (false, 0)
        }
        Err(FalaError::Cancelado) => (true, 0),
        Err(e) => {
            let aviso = da_fala(&e);
            s.linha(Nivel::Erro, format!("  {}", linha_de_erro(&aviso)));
            s.enviar(Evento::Erro(aviso));
            (false, 1)
        }
    }
}
