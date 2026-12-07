//! `narrar`: PDF, Markdown e texto em áudio, com voz pt-BR offline.
//! Sem argumento nenhum abre o menu; com argumento roda direto.

mod acoes;
mod menu;
mod perguntas;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{bail, Result};
use clap::builder::PossibleValuesParser;
use clap::{ArgAction, Parser, ValueEnum};
use narrar_nucleo::caminhos::{Formato, Motor, Pastas};
use narrar_nucleo::extrair;
use narrar_nucleo::prosodia::NOMES_RITMOS;

use acoes::Opcoes;
use perguntas::{tem_terminal, Memoria};

/// Pedido de cancelamento (Ctrl-C), lido pela síntese.
pub static CANCELAR: AtomicBool = AtomicBool::new(false);
/// Há síntese ou download em andamento: o Ctrl-C pede para parar em vez de sair.
pub static OCUPADO: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, ValueEnum)]
enum FormatoArg {
    Mp3,
    Wav,
}

impl From<FormatoArg> for Formato {
    fn from(f: FormatoArg) -> Self {
        match f {
            FormatoArg::Mp3 => Formato::Mp3,
            FormatoArg::Wav => Formato::Wav,
        }
    }
}

#[derive(Parser, Debug)]
#[command(
    name = "narrar",
    about = "PDF, Markdown e texto em áudio, com voz pt-BR offline.",
    after_help = "Sem argumento nenhum, abre o menu.",
    override_usage = "narrar [OPÇÕES] [ARQUIVO]",
    help_template = "{about}\n\nUso: {usage}\n\n{all-args}{after-help}",
    disable_help_flag = true,
    disable_version_flag = true
)]
struct Args {
    /// arquivo a narrar (procura em entrada/ se o nome for solto)
    #[arg(value_name = "ARQUIVO", help_heading = "Argumentos")]
    arquivo: Option<String>,

    /// caminho do arquivo de saída
    #[arg(
        short = 'o',
        long = "saida",
        value_name = "CAMINHO",
        help_heading = "Opções"
    )]
    saida: Option<PathBuf>,

    /// voz a usar; veja --vozes
    #[arg(short = 'v', long = "voz", value_name = "VOZ", help_heading = "Opções")]
    voz: Option<String>,

    /// narrar com a voz de IA (kokoro) em vez do piper
    #[arg(long, conflicts_with = "piper", help_heading = "Opções")]
    ia: bool,

    /// narrar com o piper, ignorando a config
    #[arg(long, help_heading = "Opções")]
    piper: bool,

    /// narrar com a voz expressiva (Qwen3-TTS), mais lenta
    #[arg(long, conflicts_with_all = ["ia", "piper"], help_heading = "Opções")]
    qwen3: bool,

    /// ritmo das vozes de IA: ok corrido, pausado, calmo
    #[arg(
        long,
        value_name = "RITMO",
        value_parser = PossibleValuesParser::new(NOMES_RITMOS),
        help_heading = "Opções"
    )]
    ritmo: Option<String>,

    /// formato do áudio
    #[arg(short = 'f', long = "formato", value_enum, help_heading = "Opções")]
    formato: Option<FormatoArg>,

    /// só converter para texto/, sem gerar áudio
    #[arg(long, help_heading = "Opções")]
    md: bool,

    /// processar tudo o que está em entrada/
    #[arg(long, help_heading = "Opções")]
    tudo: bool,

    /// listar as vozes instaladas
    #[arg(long, help_heading = "Opções")]
    vozes: bool,

    /// gerar amostra de cada voz
    #[arg(long, help_heading = "Opções")]
    amostras: bool,

    /// abrir a interface gráfica
    #[arg(long, visible_alias = "janela", help_heading = "Opções")]
    ui: bool,

    /// mostrar a versão
    #[arg(short = 'V', long = "versao", help_heading = "Opções")]
    versao: bool,

    /// mostrar esta ajuda
    #[arg(short = 'h', long = "help", action = ArgAction::Help, help_heading = "Opções")]
    ajuda: Option<bool>,
}

