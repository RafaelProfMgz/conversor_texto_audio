//! Voz expressiva (Qwen3-TTS 0.6B Base, quantizado em INT4) em ONNX.
//!
//! O modelo só fala clonando uma voz de referência: cada voz do app é um
//! locutor e uns segundos de códigos de áudio, já calculados, em
//! `qwen3_vozes/`. Por fatia de texto o fluxo é: tokeniza, monta o prefill
//! (texto e áudio da referência intercalados), o talker gera um código por
//! quadro (12,5 quadros por segundo), o preditor completa os outros 15 grupos
//! do quadro e o vocoder transforma tudo em áudio de 24 kHz.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ort::session::Session;
use ort::value::{DynValue, Tensor};
use tokenizers::Tokenizer;

use crate::kokoro::{aparar, Fatia};
use crate::piper::Amostras;
use crate::{FalaError, Progresso};

pub const TAXA: u32 = 24_000;

pub const VOZES: &[(&str, &str)] = &[("clara", "feminina"), ("tomas", "masculina")];

const REFERENCIAS: &[(&str, &str)] = &[
    ("clara", include_str!("qwen3_vozes/clara.json")),
    ("tomas", include_str!("qwen3_vozes/tomas.json")),
];

const ESCONDIDO: usize = 1024;
const TEXTO_ESCONDIDO: usize = 2048;
const GRUPOS: usize = 16;
const VOCABULARIO_TALKER: usize = 3072;
const VOCABULARIO_PREDITOR: usize = 2048;
const CAMADAS: usize = 28;
const CABECAS_KV: usize = 8;
const DIM_CABECA: usize = 128;
const CAMADAS_PREDITOR: usize = 5;

const IM_START: u32 = 151_644;
const ASSISTENTE: u32 = 77_091;
const QUEBRA: u32 = 198;
const TTS_PAD: u32 = 151_671;
const TTS_BOS: u32 = 151_672;
const TTS_EOS: u32 = 151_673;

const CODEC_PAD: usize = 2148;
const CODEC_BOS: usize = 2149;
const CODEC_EOS: usize = 2150;
const CODEC_PENSA: usize = 2154;
const CODEC_PENSA_INICIO: usize = 2156;
const CODEC_PENSA_FIM: usize = 2157;
const IDIOMA_PORTUGUES: usize = 2071;

const TOP_K: usize = 50;
const TEMPERATURA: f32 = 0.9;
const PENALIDADE_REPETICAO: f32 = 1.05;

/// Qual aceleração foi compilada. Sem as features `gpu-*` é só CPU.
pub fn acelerador() -> &'static str {
    if cfg!(feature = "gpu-cuda") {
        "CUDA"
    } else if cfg!(feature = "gpu-webgpu") {
        "WebGPU"
    } else if cfg!(feature = "gpu-directml") {
        "DirectML"
    } else {
        "CPU"
    }
}

/// `NARRAR_SEM_GPU=1` força a CPU num build com GPU.
fn provedores() -> Vec<ort::ep::ExecutionProviderDispatch> {
    #[allow(unused_mut)]
    let mut lista = Vec::new();
    if std::env::var_os("NARRAR_SEM_GPU").is_some() {
        return lista;
    }
    #[cfg(feature = "gpu-cuda")]
    lista.push(ort::ep::CUDA::default().build());
    #[cfg(feature = "gpu-webgpu")]
    lista.push(ort::ep::WebGPU::default().build());
    #[cfg(feature = "gpu-directml")]
    lista.push(ort::ep::DirectML::default().build());
    lista
}

struct Referencia {
    texto: String,
    locutor: Vec<f32>,
    codigos: Vec<[usize; GRUPOS]>,
}

