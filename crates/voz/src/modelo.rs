//! O modelo da voz de IA (Kokoro) mora em `vozes/kokoro/` e é baixado na
//! primeira vez que alguém o usa.

use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use narrar_nucleo::caminhos::Pastas;

use crate::{FalaError, Progresso};

const BASE: &str = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0";

/// Versão fixa: modelo novo pode mudar o vocabulário. O tamanho exato serve à
/// barra de progresso e a reconhecer um arquivo inteiro.
pub const ARQUIVOS: [(&str, u64); 2] = [
    ("kokoro-v1.0.onnx", 325_532_387),
    ("voices-v1.0.bin", 28_214_398),
];

pub fn pasta(pastas: &Pastas) -> PathBuf {
    pastas.vozes.join("kokoro")
}

pub fn caminho(pastas: &Pastas, arquivo: &str) -> PathBuf {
    pasta(pastas).join(arquivo)
}

fn completo(pastas: &Pastas, arquivo: &str, tamanho: u64) -> bool {
    std::fs::metadata(caminho(pastas, arquivo)).is_ok_and(|m| m.len() == tamanho)
}

pub fn instalado(pastas: &Pastas) -> bool {
    ARQUIVOS.iter().all(|(n, t)| completo(pastas, n, *t))
}

pub fn falta_baixar(pastas: &Pastas) -> u64 {
    ARQUIVOS
        .iter()
        .filter(|(n, t)| !completo(pastas, n, *t))
        .map(|(_, t)| *t)
        .sum()
}

pub fn baixar(
    pastas: &Pastas,
    progresso: Progresso,
    cancelar: &AtomicBool,
) -> Result<(), FalaError> {
    let pasta = pasta(pastas);
    std::fs::create_dir_all(&pasta)
        .map_err(|e| FalaError::Outro(format!("não criei {}: {e}", pasta.display())))?;

    let total: u64 = ARQUIVOS.iter().map(|(_, t)| t).sum();
    let mut lido: u64 = 0;
    let agente: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(30)))
        .timeout_recv_response(Some(std::time::Duration::from_secs(60)))
        .user_agent("narrar")
        .build()
        .into();

    for (nome, tamanho) in ARQUIVOS {
        if completo(pastas, nome, tamanho) {
            lido += tamanho;
            progresso(lido as usize, total as usize);
            continue;
        }
        let destino = caminho(pastas, nome);
        let parcial = destino.with_file_name(format!("{nome}.part"));
        let base = lido;

        let resultado = baixar_arquivo(&agente, nome, &parcial, tamanho, cancelar, &mut |feito| {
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
    Ok(())
}

fn baixar_arquivo(
    agente: &ureq::Agent,
    nome: &str,
    parcial: &std::path::Path,
    tamanho: u64,
    cancelar: &AtomicBool,
    avancou: &mut dyn FnMut(u64),
) -> Result<(), FalaError> {
    let erro =
        |e: &dyn std::fmt::Display| FalaError::Outro(format!("não consegui baixar {nome}: {e}"));
    let resposta = agente
        .get(format!("{BASE}/{nome}"))
        .call()
        .map_err(|e| erro(&e))?;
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
