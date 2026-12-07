//! Modelos que não vão no repositório: moram em `vozes/<pasta>/` e são
//! baixados na primeira vez que alguém usa a voz. Vale para o Kokoro e para o
//! Qwen3-TTS; cada um descreve o seu `Pacote`.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use narrar_nucleo::caminhos::Pastas;

use crate::{FalaError, Progresso};

/// O tamanho exato serve à barra de progresso e a reconhecer um arquivo inteiro.
/// `caminho` vale tanto no disco (dentro da pasta do pacote) quanto na URL.
pub struct Arquivo {
    pub caminho: &'static str,
    pub tamanho: u64,
}

pub struct Pacote {
    pub pasta: &'static str,
    pub base: &'static str,
    pub arquivos: &'static [Arquivo],
    /// `(destino, origem)`: arquivo idêntico a outro, que o modelo exige com
    /// nome próprio. Vira link físico, ou cópia onde o disco não faz link.
    pub copias: &'static [(&'static str, &'static str)],
}

const BASE_KOKORO: &str =
    "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0";

/// Versão fixa: modelo novo pode mudar o vocabulário.
pub const ARQUIVOS: [Arquivo; 2] = [
    Arquivo {
        caminho: "kokoro-v1.0.onnx",
        tamanho: 325_532_387,
    },
    Arquivo {
        caminho: "voices-v1.0.bin",
        tamanho: 28_214_398,
    },
];

pub const KOKORO: Pacote = Pacote {
    pasta: "kokoro",
    base: BASE_KOKORO,
    arquivos: &ARQUIVOS,
    copias: &[],
};

/// Export ONNX do Qwen3-TTS-12Hz-0.6B-Base feito pela WaveKat (Apache 2.0),
/// preso a uma revisão: a lista de arquivos e os tamanhos valem para ela.
pub(crate) const BASE_QWEN3: &str = "https://huggingface.co/wavekat/Qwen3-TTS-0.6B-Base-ONNX/resolve/177cd39e2ddab0d4d7ce5152a7abc2d382621158";

pub const ARQUIVOS_QWEN3: [Arquivo; 29] = [
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_0.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_1.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_2.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_3.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_4.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_5.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_6.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_7.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_8.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_9.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_10.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_11.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_12.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_13.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/cp_codec_embedding_14.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "embeddings/talker_codec_embedding.npy",
        tamanho: 12583040,
    },
    Arquivo {
        caminho: "embeddings/text_embedding.npy",
        tamanho: 1244659840,
    },
    Arquivo {
        caminho: "embeddings/text_projection_fc1_bias.npy",
        tamanho: 8320,
    },
    Arquivo {
        caminho: "embeddings/text_projection_fc1_weight.npy",
        tamanho: 16777344,
    },
    Arquivo {
        caminho: "embeddings/text_projection_fc2_bias.npy",
        tamanho: 4224,
    },
    Arquivo {
        caminho: "embeddings/text_projection_fc2_weight.npy",
        tamanho: 8388736,
    },
    Arquivo {
        caminho: "int4/code_predictor.onnx",
        tamanho: 360475,
    },
    Arquivo {
        caminho: "int4/code_predictor.onnx.data",
        tamanho: 335306752,
    },
    Arquivo {
        caminho: "int4/talker_decode.onnx",
        tamanho: 3779217,
    },
    Arquivo {
        caminho: "int4/talker_prefill.onnx",
        tamanho: 3996526,
    },
    Arquivo {
        caminho: "int4/talker_prefill.onnx.data",
        tamanho: 471736320,
    },
    Arquivo {
        caminho: "int4/vocoder.onnx",
        tamanho: 3154931,
    },
    Arquivo {
        caminho: "int4/vocoder.onnx.data",
        tamanho: 912219264,
    },
    Arquivo {
        caminho: "tokenizer/tokenizer.json",
        tamanho: 11423986,
    },
];

/// O talker de decode e o de prefill compartilham os mesmos pesos, mas o ONNX
/// de cada um aponta para um `.data` com o nome dele.
pub const QWEN3: Pacote = Pacote {
    pasta: "qwen3",
    base: BASE_QWEN3,
    arquivos: &ARQUIVOS_QWEN3,
    copias: &[(
        "int4/talker_decode.onnx.data",
        "int4/talker_prefill.onnx.data",
    )],
};

impl Pacote {
    pub fn pasta(&self, pastas: &Pastas) -> PathBuf {
        pastas.vozes.join(self.pasta)
    }

    pub fn caminho(&self, pastas: &Pastas, arquivo: &str) -> PathBuf {
        self.pasta(pastas).join(arquivo)
    }

    fn completo(&self, pastas: &Pastas, arquivo: &str, tamanho: u64) -> bool {
        std::fs::metadata(self.caminho(pastas, arquivo)).is_ok_and(|m| m.len() == tamanho)
    }

    fn tamanho_de(&self, arquivo: &str) -> u64 {
        self.arquivos
            .iter()
            .find(|a| a.caminho == arquivo)
            .map_or(0, |a| a.tamanho)
    }

    pub fn total(&self) -> u64 {
        self.arquivos.iter().map(|a| a.tamanho).sum()
    }

