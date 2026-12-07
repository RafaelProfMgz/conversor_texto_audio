//! Texto em áudio, offline. Piper (rápido), Kokoro (voz de IA) e Qwen3-TTS
//! (expressiva), os três em ONNX.
//! Não sabe de tela nem de onde o texto veio.

mod audio;
mod espeak;
mod kokoro;
mod modelo;
mod piper;
mod qwen3;
#[cfg(test)]
mod testes;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use narrar_nucleo::caminhos::{Formato, Motor, Pastas};
use narrar_nucleo::{pronuncia, prosodia};

#[derive(Debug, thiserror::Error)]
pub enum FalaError {
    #[error("voz '{0}' não encontrada")]
    VozAusente(String),
    #[error("o modelo da voz de IA não está baixado")]
    ModeloIaAusente,
    #[error("o modelo da voz expressiva não está baixado")]
    ModeloQwen3Ausente,
    #[error("texto vazio, nada para falar")]
    TextoVazio,
    #[error("cancelado")]
    Cancelado,
    #[error("{0}")]
    Outro(String),
}

#[derive(Debug, Clone)]
pub struct InfoVoz {
    pub id: String,
    pub nome: String,
    pub motor: Motor,
    pub descricao: String,
}

#[derive(Debug, Clone)]
pub struct Pedido {
    pub texto: String,
    pub destino: PathBuf,
    pub motor: Motor,
    pub voz: String,
    pub ritmo: String,
    pub formato: Formato,
    pub qualidade_mp3: u8,
    pub pronuncia: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct Resultado {
    pub arquivo: PathBuf,
    pub segundos: f32,
    pub kb: u64,
    pub palavras: usize,
    pub trocas_de_pronuncia: usize,
    pub emendas_de_pontuacao: usize,
    /// Sem ffmpeg o mp3 vira wav.
    pub virou_wav: bool,
}

/// `(feito, total)` em fatias. Chamado de outra thread.
pub type Progresso<'a> = &'a (dyn Fn(usize, usize) + Sync);

fn capitalizar(nome: &str) -> String {
    let mut letras = nome.chars();
    match letras.next() {
        Some(primeira) => primeira.to_uppercase().chain(letras).collect(),
        None => String::new(),
    }
}

fn modelo_piper(pastas: &Pastas, voz: &str) -> Option<PathBuf> {
    let prefixo = format!("pt_BR-{voz}-");
    let mut achados: Vec<PathBuf> = std::fs::read_dir(&pastas.vozes)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefixo) && n.ends_with(".onnx"))
        })
        .collect();
    achados.sort();
    achados.into_iter().next()
}

fn pasta_espeak(pastas: &Pastas) -> PathBuf {
    pastas.vozes.join("espeak")
}

pub fn vozes(pastas: &Pastas) -> Vec<InfoVoz> {
    let mut lista = Vec::new();
    if let Ok(entradas) = std::fs::read_dir(&pastas.vozes) {
        let mut nomes: Vec<String> = entradas
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter_map(|n| {
                let resto = n.strip_prefix("pt_BR-")?.strip_suffix(".onnx")?;
                Some(resto.rsplit_once('-')?.0.to_string())
            })
            .collect();
        nomes.sort();
        nomes.dedup();
        for id in nomes {
            lista.push(InfoVoz {
                nome: capitalizar(&id),
                id,
                motor: Motor::Piper,
                descricao: "Piper: rápida e leve".into(),
            });
        }
    }
    for (id, _) in kokoro::VOZES {
        let feminina = kokoro::voz_do_modelo(id).is_some_and(|m| m.starts_with("pf_"));
        lista.push(InfoVoz {
            id: (*id).into(),
            nome: capitalizar(id),
            motor: Motor::Ia,
            descricao: format!(
                "Voz de IA (Kokoro), {}",
                if feminina { "feminina" } else { "masculina" }
            ),
        });
    }
    for (id, genero) in qwen3::VOZES {
        lista.push(InfoVoz {
            id: (*id).into(),
            nome: capitalizar(id),
            motor: Motor::Qwen3,
            descricao: format!("Voz expressiva (Qwen3-TTS), {genero}"),
        });
    }
    lista
}

/// Aceleração compilada para a voz expressiva: `CPU`, `CUDA`, `WebGPU` ou `DirectML`.
pub fn qwen3_acelerador() -> &'static str {
    qwen3::acelerador()
}

pub fn qwen3_instalada(pastas: &Pastas) -> bool {
    modelo::QWEN3.instalado(pastas)
}

/// Bytes que ainda faltam baixar do modelo da voz expressiva.
pub fn qwen3_falta_baixar(pastas: &Pastas) -> u64 {
    modelo::QWEN3.falta_baixar(pastas)
}

/// O progresso aqui é em bytes: `(baixados, total)`.
pub fn baixar_qwen3(
    pastas: &Pastas,
    progresso: Progresso,
    cancelar: &AtomicBool,
) -> Result<(), FalaError> {
    modelo::QWEN3.baixar(pastas, progresso, cancelar)
}

pub fn ia_instalada(pastas: &Pastas) -> bool {
    modelo::instalado(pastas)
}

/// Bytes que ainda faltam baixar do modelo da voz de IA.
pub fn ia_falta_baixar(pastas: &Pastas) -> u64 {
    modelo::falta_baixar(pastas)
}

