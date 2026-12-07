//! Voz de IA (Kokoro) em ONNX. Os fonemas vêm do espeak embutido; o modelo
//! recebe tokens do vocabulário dele e um vetor de estilo que depende de
//! quantos tokens a fatia tem.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ort::session::Session;
use ort::value::Tensor;

use crate::piper::Amostras;
use crate::{espeak, FalaError, Progresso};

pub const TAXA: u32 = 24_000;
const LIMITE_FONEMAS: usize = 510;
const TAMANHO_ESTILO: usize = 256;

pub const VOZES: &[(&str, &str)] = &[
    ("alex", "pm_alex"),
    ("santa", "pm_santa"),
    ("dora", "pf_dora"),
];

struct Kokoro {
    sessao: Mutex<Session>,
    vocabulario: HashMap<char, i64>,
    entrada_tokens: String,
    arquivo_vozes: PathBuf,
    estilos: Mutex<HashMap<String, Arc<Vec<f32>>>>,
}

static CARREGADO: Mutex<Option<(PathBuf, Arc<Kokoro>)>> = Mutex::new(None);

pub(crate) fn vocabulario() -> HashMap<char, i64> {
    let json: serde_json::Value =
        serde_json::from_str(include_str!("kokoro_vocab.json")).expect("vocabulário embutido");
    json.as_object()
        .expect("vocabulário embutido é um objeto")
        .iter()
        .filter_map(|(k, v)| Some((k.chars().next()?, v.as_i64()?)))
        .collect()
}

fn carregar(modelo: &Path, vozes: &Path) -> Result<Arc<Kokoro>, FalaError> {
    let mut cache = CARREGADO.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((caminho, k)) = cache.as_ref() {
        if caminho == modelo {
            return Ok(k.clone());
        }
    }
    let sessao = Session::builder(crate::piper::ambiente()?)
        .and_then(|mut b| b.commit_from_file(modelo))
        .map_err(|e| {
            FalaError::Outro(format!("não consegui carregar o modelo da voz de IA: {e}"))
        })?;
    let entrada_tokens = if sessao.inputs().iter().any(|i| i.name() == "input_ids") {
        "input_ids"
    } else {
        "tokens"
    }
    .to_string();
    let k = Arc::new(Kokoro {
        sessao: Mutex::new(sessao),
        vocabulario: vocabulario(),
        entrada_tokens,
        arquivo_vozes: vozes.to_path_buf(),
        estilos: Mutex::new(HashMap::new()),
    });
    *cache = Some((modelo.to_path_buf(), k.clone()));
    Ok(k)
}

fn u16_le(b: &[u8], i: usize) -> usize {
    u16::from_le_bytes([b[i], b[i + 1]]) as usize
}

fn u32_le(b: &[u8], i: usize) -> usize {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize
}

/// Lê um `.npy` de float32 de dentro do `.npz` (zip sem compressão, como o
/// `numpy.savez` grava).
fn ler_npy(arquivo: &Path, nome: &str) -> Result<Vec<f32>, FalaError> {
    let erro = |m: &str| FalaError::Outro(format!("{} inválido: {m}", arquivo.display()));
    let mut f = File::open(arquivo).map_err(|e| erro(&e.to_string()))?;
    let tamanho = f.metadata().map_err(|e| erro(&e.to_string()))?.len();
    let cauda = tamanho.min(65_557);
    f.seek(SeekFrom::Start(tamanho - cauda))
        .map_err(|e| erro(&e.to_string()))?;
    let mut fim = vec![0u8; cauda as usize];
    f.read_exact(&mut fim).map_err(|e| erro(&e.to_string()))?;

    let eocd = fim
        .windows(4)
        .rposition(|j| j == [0x50, 0x4b, 0x05, 0x06])
        .ok_or_else(|| erro("sem diretório central"))?;
    let entradas = u16_le(&fim, eocd + 10);
    let tam_dir = u32_le(&fim, eocd + 12);
    let pos_dir = u32_le(&fim, eocd + 16) as u64;

    f.seek(SeekFrom::Start(pos_dir))
        .map_err(|e| erro(&e.to_string()))?;
    let mut dir = vec![0u8; tam_dir];
    f.read_exact(&mut dir).map_err(|e| erro(&e.to_string()))?;

    let procurado = format!("{nome}.npy");
    let mut p = 0;
    for _ in 0..entradas {
        if p + 46 > dir.len() || dir[p..p + 4] != [0x50, 0x4b, 0x01, 0x02] {
            break;
        }
        let metodo = u16_le(&dir, p + 10);
        let comprimido = u32_le(&dir, p + 20);
        let n_nome = u16_le(&dir, p + 28);
        let n_extra = u16_le(&dir, p + 30);
        let n_coment = u16_le(&dir, p + 32);
        let pos_local = u32_le(&dir, p + 42) as u64;
        let atual = std::str::from_utf8(&dir[p + 46..p + 46 + n_nome]).unwrap_or("");
        if atual == procurado {
            if metodo != 0 {
                return Err(erro("arquivo comprimido"));
            }
            f.seek(SeekFrom::Start(pos_local))
                .map_err(|e| erro(&e.to_string()))?;
            let mut local = [0u8; 30];
            f.read_exact(&mut local).map_err(|e| erro(&e.to_string()))?;
            let desvio = u16_le(&local, 26) + u16_le(&local, 28);
            f.seek(SeekFrom::Current(desvio as i64))
                .map_err(|e| erro(&e.to_string()))?;
            let mut bruto = vec![0u8; comprimido];
            f.read_exact(&mut bruto).map_err(|e| erro(&e.to_string()))?;
            return interpretar_npy(&bruto).ok_or_else(|| erro("formato .npy inesperado"));
        }
        p += 46 + n_nome + n_extra + n_coment;
    }
    Err(FalaError::VozAusente(nome.to_string()))
}