impl Args {
    fn motor(&self) -> Option<Motor> {
        match (self.ia, self.piper, self.qwen3) {
            (true, _, _) => Some(Motor::Ia),
            (_, true, _) => Some(Motor::Piper),
            (_, _, true) => Some(Motor::Qwen3),
            _ => None,
        }
    }

    fn opcoes(&self) -> Opcoes {
        Opcoes {
            voz: self.voz.clone(),
            saida: self.saida.clone(),
            formato: self.formato.map(Into::into),
            motor: self.motor(),
            ritmo: self.ritmo.clone(),
            guardar_texto: true,
        }
    }
}

/// Resolve o arquivo: caminho direto, ou nome solto dentro de `entrada/`.
fn achar(pastas: &Pastas, nome: &str) -> Result<PathBuf> {
    let direto = Path::new(nome);
    if direto.is_file() {
        return Ok(direto.to_path_buf());
    }
    let na_entrada = pastas.entrada.join(nome);
    if na_entrada.is_file() {
        return Ok(na_entrada);
    }

    let procurado = nome.to_lowercase();
    let mut achados: Vec<PathBuf> = pastas
        .listar_entrada()
        .into_iter()
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().to_lowercase().contains(&procurado))
        })
        .collect();
    match achados.len() {
        1 => Ok(achados.remove(0)),
        0 => bail!(
            "não achei '{nome}' — nem como caminho, nem em {}/",
            pastas.entrada.display()
        ),
        _ => bail!(
            "mais de um arquivo casa com esse nome:\n  {}",
            achados
                .iter()
                .map(|a| a
                    .strip_prefix(&pastas.entrada)
                    .unwrap_or(a)
                    .display()
                    .to_string())
                .collect::<Vec<_>>()
                .join("\n  ")
        ),
    }
}

fn processar_tudo(pastas: &Pastas, a: &Args) -> Result<i32> {
    let arquivos = pastas.listar_entrada();
    if arquivos.is_empty() {
        bail!("nada em {}/", pastas.entrada.display());
    }
    let (mut erros, mut pulados) = (0, 0);
    let mut memoria = Memoria::default();
    let opcoes = Opcoes {
        saida: None,
        ..a.opcoes()
    };

    for arq in &arquivos {
        let nome = arq.file_name().unwrap_or_default().to_string_lossy();
        let resultado = if a.md {
            acoes::converter(pastas, arq, None, &mut memoria).map(|r| r.is_some())
        } else {
            acoes::narrar(pastas, arq, &opcoes, &mut memoria).map(|r| r.is_some())
        };
        match resultado {
            Ok(true) => {}
            Ok(false) => {
                pulados += 1;
                if memoria.cancelou_tudo() {
                    break;
                }
            }
            Err(e) => {
                println!("  erro em {nome}: {e}");
                erros += 1;
            }
        }
        if CANCELAR.load(Ordering::SeqCst) {
            break;
        }
    }

    let feitos = arquivos.len() - erros - pulados;
    let mut recado = format!("\n{feitos}/{} concluído(s)", arquivos.len());
    if pulados > 0 {
        recado += &format!(", {pulados} cancelado(s)");
    }
    println!("{recado}");
    Ok(i32::from(erros > 0))
}

fn executar(a: Args, pastas: &Pastas) -> Result<i32> {
    if a.versao {
        println!("narrar v{}", env!("CARGO_PKG_VERSION"));
        return Ok(0);
    }
    if a.ui {
        return acoes::abrir_ui();
    }
    if a.vozes {
        acoes::listar_vozes(pastas);
        return Ok(0);
    }
    if a.amostras {
        acoes::amostras(pastas, a.voz.as_deref())?;
        return Ok(0);
    }
    if a.tudo {
        return processar_tudo(pastas, &a);
    }

    if let Some(nome) = &a.arquivo {
        let arq = achar(pastas, nome)?;
        let mut memoria = Memoria::default();
        if a.md {
            acoes::converter(pastas, &arq, a.saida.clone(), &mut memoria)?;
        } else {
            acoes::narrar(pastas, &arq, &a.opcoes(), &mut memoria)?;
        }
        return Ok(0);
    }

    if !tem_terminal() {
        let mut texto = String::new();
        std::io::stdin().read_to_string(&mut texto)?;
        if extrair::de_texto(&texto, true).is_empty() {
            bail!("nada na entrada padrão");
        }
        acoes::narrar_texto(pastas, &texto, &a.opcoes())?;
        return Ok(0);
    }

    Ok(menu::rodar(pastas))
}

