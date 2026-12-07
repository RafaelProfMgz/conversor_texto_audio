use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::extrair;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Motor {
    #[default]
    Piper,
    Ia,
    Qwen3,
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
    pub voz_qwen3: String,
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
            voz_qwen3: "clara".into(),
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

const PRONUNCIA_PADRAO: &[(&str, &str)] = &[
    ("MCP", "eme cê pê"),
    ("CSV", "cê ésse vê"),
    ("PDF", "pê dê éfe"),
];

/// Chegar aqui significa milhares de arquivos com o mesmo nome: é bug, não uso normal.
const LIMITE_DE_INDICE: u32 = 9999;

impl Pastas {
    pub fn descobrir() -> Self {
        let exe = std::env::current_exe()
            .and_then(|e| e.canonicalize())
            .unwrap_or_else(|_| PathBuf::from("."));
        let pasta = exe.parent().map(Path::to_path_buf).unwrap_or_default();
        Self::em(raiz_do_projeto(&pasta).unwrap_or(pasta))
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
        for p in [
            &self.entrada,
            &self.texto,
            &self.saida,
            &self.vozes,
            &self.config,
        ] {
            std::fs::create_dir_all(p)?;
        }
        Ok(())
    }

    /// Valores ausentes ou inválidos no arquivo ficam com o padrão, campo a campo.
    pub fn config(&self) -> Config {
        let padrao = Config::default();
        let Ok(texto) = std::fs::read_to_string(self.config.join("config.json")) else {
            return padrao;
        };
        let Ok(Value::Object(lido)) = serde_json::from_str::<Value>(&texto) else {
            return padrao;
        };
        let Ok(Value::Object(mut mapa)) = serde_json::to_value(&padrao) else {
            return padrao;
        };
        for (chave, valor) in lido {
            let anterior = mapa.insert(chave.clone(), valor);
            if serde_json::from_value::<Config>(Value::Object(mapa.clone())).is_err() {
                match anterior {
                    Some(v) => mapa.insert(chave, v),
                    None => mapa.remove(&chave),
                };
            }
        }
        serde_json::from_value(Value::Object(mapa)).unwrap_or(padrao)
    }

    pub fn salvar_config(&self, c: &Config) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.config)?;
        gravar_json(&self.config.join("config.json"), c)
    }

    /// `config/pronuncia.json`; cria com o padrão se não existir.
    pub fn pronuncia(&self) -> Vec<(String, String)> {
        let arq = self.config.join("pronuncia.json");
        if !arq.exists() {
            let padrao: Map<String, Value> = PRONUNCIA_PADRAO
                .iter()
                .map(|(k, v)| (k.to_string(), Value::String(v.to_string())))
                .collect();
            let _ = std::fs::create_dir_all(&self.config).and_then(|_| gravar_json(&arq, &padrao));
            return PRONUNCIA_PADRAO
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
        }
        let Ok(texto) = std::fs::read_to_string(&arq) else {
            return Vec::new();
        };
        match serde_json::from_str::<Value>(&texto) {
            Ok(Value::Object(mapa)) => mapa
                .into_iter()
                .filter_map(|(k, v)| v.as_str().map(|v| (k, v.to_string())))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Arquivos narráveis em `entrada/`, subpastas incluídas, ordenados por caminho relativo.
    pub fn listar_entrada(&self) -> Vec<PathBuf> {
        let mut achados = Vec::new();
        percorrer(&self.entrada, &mut achados);
        achados.sort_by_cached_key(|p| {
            p.strip_prefix(&self.entrada)
                .unwrap_or(p)
                .to_string_lossy()
                .to_lowercase()
        });
        achados
    }

    /// Caminho para mostrar: relativo à raiz quando dá, senão inteiro.
    pub fn curto(&self, p: &Path) -> String {
        p.strip_prefix(&self.raiz)
            .unwrap_or(p)
            .to_string_lossy()
            .into_owned()
    }
}

/// Dentro de `target/` (cargo run, cargo test) a raiz é a do workspace, não a pasta do binário.
fn raiz_do_projeto(pasta: &Path) -> Option<PathBuf> {
    if !pasta.components().any(|c| c.as_os_str() == "target") {
        return None;
    }
    pasta
        .ancestors()
        .find(|a| {
            std::fs::read_to_string(a.join("Cargo.toml"))
                .map(|t| t.contains("[workspace]"))
                .unwrap_or(false)
        })
        .map(Path::to_path_buf)
}

fn gravar_json(arq: &Path, valor: &impl Serialize) -> std::io::Result<()> {
    let mut json = serde_json::to_string_pretty(valor).map_err(std::io::Error::other)?;
    json.push('\n');
    std::fs::write(arq, json)
}

fn percorrer(pasta: &Path, achados: &mut Vec<PathBuf>) {
    let Ok(entradas) = std::fs::read_dir(pasta) else {
        return;
    };
    for e in entradas.flatten() {
        let p = e.path();
        if p.is_dir() {
            percorrer(&p, achados);
        } else if p.is_file() && extrair::suportado(&p) {
            achados.push(p);
        }
    }
}

/// `capitulo.mp3` -> `capitulo 1.mp3`, `capitulo 2.mp3`... o primeiro livre.
///
/// O índice entra antes da extensão para o arquivo continuar abrindo com dois cliques.
pub fn com_indice(destino: &Path) -> PathBuf {
    if !destino.exists() {
        return destino.to_path_buf();
    }
    let nome = |n: &dyn std::fmt::Display| {
        let base = destino
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ext = destino
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        destino.with_file_name(format!("{base} {n}{ext}"))
    };
    for n in 1..=LIMITE_DE_INDICE {
        let candidato = nome(&n);
        if !candidato.exists() {
            return candidato;
        }
    }
    let ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    nome(&ns)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pastas() -> (tempfile::TempDir, Pastas) {
        let dir = tempfile::tempdir().unwrap();
        let p = Pastas::em(dir.path());
        (dir, p)
    }

    #[test]
    fn com_indice_poe_o_numero_antes_da_extensao() {
        let (dir, _) = pastas();
        let livre = dir.path().join("voz.mp3");
        assert_eq!(com_indice(&livre), livre);

        std::fs::write(&livre, "x").unwrap();
        assert_eq!(com_indice(&livre), dir.path().join("voz 1.mp3"));

        std::fs::write(dir.path().join("voz 1.mp3"), "x").unwrap();
        assert_eq!(com_indice(&livre), dir.path().join("voz 2.mp3"));

        let sem_ext = dir.path().join("nota");
        std::fs::write(&sem_ext, "x").unwrap();
        assert_eq!(com_indice(&sem_ext), dir.path().join("nota 1"));

        let composto = dir.path().join("a.tar.gz");
        std::fs::write(&composto, "x").unwrap();
        assert_eq!(com_indice(&composto), dir.path().join("a.tar 1.gz"));
    }

    #[test]
    fn config_padrao_e_chaves_do_python() {
        let (_d, p) = pastas();
        assert_eq!(p.config(), Config::default());
        p.garantir().unwrap();
        p.salvar_config(&Config::default()).unwrap();
        let json = std::fs::read_to_string(p.config.join("config.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        let chaves: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            chaves,
            [
                "engine",
                "voz",
                "voz_ia",
                "voz_qwen3",
                "ritmo",
                "qualidade_mp3",
                "formato",
                "aplicar_pronuncia",
                "verificar_atualizacao",
                "tema",
                "escala_texto"
            ]
        );
        assert!(json.ends_with("}\n"));
    }

    #[test]
    fn config_antiga_do_python_completa_com_o_padrao() {
        let (_d, p) = pastas();
        p.garantir().unwrap();
        std::fs::write(
            p.config.join("config.json"),
            r#"{"engine": "ia", "voz": "cadu", "qualidade_mp3": 2, "formato": "wav", "extra": 1}"#,
        )
        .unwrap();
        let c = p.config();
        assert_eq!(c.engine, Motor::Ia);
        assert_eq!(c.voz, "cadu");
        assert_eq!(c.qualidade_mp3, 2);
        assert_eq!(c.formato, Formato::Wav);
        assert_eq!(c.ritmo, "pausado");
        assert_eq!(c.tema, Tema::Sistema);
        assert_eq!(c.escala_texto, 1.0);
    }

    #[test]
    fn config_aceita_o_motor_qwen3_e_a_voz_dele() {
        let (_d, p) = pastas();
        p.garantir().unwrap();
        std::fs::write(
            p.config.join("config.json"),
            r#"{"engine": "qwen3", "voz_qwen3": "tomas"}"#,
        )
        .unwrap();
        let c = p.config();
        assert_eq!(c.engine, Motor::Qwen3);
        assert_eq!(c.voz_qwen3, "tomas");
        assert_eq!(Config::default().voz_qwen3, "clara");
        p.salvar_config(&c).unwrap();
        let json = std::fs::read_to_string(p.config.join("config.json")).unwrap();
        assert!(json.contains("\"engine\": \"qwen3\""));
    }

    #[test]
    fn config_com_campo_invalido_perde_so_o_campo() {
        let (_d, p) = pastas();
        p.garantir().unwrap();
        std::fs::write(
            p.config.join("config.json"),
            r#"{"engine": "robo", "voz": "jeff", "tema": "escuro"}"#,
        )
        .unwrap();
        let c = p.config();
        assert_eq!(c.engine, Motor::Piper);
        assert_eq!(c.voz, "jeff");
        assert_eq!(c.tema, Tema::Escuro);

        std::fs::write(p.config.join("config.json"), "{quebrado").unwrap();
        assert_eq!(p.config(), Config::default());
    }

    #[test]
    fn pronuncia_cria_o_padrao_e_mantem_a_ordem() {
        let (_d, p) = pastas();
        let t = p.pronuncia();
        assert_eq!(t[0], ("MCP".to_string(), "eme cê pê".to_string()));
        assert_eq!(t.len(), 3);
        assert!(p.config.join("pronuncia.json").exists());

        std::fs::write(
            p.config.join("pronuncia.json"),
            r#"{"Zeta": "z", "Alfa": "a", "Num": 3}"#,
        )
        .unwrap();
        let t = p.pronuncia();
        assert_eq!(
            t,
            [
                ("Zeta".to_string(), "z".to_string()),
                ("Alfa".to_string(), "a".to_string())
            ]
        );

        std::fs::write(p.config.join("pronuncia.json"), "{quebrado").unwrap();
        assert!(p.pronuncia().is_empty());
    }

    #[test]
    fn listar_entrada_e_recursivo_ordenado_e_filtra() {
        let (_d, p) = pastas();
        p.garantir().unwrap();
        std::fs::create_dir_all(p.entrada.join("Livro")).unwrap();
        for nome in [
            "b.md",
            "A.txt",
            "foto.png",
            "Livro/cap 2.pdf",
            "Livro/cap 1.MD",
        ] {
            std::fs::write(p.entrada.join(nome), "x").unwrap();
        }
        let nomes: Vec<String> = p
            .listar_entrada()
            .iter()
            .map(|f| {
                f.strip_prefix(&p.entrada)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(
            nomes,
            ["A.txt", "b.md", "Livro/cap 1.MD", "Livro/cap 2.pdf"]
        );
    }

    #[test]
    fn curto_e_relativo_quando_da() {
        let (_d, p) = pastas();
        assert_eq!(
            p.curto(&p.saida.join("a.mp3")),
            format!("saida{}a.mp3", std::path::MAIN_SEPARATOR)
        );
        assert_eq!(p.curto(Path::new("/fora/a.mp3")), "/fora/a.mp3");
    }

    #[test]
    fn raiz_do_projeto_so_sobe_dentro_de_target() {
        let (d, _) = pastas();
        std::fs::write(d.path().join("Cargo.toml"), "[workspace]\n").unwrap();
        let debug = d.path().join("target").join("debug");
        std::fs::create_dir_all(&debug).unwrap();
        assert_eq!(raiz_do_projeto(&debug), Some(d.path().to_path_buf()));
        assert_eq!(raiz_do_projeto(d.path()), None);
    }
}