#[cfg(test)]
pub(crate) fn ler_estilo(arquivo: &Path, voz: &str) -> Result<Vec<f32>, FalaError> {
    ler_npy(arquivo, voz)
}

fn interpretar_npy(b: &[u8]) -> Option<Vec<f32>> {
    if b.len() < 12 || &b[..6] != b"\x93NUMPY" {
        return None;
    }
    let (inicio, fim) = if b[6] == 1 {
        (10, 10 + u16_le(b, 8))
    } else {
        (12, 12 + u32_le(b, 8))
    };
    let cabecalho = std::str::from_utf8(b.get(inicio..fim)?).ok()?;
    if !cabecalho.contains("'<f4'") || cabecalho.contains("'fortran_order': True") {
        return None;
    }
    let dados = b.get(fim..)?;
    if dados.len() % 4 != 0 {
        return None;
    }
    Some(
        dados
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
    )
}

/// Corta o silêncio das pontas como o `librosa.effects.trim` (60 dB abaixo do
/// pico de RMS, janela 2048, passo 512) que o kokoro-onnx aplica a cada fatia.
pub(crate) fn aparar(audio: &[f32]) -> &[f32] {
    const JANELA: usize = 2048;
    const PASSO: usize = 512;
    if audio.is_empty() {
        return audio;
    }
    let total = audio.len() + JANELA;
    let quadros = 1 + (total - JANELA) / PASSO;
    let metade = JANELA / 2;
    let amostra = |i: usize| -> f32 {
        if i < metade || i - metade >= audio.len() {
            0.0
        } else {
            audio[i - metade]
        }
    };
    let rms: Vec<f32> = (0..quadros)
        .map(|q| {
            let soma: f32 = (0..JANELA).map(|j| amostra(q * PASSO + j).powi(2)).sum();
            (soma / JANELA as f32).sqrt()
        })
        .collect();
    let referencia = rms.iter().cloned().fold(0.0f32, f32::max).max(1e-5);
    let db = |v: f32| 20.0 * (v.max(1e-5) / referencia).log10();
    let ativos: Vec<usize> = (0..quadros).filter(|&q| db(rms[q]) > -60.0).collect();
    match (ativos.first(), ativos.last()) {
        (Some(&a), Some(&z)) => &audio[a * PASSO..((z + 1) * PASSO).min(audio.len())],
        _ => &audio[..0],
    }
}

impl Kokoro {
    fn estilo(&self, voz: &str) -> Result<Arc<Vec<f32>>, FalaError> {
        let mut cache = self.estilos.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = cache.get(voz) {
            return Ok(e.clone());
        }
        let e = Arc::new(ler_npy(&self.arquivo_vozes, voz)?);
        if e.is_empty() || e.len() % TAMANHO_ESTILO != 0 {
            return Err(FalaError::Outro(format!(
                "estilo da voz '{voz}' com tamanho inesperado"
            )));
        }
        cache.insert(voz.to_string(), e.clone());
        Ok(e)
    }

