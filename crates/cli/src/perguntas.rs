use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

use narrar_nucleo::caminhos::{com_indice, Pastas};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Politica {
    Sobrescrever,
    Indice,
    Cancelar,
}

/// A escolha de sobrescrever, indexar ou cancelar vale para a rodada inteira
/// quando a pessoa responde em maiúscula: um `--tudo` de oito capítulos não
/// pode virar dezesseis perguntas.
#[derive(Debug, Default)]
pub struct Memoria {
    pub politica: Option<Politica>,
}

impl Memoria {
    pub fn cancelou_tudo(&self) -> bool {
        self.politica == Some(Politica::Cancelar)
    }
}

pub fn tem_terminal() -> bool {
    std::io::stdin().is_terminal()
}

/// Uma linha da entrada padrão, sem a quebra no fim. `None` no fim da entrada.
pub fn ler(pergunta: &str) -> Option<String> {
    print!("{pergunta}");
    let _ = std::io::stdout().flush();
    let mut linha = String::new();
    match std::io::stdin().read_line(&mut linha) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(linha.trim_end_matches(['\n', '\r']).to_string()),
    }
}

fn expandir_til(texto: &str) -> PathBuf {
    let casa = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    match (texto.strip_prefix('~'), casa) {
        (Some(""), Some(c)) => PathBuf::from(c),
        (Some(resto), Some(c)) if resto.starts_with(['/', '\\']) => {
            PathBuf::from(c).join(resto.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(texto),
    }
}

/// Enter aceita o sugerido. `None` se a pessoa desistir.
fn perguntar_onde_salvar(pastas: &Pastas, sugerido: &Path) -> Option<PathBuf> {
    println!("\nonde salvar? (enter = {})", pastas.curto(sugerido));
    let Some(resposta) = ler("  caminho, ou 'c' para cancelar: ") else {
        return Some(sugerido.to_path_buf());
    };
    let resposta = resposta.trim();
    if resposta.eq_ignore_ascii_case("c") {
        return None;
    }
    if resposta.is_empty() {
        return Some(sugerido.to_path_buf());
    }

    let escolhido = expandir_til(resposta);
    let nome = sugerido.file_name().unwrap_or_default();
    if escolhido.is_dir() || resposta.ends_with(['/', '\\']) {
        return Some(escolhido.join(nome));
    }
    if escolhido.extension().is_none() {
        if let Some(ext) = sugerido.extension() {
            return Some(escolhido.with_extension(ext));
        }
    }
    Some(escolhido)
}

/// Se o arquivo já existe, pergunta o que fazer. `None` quando a pessoa cancela.
fn resolver_colisao(pastas: &Pastas, destino: &Path, memoria: &mut Memoria) -> Option<PathBuf> {
    if !destino.exists() {
        return Some(destino.to_path_buf());
    }

    let politica = match memoria.politica {
        Some(p) => p,
        None => {
            println!("\n  já existe: {}", pastas.curto(destino));
            println!(
                "  s = sobrescrever   i = índice ({})   c = cancelar",
                com_indice(destino)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
            );
            println!("  maiúscula (S/I/C) vale para todos os próximos");
            let resposta = ler("  o que faço? ").unwrap_or_else(|| "i".into());
            let resposta = resposta.trim();
            let politica = match resposta.to_lowercase().as_str() {
                "s" => Politica::Sobrescrever,
                "c" => Politica::Cancelar,
                _ => Politica::Indice,
            };
            if matches!(resposta, "S" | "I" | "C") {
                memoria.politica = Some(politica);
            }
            politica
        }
    };

    match politica {
        Politica::Cancelar => None,
        Politica::Sobrescrever => Some(destino.to_path_buf()),
        Politica::Indice => Some(com_indice(destino)),
    }
}

/// Onde gravar, já resolvida a colisão. `None` quando a pessoa cancela.
///
/// Sem terminal (pipe, redirecionamento) não há quem responda: o nome ganha
/// índice em vez de sobrescrever, que é a saída que não perde arquivo.
pub fn definir_saida(
    pastas: &Pastas,
    sugerido: &Path,
    perguntar_caminho: bool,
    memoria: &mut Memoria,
) -> Option<PathBuf> {
    if !tem_terminal() {
        if sugerido.exists() {
            let novo = com_indice(sugerido);
            println!(
                "  aviso  {} já existe; gravando {}",
                sugerido.file_name().unwrap_or_default().to_string_lossy(),
                novo.file_name().unwrap_or_default().to_string_lossy()
            );
            return Some(novo);
        }
        return Some(sugerido.to_path_buf());
    }

    let sugerido = if perguntar_caminho {
        perguntar_onde_salvar(pastas, sugerido)?
    } else {
        sugerido.to_path_buf()
    };
    resolver_colisao(pastas, &sugerido, memoria)
}