fn referencia(voz: &str) -> Result<Referencia, FalaError> {
    let (_, json) = REFERENCIAS
        .iter()
        .find(|(id, _)| *id == voz)
        .ok_or_else(|| FalaError::VozAusente(voz.to_string()))?;
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| FalaError::Outro(format!("voz embutida: {e}")))?;
    let locutor: Vec<f32> = v["locutor"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|x| x.as_f64())
                .map(|x| x as f32)
                .collect()
        })
        .unwrap_or_default();
    let codigos: Vec<[usize; GRUPOS]> = v["codigos"]
        .as_array()
        .map(|quadros| {
            quadros
                .iter()
                .filter_map(|q| {
                    let g: Vec<usize> = q
                        .as_array()?
                        .iter()
                        .filter_map(|x| x.as_u64().map(|x| x as usize))
                        .collect();
                    g.try_into().ok()
                })
                .collect()
        })
        .unwrap_or_default();
    if locutor.len() != ESCONDIDO || codigos.is_empty() {
        return Err(FalaError::Outro(format!(
            "voz '{voz}' embutida está inválida"
        )));
    }
    Ok(Referencia {
        texto: v["texto"].as_str().unwrap_or_default().to_string(),
        locutor,
        codigos,
    })
}

struct Npy {
    forma: Vec<usize>,
    dados: Vec<f32>,
}

/// Onde começam os dados de um `.npy` de float32 e qual a forma dele.
fn cabecalho_npy(bruto: &[u8]) -> Option<(usize, Vec<usize>)> {
    if bruto.len() < 12 || &bruto[..6] != b"\x93NUMPY" {
        return None;
    }
    let (inicio, tam) = if bruto[6] == 1 {
        (10, u16::from_le_bytes([bruto[8], bruto[9]]) as usize)
    } else {
        (
            12,
            u32::from_le_bytes([bruto[8], bruto[9], bruto[10], bruto[11]]) as usize,
        )
    };
    let texto = std::str::from_utf8(bruto.get(inicio..inicio + tam)?).ok()?;
    if !texto.contains("'<f4'") || texto.contains("'fortran_order': True") {
        return None;
    }
    let depois = &texto[texto.find("'shape'")?..];
    let abre = depois.find('(')?;
    let fecha = depois.find(')')?;
    let forma = depois[abre + 1..fecha]
        .split(',')
        .filter(|p| !p.trim().is_empty())
        .map(|p| p.trim().parse().ok())
        .collect::<Option<Vec<usize>>>()?;
    Some((inicio + tam, forma))
}