fn main() -> ExitCode {
    let args = Args::parse();

    let _ = ctrlc::set_handler(|| {
        let ja_pediu = CANCELAR.swap(true, Ordering::SeqCst);
        if ja_pediu || !OCUPADO.load(Ordering::SeqCst) {
            eprintln!("\ncancelado");
            std::process::exit(130);
        }
    });

    let pastas = Pastas::descobrir();
    if let Err(e) = pastas.garantir() {
        eprintln!(
            "erro: não consegui criar as pastas em {}: {e}",
            pastas.raiz.display()
        );
        return ExitCode::FAILURE;
    }

    match executar(args, &pastas) {
        Ok(_) if CANCELAR.load(Ordering::SeqCst) => {
            eprintln!("\ncancelado");
            ExitCode::from(130)
        }
        Ok(codigo) => ExitCode::from(codigo.clamp(0, 255) as u8),
        Err(_) if CANCELAR.load(Ordering::SeqCst) => {
            eprintln!("\ncancelado");
            ExitCode::from(130)
        }
        Err(e) => {
            eprintln!("erro: {e:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pastas_com(arquivos: &[&str]) -> (tempfile::TempDir, Pastas) {
        let dir = tempfile::tempdir().unwrap();
        let p = Pastas::em(dir.path());
        for a in arquivos {
            let caminho = p.entrada.join(a);
            std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
            std::fs::write(caminho, "x").unwrap();
        }
        (dir, p)
    }

    #[test]
    fn achar_por_nome_parcial_em_subpasta() {
        let (_d, p) = pastas_com(&["livro/Capitulo Um.md", "livro/Capitulo Dois.md", "nota.txt"]);
        assert_eq!(achar(&p, "nota.txt").unwrap(), p.entrada.join("nota.txt"));
        assert_eq!(
            achar(&p, "um").unwrap(),
            p.entrada.join("livro/Capitulo Um.md")
        );
        let ambiguo = achar(&p, "capitulo").unwrap_err().to_string();
        assert!(ambiguo.contains("mais de um arquivo") && ambiguo.contains("Capitulo Dois.md"));
        assert!(achar(&p, "inexistente")
            .unwrap_err()
            .to_string()
            .contains("não achei"));
    }

    #[test]
    fn flags_do_script_python() {
        let a = Args::try_parse_from([
            "narrar", "cap.pdf", "--ia", "--ritmo", "calmo", "-v", "alex", "-f", "wav", "-o",
            "x.wav",
        ])
        .unwrap();
        assert_eq!(a.arquivo.as_deref(), Some("cap.pdf"));
        assert_eq!(a.motor(), Some(Motor::Ia));
        assert_eq!(a.ritmo.as_deref(), Some("calmo"));
        assert_eq!(a.opcoes().formato, Some(Formato::Wav));
        assert!(Args::try_parse_from(["narrar", "--ia", "--piper"]).is_err());
        assert!(Args::try_parse_from(["narrar", "--qwen3", "--ia"]).is_err());
        assert!(Args::try_parse_from(["narrar", "--qwen3", "--piper"]).is_err());
        let q = Args::try_parse_from(["narrar", "--qwen3", "-v", "clara"]).unwrap();
        assert_eq!(q.motor(), Some(Motor::Qwen3));
        assert_eq!(q.opcoes().voz.as_deref(), Some("clara"));
        assert!(Args::try_parse_from(["narrar", "--ritmo", "rapido"]).is_err());
        assert!(Args::try_parse_from(["narrar", "--janela"]).unwrap().ui);
        assert_eq!(Args::try_parse_from(["narrar"]).unwrap().motor(), None);
    }
}
