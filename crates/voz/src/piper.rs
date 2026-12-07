//! Voz Piper: espeak-ng para os fonemas, ONNX para o áudio. Mesmo caminho do
//! `piper-tts` 1.7, frase por frase.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use ort::environment::Environment;

use ort::session::Session;
use ort::value::Tensor;

use crate::{espeak, FalaError, Progresso};

const BOS: &str = "^";
const EOS: &str = "$";
const PAD: &str = "_";

pub struct Amostras {
    pub dados: Vec<f32>,
    pub taxa: u32,
}

struct VozPiper {
    sessao: Mutex<Session>,
    ids: HashMap<String, Vec<i64>>,
    taxa: u32,
    escalas: [f32; 3],
    voz_espeak: String,
    multifalante: bool,
}

static CARREGADAS: Mutex<Vec<(PathBuf, Arc<VozPiper>)>> = Mutex::new(Vec::new());

static AMBIENTE: OnceLock<Environment> = OnceLock::new();

pub fn ambiente() -> Result<&'static Environment, FalaError> {
    if let Some(a) = AMBIENTE.get() {
        return Ok(a);
    }
    let novo = ort::init()
        .with_name("narrar")
        .build()
        .map_err(|e| erro_ort("não iniciei o onnxruntime", e))?;
    Ok(AMBIENTE.get_or_init(|| novo))
}

fn erro_ort(contexto: &str, e: impl std::fmt::Display) -> FalaError {
    FalaError::Outro(format!("{contexto}: {e}"))
}

fn carregar(modelo: &Path) -> Result<Arc<VozPiper>, FalaError> {
    let mut cache = CARREGADAS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, v)) = cache.iter().find(|(c, _)| c == modelo) {
        return Ok(v.clone());
    }

    let mut config = modelo.as_os_str().to_owned();
    config.push(".json");
    let texto = std::fs::read_to_string(&config)
        .map_err(|e| FalaError::Outro(format!("não li {}: {e}", Path::new(&config).display())))?;
    let json: serde_json::Value = serde_json::from_str(&texto)
        .map_err(|e| FalaError::Outro(format!("config da voz inválida: {e}")))?;

    if json["phoneme_type"].as_str().unwrap_or("espeak") != "espeak" {
        return Err(FalaError::Outro("só vozes com fonemas do espeak".into()));
    }
    let mut ids = HashMap::new();
    for (simbolo, lista) in json["phoneme_id_map"]
        .as_object()
        .ok_or_else(|| FalaError::Outro("config da voz sem phoneme_id_map".into()))?
    {
        let valores = lista
            .as_array()
            .map(|l| l.iter().filter_map(|v| v.as_i64()).collect())
            .unwrap_or_default();
        ids.insert(simbolo.clone(), valores);
    }
    let inferencia = &json["inference"];
    let escala = |chave: &str, padrao: f64| inferencia[chave].as_f64().unwrap_or(padrao) as f32;

    let sessao = Session::builder(ambiente()?)
        .and_then(|mut b| b.commit_from_file(modelo))
        .map_err(|e| erro_ort("não consegui carregar a voz", e))?;

    let voz = Arc::new(VozPiper {
        sessao: Mutex::new(sessao),
        ids,
        taxa: json["audio"]["sample_rate"].as_u64().unwrap_or(22050) as u32,
        escalas: [
            escala("noise_scale", 0.667),
            escala("length_scale", 1.0),
            escala("noise_w", 0.8),
        ],
        voz_espeak: json["espeak"]["voice"]
            .as_str()
            .unwrap_or("pt-br")
            .to_string(),
        multifalante: json["num_speakers"].as_u64().unwrap_or(1) > 1,
    });
    cache.push((modelo.to_path_buf(), voz.clone()));
    Ok(voz)
}

impl VozPiper {
    /// Fonema fora do mapa é descartado, como no piper.
    fn ids_da_frase(&self, fonemas: &[String]) -> Vec<i64> {
        let vazio = Vec::new();
        let pad = self.ids.get(PAD).unwrap_or(&vazio);
        let mut ids = Vec::with_capacity(fonemas.len() * 2 + 4);
        ids.extend(self.ids.get(BOS).unwrap_or(&vazio));
        ids.extend(pad);
        for f in fonemas {
            if let Some(i) = self.ids.get(f) {
                ids.extend(i);
                ids.extend(pad);
            }
        }
        ids.extend(self.ids.get(EOS).unwrap_or(&vazio));
        ids
    }

    fn frase_em_audio(&self, ids: Vec<i64>) -> Result<Vec<f32>, FalaError> {
        let n = ids.len();
        let entrada =
            Tensor::from_array(([1usize, n], ids)).map_err(|e| erro_ort("tensor de entrada", e))?;
        let tamanho = Tensor::from_array(([1usize], vec![n as i64]))
            .map_err(|e| erro_ort("tensor de tamanho", e))?;
        let escalas = Tensor::from_array(([3usize], self.escalas.to_vec()))
            .map_err(|e| erro_ort("tensor de escalas", e))?;

        let mut sessao = self.sessao.lock().unwrap_or_else(|e| e.into_inner());
        let saidas = if self.multifalante {
            let falante = Tensor::from_array(([1usize], vec![0i64]))
                .map_err(|e| erro_ort("tensor de falante", e))?;
            sessao.run(ort::inputs![
                "input" => entrada,
                "input_lengths" => tamanho,
                "scales" => escalas,
                "sid" => falante
            ])
        } else {
            sessao.run(ort::inputs![
                "input" => entrada,
                "input_lengths" => tamanho,
                "scales" => escalas
            ])
        }
        .map_err(|e| erro_ort("a síntese falhou", e))?;

        let (_, audio) = saidas[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| erro_ort("saída da voz", e))?;
        Ok(audio.to_vec())
    }
}

/// Cada frase é normalizada para o pico 1.0, como o piper faz.
fn normalizar(audio: &mut [f32]) {
    let pico = audio.iter().fold(0.0f32, |m, a| m.max(a.abs()));
    if pico < 1e-8 {
        audio.fill(0.0);
        return;
    }
    for a in audio.iter_mut() {
        *a = (*a / pico).clamp(-1.0, 1.0);
    }
}

pub fn falar(
    pasta_espeak: &Path,
    modelo: &Path,
    texto: &str,
    progresso: Progresso,
    cancelar: &AtomicBool,
) -> Result<Amostras, FalaError> {
    let voz = carregar(modelo)?;
    let mut frases = espeak::fonetizar(pasta_espeak, &voz.voz_espeak, texto)?;
    frases.retain(|f| !f.is_empty());
    if frases.is_empty() {
        return Err(FalaError::Outro(
            "nada foi sintetizado: o texto não tem fala".into(),
        ));
    }

    let total = frases.len();
    let mut dados = Vec::new();
    for (i, fonemas) in frases.iter().enumerate() {
        if cancelar.load(Ordering::Relaxed) {
            return Err(FalaError::Cancelado);
        }
        let mut audio = voz.frase_em_audio(voz.ids_da_frase(fonemas))?;
        normalizar(&mut audio);
        dados.extend(audio);
        progresso(i + 1, total);
    }
    Ok(Amostras {
        dados,
        taxa: voz.taxa,
    })
}