fn ler_npy(arquivo: &Path) -> Result<Npy, FalaError> {
    let erro = |m: &str| FalaError::Outro(format!("{} inválido: {m}", arquivo.display()));
    let bruto = std::fs::read(arquivo).map_err(|e| erro(&e.to_string()))?;
    let (inicio, forma) = cabecalho_npy(&bruto).ok_or_else(|| erro("formato .npy inesperado"))?;
    let dados: Vec<f32> = bruto[inicio..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect();
    if dados.len() != forma.iter().product::<usize>() {
        return Err(erro("tamanho não bate com a forma"));
    }
    Ok(Npy { forma, dados })
}

struct Tabela {
    dim: usize,
    dados: Vec<f32>,
}

impl Tabela {
    fn linha(&self, i: usize) -> &[f32] {
        &self.dados[i * self.dim..(i + 1) * self.dim]
    }
}

fn tabela(pasta: &Path, nome: &str, linhas: usize, dim: usize) -> Result<Tabela, FalaError> {
    let arquivo = pasta.join("embeddings").join(format!("{nome}.npy"));
    let n = ler_npy(&arquivo)?;
    if n.forma != [linhas, dim] {
        return Err(FalaError::Outro(format!(
            "{} tem forma {:?} e eram esperados {:?}",
            arquivo.display(),
            n.forma,
            [linhas, dim]
        )));
    }
    Ok(Tabela {
        dim,
        dados: n.dados,
    })
}

/// A tabela de texto tem 1,2 GB; só as linhas dos tokens usados são lidas.
struct TabelaDeTexto {
    arquivo: Mutex<File>,
    inicio: u64,
    linhas: usize,
}

impl TabelaDeTexto {
    fn abrir(arquivo: &Path) -> Result<Self, FalaError> {
        let erro = |m: &str| FalaError::Outro(format!("{} inválido: {m}", arquivo.display()));
        let mut f = File::open(arquivo).map_err(|e| erro(&e.to_string()))?;
        let mut cab = vec![0u8; 512];
        let lido = f.read(&mut cab).map_err(|e| erro(&e.to_string()))?;
        let (inicio, forma) =
            cabecalho_npy(&cab[..lido]).ok_or_else(|| erro("formato .npy inesperado"))?;
        if forma.len() != 2 || forma[1] != TEXTO_ESCONDIDO {
            return Err(erro("forma inesperada"));
        }
        Ok(Self {
            arquivo: Mutex::new(f),
            inicio: inicio as u64,
            linhas: forma[0],
        })
    }

    fn linha(&self, id: u32, saida: &mut [f32]) -> Result<(), FalaError> {
        let id = id as usize;
        if id >= self.linhas {
            return Err(FalaError::Outro(format!("token {id} fora da tabela")));
        }
        let mut bruto = vec![0u8; TEXTO_ESCONDIDO * 4];
        let mut f = self.arquivo.lock().unwrap_or_else(|e| e.into_inner());
        let pos = self.inicio + (id * TEXTO_ESCONDIDO * 4) as u64;
        f.seek(SeekFrom::Start(pos))
            .and_then(|_| f.read_exact(&mut bruto))
            .map_err(|e| FalaError::Outro(format!("não li a tabela de texto: {e}")))?;
        for (s, c) in saida.iter_mut().zip(bruto.as_chunks::<4>().0) {
            *s = f32::from_le_bytes(*c);
        }
        Ok(())
    }
}

struct Linear {
    peso: Vec<f32>,
    vies: Vec<f32>,
    entrada: usize,
}

impl Linear {
    fn carregar(pasta: &Path, nome: &str, saida: usize, entrada: usize) -> Result<Self, FalaError> {
        let dir = pasta.join("embeddings");
        let peso = ler_npy(&dir.join(format!("{nome}_weight.npy")))?;
        let vies = ler_npy(&dir.join(format!("{nome}_bias.npy")))?;
        if peso.forma != [saida, entrada] || vies.forma != [saida] {
            return Err(FalaError::Outro(format!(
                "projeção {nome} com forma inesperada"
            )));
        }
        Ok(Self {
            peso: peso.dados,
            vies: vies.dados,
            entrada,
        })
    }

    fn aplicar(&self, x: &[f32], saida: &mut [f32]) {
        for ((s, linha), b) in saida
            .iter_mut()
            .zip(self.peso.chunks_exact(self.entrada))
            .zip(&self.vies)
        {
            *s = produto(linha, x) + b;
        }
    }
}

fn produto(a: &[f32], b: &[f32]) -> f32 {
    let mut acc = [0.0f32; 8];
    let (ca, ra) = a.as_chunks::<8>();
    let (cb, rb) = b.as_chunks::<8>();
    let resto: f32 = ra.iter().zip(rb).map(|(x, y)| x * y).sum();
    for (x, y) in ca.iter().zip(cb) {
        for i in 0..8 {
            acc[i] += x[i] * y[i];
        }
    }
    acc.iter().sum::<f32>() + resto
}

struct Qwen3 {
    prefill: Mutex<Session>,
    decode: Mutex<Session>,
    preditor: Mutex<Session>,
    vocoder: Mutex<Session>,
    saidas_decode: [String; 2],
    saidas_preditor: [String; 2],
    tokenizador: Tokenizer,
    texto: TabelaDeTexto,
    fc1: Linear,
    fc2: Linear,
    codec: Tabela,
    preditor_codec: Vec<Tabela>,
}

static CARREGADO: Mutex<Option<(PathBuf, Arc<Qwen3>)>> = Mutex::new(None);

fn erro_ort(contexto: &str, e: impl std::fmt::Display) -> FalaError {
    FalaError::Outro(format!("{contexto}: {e}"))
}

/// O vocoder fica na CPU: no WebGPU de uma AMD Vega ele devolve ruído, e é o
/// único modelo que isso quebra. `NARRAR_VOCODER_GPU=1` manda para a GPU.
fn sessao(pasta: &Path, nome: &str, gpu: bool) -> Result<Session, FalaError> {
    let na_gpu =
        gpu || (nome == "vocoder.onnx" && std::env::var_os("NARRAR_VOCODER_GPU").is_some());
    let arquivo = pasta.join("int4").join(nome);
    let ambiente = crate::piper::ambiente()?;
    let mut b = Session::builder(ambiente).map_err(|e| erro_ort("onnxruntime", e))?;
    let eps = if na_gpu { provedores() } else { Vec::new() };
    if !eps.is_empty() {
        b = b
            .with_execution_providers(eps)
            .map_err(|e| erro_ort("aceleração por GPU", e))?;
    }
    b.commit_from_file(&arquivo)
        .map_err(|e| erro_ort(&format!("não consegui carregar {nome}"), e))
}

fn nomes_de_saida(s: &Session, a: usize, b: usize) -> Result<[String; 2], FalaError> {
    let saidas = s.outputs();
    match (saidas.get(a), saidas.get(b)) {
        (Some(x), Some(y)) => Ok([x.name().to_string(), y.name().to_string()]),
        _ => Err(FalaError::Outro(
            "modelo com menos saídas que o esperado".into(),
        )),
    }
}

fn carregar(pasta: &Path) -> Result<Arc<Qwen3>, FalaError> {
    let mut cache = CARREGADO.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((caminho, q)) = cache.as_ref() {
        if caminho == pasta {
            return Ok(q.clone());
        }
    }
    let decode = sessao(pasta, "talker_decode.onnx", true)?;
    let preditor = sessao(pasta, "code_predictor.onnx", true)?;
    let saidas_decode = nomes_de_saida(&decode, 2, 3)?;
    let saidas_preditor = nomes_de_saida(&preditor, 1, 2)?;
    let tokenizador = Tokenizer::from_file(pasta.join("tokenizer").join("tokenizer.json"))
        .map_err(|e| FalaError::Outro(format!("tokenizador do Qwen3: {e}")))?;
    let preditor_codec = (0..GRUPOS - 1)
        .map(|g| {
            tabela(
                pasta,
                &format!("cp_codec_embedding_{g}"),
                VOCABULARIO_PREDITOR,
                ESCONDIDO,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let q = Arc::new(Qwen3 {
        prefill: Mutex::new(sessao(pasta, "talker_prefill.onnx", true)?),
        decode: Mutex::new(decode),
        preditor: Mutex::new(preditor),
        vocoder: Mutex::new(sessao(pasta, "vocoder.onnx", false)?),
        saidas_decode,
        saidas_preditor,
        tokenizador,
        texto: TabelaDeTexto::abrir(&pasta.join("embeddings").join("text_embedding.npy"))?,
        fc1: Linear::carregar(
            pasta,
            "text_projection_fc1",
            TEXTO_ESCONDIDO,
            TEXTO_ESCONDIDO,
        )?,
        fc2: Linear::carregar(pasta, "text_projection_fc2", ESCONDIDO, TEXTO_ESCONDIDO)?,
        codec: tabela(
            pasta,
            "talker_codec_embedding",
            VOCABULARIO_TALKER,
            ESCONDIDO,
        )?,
        preditor_codec,
    });
    *cache = Some((pasta.to_path_buf(), q.clone()));
    Ok(q)
}

/// SplitMix64: sorteio simples, sem dependência.
struct Sorteio(u64);

impl Sorteio {
    fn novo() -> Self {
        let relogio = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        Self(relogio ^ 0x9E37_79B9_7F4A_7C15)
    }

    fn proximo(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Top-k com temperatura. `-inf` nunca é sorteado.
fn amostrar(logits: &[f32], sorteio: &mut Sorteio) -> usize {
    let mut candidatos: Vec<(usize, f32)> = logits
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, l)| l.is_finite())
        .collect();
    if candidatos.is_empty() {
        return 0;
    }
    let k = TOP_K.min(candidatos.len());
    candidatos.select_nth_unstable_by(k - 1, |a, b| b.1.total_cmp(&a.1));
    candidatos.truncate(k);
    let maior = candidatos.iter().map(|c| c.1).fold(f32::MIN, f32::max);
    let pesos: Vec<f32> = candidatos
        .iter()
        .map(|c| ((c.1 - maior) / TEMPERATURA).exp())
        .collect();
    let soma: f32 = pesos.iter().sum();
    let mut alvo = sorteio.proximo() * soma;
    for (c, p) in candidatos.iter().zip(&pesos) {
        alvo -= p;
        if alvo <= 0.0 {
            return c.0;
        }
    }
    candidatos[k - 1].0
}

fn soma_em(destino: &mut [f32], origem: &[f32]) {
    for (d, o) in destino.iter_mut().zip(origem) {
        *d += o;
    }
}

fn tensor<T: ort::value::PrimitiveTensorElementType + Clone + std::fmt::Debug + 'static>(
    forma: &[usize],
    dados: Vec<T>,
) -> Result<Tensor<T>, FalaError> {
    Tensor::from_array((forma.to_vec(), dados)).map_err(|e| erro_ort("tensor de entrada", e))
}

impl Qwen3 {
    fn projetar(&self, id: u32) -> Result<Vec<f32>, FalaError> {
        let mut bruto = vec![0.0f32; TEXTO_ESCONDIDO];
        self.texto.linha(id, &mut bruto)?;
        let mut oculto = vec![0.0f32; TEXTO_ESCONDIDO];
        self.fc1.aplicar(&bruto, &mut oculto);
        for v in &mut oculto {
            *v /= 1.0 + (-*v).exp();
        }
        let mut saida = vec![0.0f32; ESCONDIDO];
        self.fc2.aplicar(&oculto, &mut saida);
        Ok(saida)
    }

    fn ids(&self, texto: &str) -> Result<Vec<u32>, FalaError> {
        self.tokenizador
            .encode(texto, false)
            .map(|e| e.get_ids().to_vec())
            .map_err(|e| FalaError::Outro(format!("tokenizador do Qwen3: {e}")))
    }

    /// Sequência de entrada do talker: papel, prefixo de idioma e locutor, e
    /// então o bloco em que texto (referência + fatia) e áudio da referência
    /// andam intercalados.
    fn prefill(&self, ref_: &Referencia, texto: &str) -> Result<Vec<f32>, FalaError> {
        let mensagem = self.ids(&format!(
            "<|im_start|>assistant\n{texto}<|im_end|>\n<|im_start|>assistant\n"
        ))?;
        let da_referencia = self.ids(&format!(
            "<|im_start|>assistant\n{}<|im_end|>\n",
            ref_.texto
        ))?;
        if mensagem.len() < 9 || da_referencia.len() < 6 {
            return Err(FalaError::Outro("texto curto demais para o Qwen3".into()));
        }
        debug_assert_eq!(mensagem[..3], [IM_START, ASSISTENTE, QUEBRA]);
        let corpo = &mensagem[3..mensagem.len() - 5];
        let da_ref = &da_referencia[3..da_referencia.len() - 2];

        let pad = self.projetar(TTS_PAD)?;
        let bos = self.projetar(TTS_BOS)?;
        let eos = self.projetar(TTS_EOS)?;
        let codec_pad = self.codec.linha(CODEC_PAD);
        let codec_bos = self.codec.linha(CODEC_BOS);

        let mut seq: Vec<f32> = Vec::new();
        for &id in &mensagem[..3] {
            seq.extend(self.projetar(id)?);
        }
        for c in [
            CODEC_PENSA,
            CODEC_PENSA_INICIO,
            IDIOMA_PORTUGUES,
            CODEC_PENSA_FIM,
        ] {
            let mut v = pad.clone();
            soma_em(&mut v, self.codec.linha(c));
            seq.extend(v);
        }
        let mut locutor = pad.clone();
        soma_em(&mut locutor, &ref_.locutor);
        seq.extend(locutor);
        let mut transicao = bos;
        soma_em(&mut transicao, codec_pad);
        seq.extend(transicao);

        for &id in da_ref.iter().chain(corpo) {
            let mut v = self.projetar(id)?;
            soma_em(&mut v, codec_pad);
            seq.extend(v);
        }
        let mut fim = eos;
        soma_em(&mut fim, codec_pad);
        seq.extend(fim);

        let mut abre = codec_bos.to_vec();
        soma_em(&mut abre, &pad);
        seq.extend(abre);
        for quadro in &ref_.codigos {
            let mut v = self.codec.linha(quadro[0]).to_vec();
            for g in 0..GRUPOS - 1 {
                soma_em(&mut v, self.preditor_codec[g].linha(quadro[g + 1]));
            }
            soma_em(&mut v, &pad);
            seq.extend(v);
        }
        Ok(seq)
    }

    /// Gera os códigos de uma fatia. Volta com um vetor de quadros.
    fn gerar(
        &self,
        ref_: &Referencia,
        texto: &str,
        sorteio: &mut Sorteio,
        cancelar: &AtomicBool,
    ) -> Result<Vec<[usize; GRUPOS]>, FalaError> {
        let entrada = self.prefill(ref_, texto)?;
        let t = entrada.len() / ESCONDIDO;
        let pad = self.projetar(TTS_PAD)?;

        let erro = |e: ort::Error| erro_ort("o talker falhou", e);
        let mut logits: Vec<f32>;
        let mut escondido: Vec<f32>;
        let mut chaves: DynValue;
        let mut valores: DynValue;
        {
            let posicoes: Vec<i64> = (0..3).flat_map(|_| 0..t as i64).collect();
            let mut s = self.prefill.lock().unwrap_or_else(|e| e.into_inner());
            let saidas = s
                .run(ort::inputs![
                    "inputs_embeds" => tensor(&[1, t, ESCONDIDO], entrada)?,
                    "attention_mask" => tensor(&[1, t], vec![1i64; t])?,
                    "position_ids" => tensor(&[3, 1, t], posicoes)?
                ])
                .map_err(erro)?;
            let (_, l) = saidas[0].try_extract_tensor::<f32>().map_err(erro)?;
            logits = l[l.len() - VOCABULARIO_TALKER..].to_vec();
            let (_, h) = saidas[1].try_extract_tensor::<f32>().map_err(erro)?;
            escondido = h[h.len() - ESCONDIDO..].to_vec();
            let camada = CABECAS_KV * t * DIM_CABECA;
            let mut ks = Vec::with_capacity(CAMADAS * camada);
            let mut vs = Vec::with_capacity(CAMADAS * camada);
            for i in 0..CAMADAS {
                let (_, k) = saidas[2 + 2 * i]
                    .try_extract_tensor::<f32>()
                    .map_err(erro)?;
                let (_, v) = saidas[3 + 2 * i]
                    .try_extract_tensor::<f32>()
                    .map_err(erro)?;
                ks.extend_from_slice(k);
                vs.extend_from_slice(v);
            }
            let forma = [CAMADAS, 1, CABECAS_KV, t, DIM_CABECA];
            chaves = tensor(&forma, ks)?.into_dyn();
            valores = tensor(&forma, vs)?.into_dyn();
        }

        let limite = (texto.chars().count() * 2 + 30).min(1500);
        let mut quadros: Vec<[usize; GRUPOS]> = Vec::new();
        let mut gerados: Vec<usize> = Vec::new();
        for passo in 0..limite {
            let posicao = t + passo;
            if cancelar.load(Ordering::Relaxed) {
                return Err(FalaError::Cancelado);
            }
            let fim = logits[CODEC_EOS];
            for l in &mut logits[VOCABULARIO_TALKER - 1024..] {
                *l = f32::NEG_INFINITY;
            }
            logits[CODEC_EOS] = if passo < 2 { f32::NEG_INFINITY } else { fim };
            for &g in &gerados {
                let l = logits[g];
                if l.is_finite() {
                    logits[g] = if l > 0.0 {
                        l / PENALIDADE_REPETICAO
                    } else {
                        l * PENALIDADE_REPETICAO
                    };
                }
            }
            let grupo0 = amostrar(&logits, sorteio);
            if grupo0 == CODEC_EOS {
                break;
            }
            gerados.push(grupo0);
            let mut quadro = [0usize; GRUPOS];
            quadro[0] = grupo0;
            self.completar(&escondido, &mut quadro, sorteio)?;
            quadros.push(quadro);

            let mut proximo = self.codec.linha(grupo0).to_vec();
            for g in 0..GRUPOS - 1 {
                soma_em(&mut proximo, self.preditor_codec[g].linha(quadro[g + 1]));
            }
            soma_em(&mut proximo, &pad);

            let mut s = self.decode.lock().unwrap_or_else(|e| e.into_inner());
            let mut saidas = s
                .run(ort::inputs![
                    "inputs_embeds" => tensor(&[1, 1, ESCONDIDO], proximo)?,
                    "attention_mask" => tensor(&[1, posicao + 1], vec![1i64; posicao + 1])?,
                    "position_ids" => tensor(&[3, 1, 1], vec![posicao as i64; 3])?,
                    "past_keys" => chaves,
                    "past_values" => valores
                ])
                .map_err(erro)?;
            let (_, l) = saidas[0].try_extract_tensor::<f32>().map_err(erro)?;
            logits.clear();
            logits.extend_from_slice(&l[l.len() - VOCABULARIO_TALKER..]);
            let (_, h) = saidas[1].try_extract_tensor::<f32>().map_err(erro)?;
            escondido.clear();
            escondido.extend_from_slice(&h[h.len() - ESCONDIDO..]);
            let faltou = || FalaError::Outro("o talker não devolveu o cache".into());
            chaves = saidas.remove(&self.saidas_decode[0]).ok_or_else(faltou)?;
            valores = saidas.remove(&self.saidas_decode[1]).ok_or_else(faltou)?;
        }
        Ok(quadros)
    }

    /// Preenche os grupos 1 a 15 do quadro a partir do estado do talker.
    fn completar(
        &self,
        escondido: &[f32],
        quadro: &mut [usize; GRUPOS],
        sorteio: &mut Sorteio,
    ) -> Result<(), FalaError> {
        let erro = |e: ort::Error| erro_ort("o preditor falhou", e);
        let mut primeira = escondido.to_vec();
        primeira.extend_from_slice(self.codec.linha(quadro[0]));
        let mut entrada: Tensor<f32> = tensor(&[1, 2, ESCONDIDO], primeira)?;
        let vazio = [CAMADAS_PREDITOR, 1, CABECAS_KV, 0, DIM_CABECA];
        let mut chaves = tensor::<f32>(&vazio, Vec::new())?.into_dyn();
        let mut valores = tensor::<f32>(&vazio, Vec::new())?.into_dyn();
        let mut s = self.preditor.lock().unwrap_or_else(|e| e.into_inner());
        for g in 0..GRUPOS - 1 {
            let mut saidas = s
                .run(ort::inputs![
                    "inputs_embeds" => entrada,
                    "generation_steps" => tensor(&[1], vec![g as i64])?,
                    "past_keys" => chaves,
                    "past_values" => valores
                ])
                .map_err(erro)?;
            let (_, l) = saidas[0].try_extract_tensor::<f32>().map_err(erro)?;
            let token = amostrar(&l[l.len() - VOCABULARIO_PREDITOR..], sorteio);
            quadro[g + 1] = token;
            let faltou = || FalaError::Outro("o preditor não devolveu o cache".into());
            chaves = saidas.remove(&self.saidas_preditor[0]).ok_or_else(faltou)?;
            valores = saidas.remove(&self.saidas_preditor[1]).ok_or_else(faltou)?;
            drop(saidas);
            entrada = tensor(
                &[1, 1, ESCONDIDO],
                self.preditor_codec[g].linha(token).to_vec(),
            )?;
        }
        Ok(())
    }

    /// Voz da referência + fala nova passam juntas pelo vocoder; o trecho da
    /// referência é cortado depois, na proporção dos quadros.
    fn vocodificar(
        &self,
        ref_: &Referencia,
        quadros: &[[usize; GRUPOS]],
    ) -> Result<Vec<f32>, FalaError> {
        let total = ref_.codigos.len() + quadros.len();
        let mut codigos = vec![0i64; GRUPOS * total];
        for (t, q) in ref_.codigos.iter().chain(quadros).enumerate() {
            for (g, c) in q.iter().enumerate() {
                codigos[g * total + t] = *c as i64;
            }
        }
        let erro = |e: ort::Error| erro_ort("o vocoder falhou", e);
        let mut s = self.vocoder.lock().unwrap_or_else(|e| e.into_inner());
        let saidas = s
            .run(ort::inputs!["codes" => tensor(&[1, GRUPOS, total], codigos)?])
            .map_err(erro)?;
        let (_, onda) = saidas[0].try_extract_tensor::<f32>().map_err(erro)?;
        let corte = (ref_.codigos.len() as f64 / total as f64 * onda.len() as f64) as usize;
        Ok(onda[corte.min(onda.len())..].to_vec())
    }
}

pub struct Entrada<'a> {
    pub pasta: &'a Path,
    pub voz: &'a str,
}

pub fn falar(
    entrada: &Entrada,
    fatias: &[Fatia],
    progresso: Progresso,
    cancelar: &AtomicBool,
) -> Result<Amostras, FalaError> {
    let ref_ = referencia(entrada.voz)?;
    let q = carregar(entrada.pasta)?;
    let mut sorteio = Sorteio::novo();

    let total = fatias.len();
    let mut dados: Vec<f32> = Vec::new();
    for (i, fatia) in fatias.iter().enumerate() {
        if cancelar.load(Ordering::Relaxed) {
            return Err(FalaError::Cancelado);
        }
        let quadros = q.gerar(&ref_, fatia.texto, &mut sorteio, cancelar)?;
        if !quadros.is_empty() {
            let onda = q.vocodificar(&ref_, &quadros)?;
            dados.extend(aparar(&onda));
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

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn vozes_embutidas_sao_validas() {
        for (id, _) in VOZES {
            let r = referencia(id).unwrap();
            assert_eq!(r.locutor.len(), ESCONDIDO);
            assert!(r.codigos.len() > 30, "{id}: referência curta");
            assert!(r
                .codigos
                .iter()
                .flatten()
                .all(|c| *c < VOCABULARIO_PREDITOR));
            assert!(!r.texto.is_empty());
        }
        assert!(matches!(referencia("zeca"), Err(FalaError::VozAusente(_))));
    }

    #[test]
    fn cabecalho_npy_le_a_forma() {
        let mut b = b"\x93NUMPY\x01\x00".to_vec();
        let h = "{'descr': '<f4', 'fortran_order': False, 'shape': (3, 2), }";
        let tam = h.len() + 1;
        b.extend((tam as u16).to_le_bytes());
        b.extend(h.as_bytes());
        b.push(b'\n');
        let (inicio, forma) = cabecalho_npy(&b).unwrap();
        assert_eq!(inicio, b.len());
        assert_eq!(forma, [3, 2]);
        assert!(cabecalho_npy(b"nada").is_none());
    }

    #[test]
    fn sorteio_fica_entre_zero_e_um_e_amostragem_ignora_infinito() {
        let mut s = Sorteio(7);
        for _ in 0..1000 {
            let x = s.proximo();
            assert!((0.0..1.0).contains(&x));
        }
        let mut logits = vec![f32::NEG_INFINITY; 100];
        logits[42] = 3.0;
        logits[7] = 2.0;
        for _ in 0..200 {
            let t = amostrar(&logits, &mut s);
            assert!(t == 42 || t == 7);
        }
    }

    #[test]
    fn produto_bate_com_a_conta_ingenua() {
        let a: Vec<f32> = (0..37).map(|i| i as f32 * 0.5).collect();
        let b: Vec<f32> = (0..37).map(|i| 1.0 - i as f32 * 0.1).collect();
        let esperado: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
        assert!((produto(&a, &b) - esperado).abs() < 1e-3);
    }
}
