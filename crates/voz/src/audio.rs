//! Gravar WAV, converter para mp3 com o ffmpeg e tocar.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::FalaError;

pub fn procurar_no_path(programa: &str) -> Option<PathBuf> {
    let caminhos = std::env::var_os("PATH")?;
    let sufixos: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ""]
    } else {
        &[""]
    };
    std::env::split_paths(&caminhos).find_map(|pasta| {
        sufixos
            .iter()
            .map(|s| pasta.join(format!("{programa}{s}")))
            .find(|p| p.is_file())
    })
}

pub fn tem_ffmpeg() -> bool {
    procurar_no_path("ffmpeg").is_some()
}

/// Satura em vez de estourar: a soma das fatias pode passar de 1 na junção e o
/// inteiro daria a volta, virando estalo.
pub fn gravar_wav(amostras: &[f32], taxa: u32, destino: &Path) -> Result<(), FalaError> {
    let especificacao = hound::WavSpec {
        channels: 1,
        sample_rate: taxa,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let erro = |e: hound::Error| FalaError::Outro(format!("não gravei {}: {e}", destino.display()));
    let mut escritor = hound::WavWriter::create(destino, especificacao).map_err(erro)?;
    for a in amostras {
        escritor
            .write_sample((a.clamp(-1.0, 1.0) * 32767.0) as i16)
            .map_err(erro)?;
    }
    escritor.finalize().map_err(erro)
}

pub fn para_mp3(wav: &Path, destino: &Path, qualidade: u8) -> Result<(), FalaError> {
    let saida = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-i"])
        .arg(wav)
        .args(["-codec:a", "libmp3lame", "-q:a"])
        .arg(qualidade.to_string())
        .arg(destino)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| FalaError::Outro(format!("não consegui rodar o ffmpeg: {e}")))?;
    if !saida.status.success() {
        let erro = String::from_utf8_lossy(&saida.stderr);
        let _ = std::fs::remove_file(destino);
        return Err(FalaError::Outro(format!(
            "ffmpeg falhou: {}",
            erro.trim().chars().take(300).collect::<String>()
        )));
    }
    Ok(())
}

fn soltar(mut comando: Command) -> bool {
    comando
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        comando.creation_flags(0x0800_0000);
    }
    match comando.spawn() {
        Ok(mut filho) => {
            std::thread::spawn(move || {
                let _ = filho.wait();
            });
            true
        }
        Err(_) => false,
    }
}

pub fn tocar(arquivo: &Path) -> bool {
    if !arquivo.exists() {
        return false;
    }
    if procurar_no_path("ffplay").is_some() {
        let mut c = Command::new("ffplay");
        c.args(["-nodisp", "-autoexit", "-loglevel", "quiet"])
            .arg(arquivo);
        if soltar(c) {
            return true;
        }
    }
    let mut c;
    if cfg!(target_os = "macos") {
        c = Command::new("afplay");
        c.arg(arquivo);
    } else if cfg!(windows) {
        c = Command::new("cmd");
        c.args(["/C", "start", ""]).arg(arquivo);
    } else {
        c = Command::new("xdg-open");
        c.arg(arquivo);
    }
    soltar(c)
}