    pub fn instalado(&self, pastas: &Pastas) -> bool {
        self.arquivos
            .iter()
            .all(|a| self.completo(pastas, a.caminho, a.tamanho))
            && self
                .copias
                .iter()
                .all(|(d, o)| self.completo(pastas, d, self.tamanho_de(o)))
    }

    pub fn falta_baixar(&self, pastas: &Pastas) -> u64 {
        self.arquivos
            .iter()
            .filter(|a| !self.completo(pastas, a.caminho, a.tamanho))
            .map(|a| a.tamanho)
            .sum()
    }

    /// O progresso é em bytes: `(baixados, total)`.
    pub fn baixar(
        &self,
        pastas: &Pastas,
        progresso: Progresso,
        cancelar: &AtomicBool,
    ) -> Result<(), FalaError> {
        let pasta = self.pasta(pastas);
        std::fs::create_dir_all(&pasta)
            .map_err(|e| FalaError::Outro(format!("não criei {}: {e}", pasta.display())))?;

        let total = self.total();
        let mut lido: u64 = 0;
        let agente: ureq::Agent = ureq::Agent::config_builder()
            .timeout_connect(Some(std::time::Duration::from_secs(30)))
            .timeout_recv_response(Some(std::time::Duration::from_secs(60)))
            .user_agent("narrar")
            .build()
            .into();

        for arquivo in self.arquivos {
            let (nome, tamanho) = (arquivo.caminho, arquivo.tamanho);
            if self.completo(pastas, nome, tamanho) {
                lido += tamanho;
                progresso(lido as usize, total as usize);
                continue;
            }
            let destino = self.caminho(pastas, nome);
            if let Some(pai) = destino.parent() {
                std::fs::create_dir_all(pai)
                    .map_err(|e| FalaError::Outro(format!("não criei {}: {e}", pai.display())))?;
            }
            let parcial = destino.with_file_name(format!(
                "{}.part",
                destino.file_name().and_then(|n| n.to_str()).unwrap_or(nome)
            ));
            let base = lido;
            let url = format!("{}/{nome}", self.base);

            let resultado =
                baixar_arquivo(&agente, &url, &parcial, tamanho, cancelar, &mut |feito| {
                    lido = base + feito;
                    progresso(lido.min(total) as usize, total as usize);
                });
            if let Err(e) = resultado {
                let _ = std::fs::remove_file(&parcial);
                return Err(e);
            }
            std::fs::rename(&parcial, &destino)
                .map_err(|e| FalaError::Outro(format!("não consegui guardar {nome}: {e}")))?;
            lido = base + tamanho;
        }

        for (destino, origem) in self.copias {
            if self.completo(pastas, destino, self.tamanho_de(origem)) {
                continue;
            }
            duplicar(
                &self.caminho(pastas, origem),
                &self.caminho(pastas, destino),
            )?;
        }
        Ok(())
    }
}

fn duplicar(origem: &Path, destino: &Path) -> Result<(), FalaError> {
    let _ = std::fs::remove_file(destino);
    if std::fs::hard_link(origem, destino).is_ok() {
        return Ok(());
    }
    std::fs::copy(origem, destino)
        .map(|_| ())
        .map_err(|e| FalaError::Outro(format!("não copiei {}: {e}", destino.display())))
}

pub fn caminho(pastas: &Pastas, arquivo: &str) -> PathBuf {
    KOKORO.caminho(pastas, arquivo)
}

pub fn instalado(pastas: &Pastas) -> bool {
    KOKORO.instalado(pastas)
}

pub fn falta_baixar(pastas: &Pastas) -> u64 {
    KOKORO.falta_baixar(pastas)
}

pub fn baixar(
    pastas: &Pastas,
    progresso: Progresso,
    cancelar: &AtomicBool,
) -> Result<(), FalaError> {
    KOKORO.baixar(pastas, progresso, cancelar)
}

fn baixar_arquivo(
    agente: &ureq::Agent,
    url: &str,
    parcial: &Path,
    tamanho: u64,
    cancelar: &AtomicBool,
    avancou: &mut dyn FnMut(u64),
) -> Result<(), FalaError> {
    let nome = url.rsplit('/').next().unwrap_or(url);
    let erro =
        |e: &dyn std::fmt::Display| FalaError::Outro(format!("não consegui baixar {nome}: {e}"));
    let resposta = agente.get(url).call().map_err(|e| erro(&e))?;
    let mut leitor = resposta.into_body().into_reader();
    let mut saida = File::create(parcial).map_err(|e| erro(&e))?;
    let mut bloco = vec![0u8; 256 * 1024];
    let mut feito: u64 = 0;
    loop {
        if cancelar.load(Ordering::Relaxed) {
            return Err(FalaError::Cancelado);
        }
        let n = leitor.read(&mut bloco).map_err(|e| erro(&e))?;
        if n == 0 {
            break;
        }
        saida.write_all(&bloco[..n]).map_err(|e| erro(&e))?;
        feito += n as u64;
        avancou(feito);
    }
    saida.flush().map_err(|e| erro(&e))?;
    if feito != tamanho {
        return Err(erro(&format!(
            "veio com {feito} bytes e eram esperados {tamanho}"
        )));
    }
    Ok(())
}