/// O progresso aqui é em bytes: `(baixados, total)`.
pub fn baixar_ia(
    pastas: &Pastas,
    progresso: Progresso,
    cancelar: &AtomicBool,
) -> Result<(), FalaError> {
    modelo::baixar(pastas, progresso, cancelar)
}

/// Gera o áudio. Pode ser chamada de uma thread de trabalho; reaproveita o modelo carregado.
pub fn sintetizar(
    pastas: &Pastas,
    pedido: &Pedido,
    progresso: Progresso,
    cancelar: &AtomicBool,
) -> Result<Resultado, FalaError> {
    let (texto, trocas) = if pedido.pronuncia.is_empty() {
        (pedido.texto.clone(), 0)
    } else {
        pronuncia::aplicar(&pedido.texto, &pedido.pronuncia)
    };
    if texto.trim().is_empty() {
        return Err(FalaError::TextoVazio);
    }

    let espeak = pasta_espeak(pastas);
    let (amostras, emendas) = match pedido.motor {
        Motor::Piper => {
            let modelo = modelo_piper(pastas, &pedido.voz).ok_or_else(|| {
                FalaError::VozAusente(format!("{} (em {})", pedido.voz, pastas.vozes.display()))
            })?;
            (
                piper::falar(&espeak, &modelo, &texto, progresso, cancelar)?,
                0,
            )
        }
        Motor::Ia | Motor::Qwen3 => {
            let ia = pedido.motor == Motor::Ia;
            let voz_valida = if ia {
                kokoro::voz_do_modelo(&pedido.voz).is_some()
            } else {
                qwen3::VOZES.iter().any(|(id, _)| *id == pedido.voz)
            };
            if !voz_valida {
                return Err(FalaError::VozAusente(pedido.voz.clone()));
            }
            if !prosodia::NOMES_RITMOS.contains(&pedido.ritmo.as_str()) {
                return Err(FalaError::Outro(format!(
                    "ritmo '{}' não existe (use: {})",
                    pedido.ritmo,
                    prosodia::NOMES_RITMOS.join(", ")
                )));
            }
            if ia && !modelo::instalado(pastas) {
                return Err(FalaError::ModeloIaAusente);
            }
            if !ia && !modelo::QWEN3.instalado(pastas) {
                return Err(FalaError::ModeloQwen3Ausente);
            }
            let ritmo = prosodia::ritmo(&pedido.ritmo);
            let (fatias, emendas) = prosodia::preparar(&texto, &ritmo, prosodia::LIMITE);
            if fatias.is_empty() {
                return Err(FalaError::TextoVazio);
            }
            let fatias: Vec<kokoro::Fatia> = fatias
                .iter()
                .map(|f| kokoro::Fatia {
                    texto: &f.texto,
                    pausa_depois: f.pausa_depois,
                })
                .collect();
            let amostras = if ia {
                let entrada = kokoro::Entrada {
                    pasta_espeak: &espeak,
                    modelo: &modelo::caminho(pastas, modelo::ARQUIVOS[0].caminho),
                    vozes: &modelo::caminho(pastas, modelo::ARQUIVOS[1].caminho),
                    voz: &pedido.voz,
                    velocidade: ritmo.velocidade,
                };
                kokoro::falar(&entrada, &fatias, progresso, cancelar)?
            } else {
                let entrada = qwen3::Entrada {
                    pasta: &modelo::QWEN3.pasta(pastas),
                    voz: &pedido.voz,
                };
                qwen3::falar(&entrada, &fatias, progresso, cancelar)?
            };
            (amostras, emendas)
        }
    };

    gravar(&pedido.destino, pedido, &amostras, &texto, trocas, emendas)
}

fn gravar(
    destino: &Path,
    pedido: &Pedido,
    amostras: &piper::Amostras,
    texto: &str,
    trocas: usize,
    emendas: usize,
) -> Result<Resultado, FalaError> {
    if let Some(pai) = destino.parent() {
        std::fs::create_dir_all(pai)
            .map_err(|e| FalaError::Outro(format!("não criei {}: {e}", pai.display())))?;
    }
    let quer_mp3 = pedido.formato == Formato::Mp3;
    let virou_wav = quer_mp3 && !audio::tem_ffmpeg();
    let arquivo = destino.with_extension(if quer_mp3 && !virou_wav { "mp3" } else { "wav" });

    if quer_mp3 && !virou_wav {
        let temporario = arquivo.with_extension("wav.tmp");
        let feito = audio::gravar_wav(&amostras.dados, amostras.taxa, &temporario)
            .and_then(|_| audio::para_mp3(&temporario, &arquivo, pedido.qualidade_mp3));
        let _ = std::fs::remove_file(&temporario);
        feito?;
    } else {
        audio::gravar_wav(&amostras.dados, amostras.taxa, &arquivo)?;
    }

    let kb = std::fs::metadata(&arquivo)
        .map(|m| m.len() / 1024)
        .unwrap_or(0);
    Ok(Resultado {
        segundos: amostras.dados.len() as f32 / amostras.taxa as f32,
        kb,
        palavras: texto.split_whitespace().count(),
        trocas_de_pronuncia: trocas,
        emendas_de_pontuacao: emendas,
        virou_wav,
        arquivo,
    })
}

pub fn tem_ffmpeg() -> bool {
    audio::tem_ffmpeg()
}

/// Toca sem travar quem chamou (ffplay, ou o player do sistema).
pub fn tocar(arquivo: &Path) -> bool {
    audio::tocar(arquivo)
}