    fn fatia_em_audio(
        &self,
        fonemas: &str,
        estilos: &[f32],
        velocidade: f32,
    ) -> Result<Vec<f32>, FalaError> {
        let tokens: Vec<i64> = fonemas
            .chars()
            .filter_map(|c| self.vocabulario.get(&c).copied())
            .collect();
        if tokens.is_empty() {
            return Ok(Vec::new());
        }
        let linhas = estilos.len() / TAMANHO_ESTILO;
        let linha = tokens.len().min(linhas) - 1;
        let estilo = estilos[linha * TAMANHO_ESTILO..(linha + 1) * TAMANHO_ESTILO].to_vec();

        let mut com_bordas = Vec::with_capacity(tokens.len() + 2);
        com_bordas.push(0i64);
        com_bordas.extend(tokens);
        com_bordas.push(0);
        let n = com_bordas.len();

        let erro = |e: ort::Error| FalaError::Outro(format!("a síntese falhou: {e}"));
        let t_tokens = Tensor::from_array(([1usize, n], com_bordas)).map_err(erro)?;
        let t_estilo = Tensor::from_array(([1usize, TAMANHO_ESTILO], estilo)).map_err(erro)?;
        let t_velocidade = Tensor::from_array(([1usize], vec![velocidade])).map_err(erro)?;

        let mut sessao = self.sessao.lock().unwrap_or_else(|e| e.into_inner());
        let saidas = sessao
            .run(ort::inputs![
                self.entrada_tokens.as_str() => t_tokens,
                "style" => t_estilo,
                "speed" => t_velocidade
            ])
            .map_err(erro)?;
        let (_, audio) = saidas[0].try_extract_tensor::<f32>().map_err(erro)?;
        Ok(aparar(audio).to_vec())
    }
}

/// Parte fonemas longos demais para o modelo, de preferência num espaço.
pub(crate) fn partir(fonemas: &str) -> Vec<String> {
    let mut resto: Vec<char> = fonemas.chars().collect();
    let mut partes = Vec::new();
    while resto.len() > LIMITE_FONEMAS {
        let corte = resto[..LIMITE_FONEMAS]
            .iter()
            .rposition(|c| *c == ' ')
            .filter(|&p| p > 0)
            .unwrap_or(LIMITE_FONEMAS);
        partes.push(resto[..corte].iter().collect::<String>().trim().to_string());
        resto.drain(..corte);
    }
    let ultima: String = resto.iter().collect();
    if !ultima.trim().is_empty() {
        partes.push(ultima.trim().to_string());
    }
    partes.retain(|p| !p.is_empty());
    partes
}

pub fn voz_do_modelo(voz: &str) -> Option<&'static str> {
    VOZES
        .iter()
        .find(|(nome, _)| *nome == voz)
        .map(|(_, id)| *id)
}

pub struct Fatia<'a> {
    pub texto: &'a str,
    pub pausa_depois: f32,
}

pub struct Entrada<'a> {
    pub pasta_espeak: &'a Path,
    pub modelo: &'a Path,
    pub vozes: &'a Path,
    pub voz: &'a str,
    pub velocidade: f32,
}

pub fn falar(
    entrada: &Entrada,
    fatias: &[Fatia],
    progresso: Progresso,
    cancelar: &AtomicBool,
) -> Result<Amostras, FalaError> {
    let Entrada {
        pasta_espeak,
        modelo,
        vozes,
        voz,
        velocidade,
    } = *entrada;
    let id = voz_do_modelo(voz).ok_or_else(|| FalaError::VozAusente(voz.to_string()))?;
    let k = carregar(modelo, vozes)?;
    let estilos = k.estilo(id)?;

    let total = fatias.len();
    let mut dados: Vec<f32> = Vec::new();
    for (i, fatia) in fatias.iter().enumerate() {
        if cancelar.load(Ordering::Relaxed) {
            return Err(FalaError::Cancelado);
        }
        let frases = espeak::fonetizar(pasta_espeak, "pt-br", fatia.texto)?;
        let corrido = espeak::ipa_corrido(&frases);
        let fonemas = corrido.split_whitespace().collect::<Vec<_>>().join(" ");
        if !fonemas.is_empty() {
            for parte in partir(&fonemas) {
                dados.extend(k.fatia_em_audio(&parte, &estilos, velocidade)?);
            }
            if fatia.pausa_depois > 0.0 {
                let silencio = (TAXA as f32 * fatia.pausa_depois) as usize;
                dados.resize(dados.len() + silencio, 0.0);
            }
        }
        progresso(i + 1, total);
    }
    if dados.is_empty() {
        return Err(FalaError::Outro(
            "nada foi sintetizado: o texto não tem fala".into(),
        ));
    }
    Ok(Amostras { dados, taxa: TAXA })
}
