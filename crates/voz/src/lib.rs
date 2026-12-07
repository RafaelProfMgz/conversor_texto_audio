//! Texto em áudio, offline. Piper (rápido) e Kokoro (voz de IA), os dois em ONNX.
//! Não sabe de tela nem de onde o texto veio.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use narrar_nucleo::caminhos::{Formato, Motor, Pastas};

#[derive(Debug, thiserror::Error)]
pub enum FalaError {
    #[error("voz '{0}' não encontrada")]
    VozAusente(String),
    #[error("o modelo da voz de IA não está baixado")]
    ModeloIaAusente,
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

pub fn vozes(_pastas: &Pastas) -> Vec<InfoVoz> {
    todo!()
}

pub fn ia_instalada(_pastas: &Pastas) -> bool {
    todo!()
}

/// Bytes que ainda faltam baixar do modelo da voz de IA.
pub fn ia_falta_baixar(_pastas: &Pastas) -> u64 {
    todo!()
}

pub fn baixar_ia(
    _pastas: &Pastas,
    _progresso: Progresso,
    _cancelar: &AtomicBool,
) -> Result<(), FalaError> {
    todo!()
}

/// Gera o áudio. Pode ser chamada de uma thread de trabalho; reaproveita o modelo carregado.
pub fn sintetizar(
    _pastas: &Pastas,
    _pedido: &Pedido,
    _progresso: Progresso,
    _cancelar: &AtomicBool,
) -> Result<Resultado, FalaError> {
    todo!()
}

pub fn tem_ffmpeg() -> bool {
    todo!()
}

/// Toca sem travar quem chamou (ffplay, ou o player do sistema).
pub fn tocar(_arquivo: &Path) -> bool {
    todo!()
}
