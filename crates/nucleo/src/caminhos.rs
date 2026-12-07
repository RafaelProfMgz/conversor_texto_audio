use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Motor {
    #[default]
    Piper,
    Ia,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Formato {
    #[default]
    Mp3,
    Wav,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Tema {
    #[default]
    Sistema,
    Escuro,
    Claro,
}

/// Mesmo arquivo e mesmas chaves do `config/config.json` da versão Python,
/// para quem atualiza não perder as preferências.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub engine: Motor,
    pub voz: String,
    pub voz_ia: String,
    pub ritmo: String,
    pub qualidade_mp3: u8,
    pub formato: Formato,
    pub aplicar_pronuncia: bool,
    pub verificar_atualizacao: bool,
    pub tema: Tema,
    pub escala_texto: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            engine: Motor::Piper,
            voz: "faber".into(),
            voz_ia: "alex".into(),
            ritmo: "pausado".into(),
            qualidade_mp3: 4,
            formato: Formato::Mp3,
            aplicar_pronuncia: true,
            verificar_atualizacao: true,
            tema: Tema::Sistema,
            escala_texto: 1.0,
        }
    }
}

/// As pastas do app. Ao lado do executável; em `cargo run`, a raiz do workspace.
#[derive(Debug, Clone)]
pub struct Pastas {
    pub raiz: PathBuf,
    pub entrada: PathBuf,
    pub texto: PathBuf,
    pub saida: PathBuf,
    pub vozes: PathBuf,
    pub config: PathBuf,
}

impl Pastas {
    pub fn descobrir() -> Self {
        todo!()
    }

    pub fn em(raiz: impl Into<PathBuf>) -> Self {
        let raiz = raiz.into();
        Self {
            entrada: raiz.join("entrada"),
            texto: raiz.join("texto"),
            saida: raiz.join("saida"),
            vozes: raiz.join("vozes"),
            config: raiz.join("config"),
            raiz,
        }
    }

    pub fn garantir(&self) -> std::io::Result<()> {
        todo!()
    }

    pub fn config(&self) -> Config {
        todo!()
    }

    pub fn salvar_config(&self, _c: &Config) -> std::io::Result<()> {
        todo!()
    }

    /// `config/pronuncia.json`; cria com o padrão se não existir.
    pub fn pronuncia(&self) -> Vec<(String, String)> {
        todo!()
    }

    /// Arquivos narráveis em `entrada/`, subpastas incluídas, ordenados por caminho relativo.
    pub fn listar_entrada(&self) -> Vec<PathBuf> {
        todo!()
    }

    /// Caminho para mostrar: relativo à raiz quando dá, senão inteiro.
    pub fn curto(&self, _p: &Path) -> String {
        todo!()
    }
}

/// `capitulo.mp3` -> `capitulo 1.mp3`, `capitulo 2.mp3`... o primeiro livre.
pub fn com_indice(_destino: &Path) -> PathBuf {
    todo!()
}
