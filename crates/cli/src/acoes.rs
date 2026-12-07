use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use anyhow::{bail, Context, Result};
use indicatif::{ProgressBar, ProgressStyle};
use narrar_nucleo::caminhos::{Formato, Motor, Pastas};
use narrar_nucleo::extrair;
use narrar_voz::{FalaError, InfoVoz, Pedido, Resultado};

use crate::perguntas::{definir_saida, ler, Memoria};
use crate::{CANCELAR, OCUPADO};

const FRASE_AMOSTRA: &str = "Esta é uma amostra da voz. O rato roeu a roupa do rei de Roma, \
                             e a rainha, com raiva, resolveu remendar.";

#[derive(Debug, Default, Clone)]
pub struct Opcoes {
    pub voz: Option<String>,
    pub saida: Option<PathBuf>,
    pub formato: Option<Formato>,
    pub motor: Option<Motor>,
    pub ritmo: Option<String>,
    pub guardar_texto: bool,
}

pub fn mmss(segundos: f32) -> String {
    let s = segundos as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn extensao(f: Formato) -> &'static str {
    match f {
        Formato::Mp3 => "mp3",
        Formato::Wav => "wav",
    }
}

pub fn vozes_do_motor(pastas: &Pastas, motor: Motor) -> Vec<InfoVoz> {
    narrar_voz::vozes(pastas)
        .into_iter()
        .filter(|v| v.motor == motor)
        .collect()
}

fn nome_do_arquivo(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn estilo(modelo: &str) -> ProgressStyle {
    ProgressStyle::with_template(modelo)
        .expect("modelo de barra fixo")
        .progress_chars("##.")
}

/// Roda `trabalho` com uma barra de progresso no terminal. Sem terminal a barra
/// não aparece, então a saída redirecionada não vira uma linha gigante.
fn com_barra<T>(modelo: &str, trabalho: impl FnOnce(&(dyn Fn(usize, usize) + Sync)) -> T) -> T {
    let barra = ProgressBar::new(0).with_style(estilo(modelo));
    if !std::io::stderr().is_terminal() {
        barra.set_draw_target(indicatif::ProgressDrawTarget::hidden());
    }
    OCUPADO.store(true, Ordering::SeqCst);
    let r = trabalho(&|feito, total| {
        barra.set_length(total as u64);
        barra.set_position(feito as u64);
    });
    OCUPADO.store(false, Ordering::SeqCst);
    barra.finish_and_clear();
    r
}

fn voz_padrao(cfg: &narrar_nucleo::caminhos::Config, motor: Motor) -> String {
    match motor {
        Motor::Piper => cfg.voz.clone(),
        Motor::Ia => cfg.voz_ia.clone(),
        Motor::Qwen3 => cfg.voz_qwen3.clone(),
    }
}

/// As vozes de IA precisam de um modelo grande que não vem no pacote. Devolve se
/// pode seguir; pergunta antes de gastar a banda de quem chamou.
pub fn garantir_modelo(pastas: &Pastas, motor: Motor, perguntar: bool) -> bool {
    let (nome, instalado, falta) = match motor {
        Motor::Piper => return true,
        Motor::Ia => (
            "a voz de IA",
            narrar_voz::ia_instalada(pastas),
            narrar_voz::ia_falta_baixar(pastas),
        ),
        Motor::Qwen3 => (
            "a voz expressiva",
            narrar_voz::qwen3_instalada(pastas),
            narrar_voz::qwen3_falta_baixar(pastas),
        ),
    };
    if instalado {
        return true;
    }

    let mb = falta as f64 / 1e6;
    println!("\n{nome} precisa baixar o modelo ({mb:.0} MB), uma única vez.");
    if perguntar {
        let resposta = ler("baixar agora? s/n: ").unwrap_or_default();
        if !resposta.trim().eq_ignore_ascii_case("s") {
            println!("  cancelado: {nome} não vai funcionar sem ele");
            return false;
        }
    }

    let r = com_barra("  [{bar:34}] {bytes}/{total_bytes}", |progresso| {
        if motor == Motor::Qwen3 {
            narrar_voz::baixar_qwen3(pastas, progresso, &CANCELAR)
        } else {
            narrar_voz::baixar_ia(pastas, progresso, &CANCELAR)
        }
    });
    match r {
        Ok(()) => {
            println!("  modelo pronto");
            true
        }
        Err(e) => {
            println!("  falhou: {e}");
            false
        }
    }
}

/// Extrai o texto e grava em `texto/`, sem gerar áudio. `None` quando a pessoa cancela.
pub fn converter(
    pastas: &Pastas,
    origem: &Path,
    saida: Option<PathBuf>,
    memoria: &mut Memoria,
) -> Result<Option<PathBuf>> {
    let stem = origem.file_stem().unwrap_or_default().to_string_lossy();
    let sugerido = saida
        .clone()
        .unwrap_or_else(|| pastas.texto.join(format!("{stem}.md")));
    let Some(destino) = definir_saida(pastas, &sugerido, saida.is_none(), memoria) else {
        println!("  cancelado");
        return Ok(None);
    };

    let texto = extrair::de_arquivo(origem, true)?;
    if let Some(pai) = destino.parent() {
        std::fs::create_dir_all(pai)?;
    }
    std::fs::write(&destino, format!("{texto}\n"))
        .with_context(|| format!("não consegui gravar {}", destino.display()))?;
    println!(
        "  texto  {}  ({})",
        pastas.curto(&destino),
        extrair::resumo(&texto)
    );
    Ok(Some(destino))
}

fn pronuncia_da_config(pastas: &Pastas, aplicar: bool) -> Vec<(String, String)> {
    if aplicar {
        pastas.pronuncia()
    } else {
        Vec::new()
    }
}

/// Extrai, guarda o texto se pedido e gera o áudio. `None` quando a pessoa cancela.
pub fn narrar(
    pastas: &Pastas,
    origem: &Path,
    o: &Opcoes,
    memoria: &mut Memoria,
) -> Result<Option<Resultado>> {
    let cfg = pastas.config();
    let motor = o.motor.unwrap_or(cfg.engine);
    let voz = o.voz.clone().unwrap_or_else(|| voz_padrao(&cfg, motor));
    let ritmo = o.ritmo.clone().unwrap_or_else(|| cfg.ritmo.clone());
    let formato = o.formato.unwrap_or(cfg.formato);

    if !garantir_modelo(pastas, motor, true) {
        bail!("modelo da voz não disponível");
    }

    println!("\n{}", nome_do_arquivo(origem));

    let stem = origem.file_stem().unwrap_or_default().to_string_lossy();
    let sugerido = o
        .saida
        .clone()
        .unwrap_or_else(|| pastas.saida.join(format!("{stem}.{}", extensao(formato))));
    let Some(destino) = definir_saida(pastas, &sugerido, o.saida.is_none(), memoria) else {
        println!("  cancelado");
        return Ok(None);
    };

    let texto = extrair::de_arquivo(origem, true)?;
    println!("  lido   {}", extrair::resumo(&texto));

    if o.guardar_texto {
        let sugerido_txt = pastas.texto.join(format!("{stem}.md"));
        let Some(destino_txt) = definir_saida(pastas, &sugerido_txt, false, memoria) else {
            println!("  cancelado");
            return Ok(None);
        };
        if let Some(pai) = destino_txt.parent() {
            std::fs::create_dir_all(pai)?;
        }
        std::fs::write(&destino_txt, format!("{texto}\n"))?;
        println!("  texto  {}", pastas.curto(&destino_txt));
    }

    match motor {
        Motor::Ia => println!("  falando com voz de IA '{voz}', ritmo {ritmo}…"),
        Motor::Qwen3 => println!(
            "  falando com voz expressiva '{voz}', ritmo {ritmo} ({})…",
            narrar_voz::qwen3_acelerador()
        ),
        Motor::Piper => println!("  falando com voz '{voz}'…"),
    }

    let pedido = Pedido {
        texto,
        destino,
        motor,
        voz,
        ritmo,
        formato,
        qualidade_mp3: cfg.qualidade_mp3,
        pronuncia: pronuncia_da_config(pastas, cfg.aplicar_pronuncia),
    };
    let r = sintetizar(pastas, &pedido)?;

    let mut extra = String::new();
    if r.trocas_de_pronuncia > 0 {
        extra += &format!(", {} trocas de pronúncia", r.trocas_de_pronuncia);
    }
    if r.emendas_de_pontuacao > 0 {
        extra += &format!(", {} pontuações desemendadas", r.emendas_de_pontuacao);
    }
    if r.virou_wav {
        println!("  aviso  sem ffmpeg nesta máquina: gravei WAV em vez de MP3");
    }
    println!(
        "  áudio  {}  ({}, {} KB{extra})",
        pastas.curto(&r.arquivo),
        mmss(r.segundos),
        r.kb
    );
    Ok(Some(r))
}

pub fn sintetizar(pastas: &Pastas, pedido: &Pedido) -> Result<Resultado, FalaError> {
    com_barra("  fatia  [{bar:34}] {pos}/{len}", |progresso| {
        narrar_voz::sintetizar(pastas, pedido, progresso, &CANCELAR)
    })
}

/// Gera uma amostra curta de cada voz do piper, para escolher.
pub fn amostras(pastas: &Pastas, voz_unica: Option<&str>) -> Result<()> {
    let pasta = pastas.saida.join("amostras");
    std::fs::create_dir_all(&pasta)?;
    let vozes: Vec<String> = match voz_unica {
        Some(v) => vec![v.to_string()],
        None => vozes_do_motor(pastas, Motor::Piper)
            .into_iter()
            .map(|v| v.id)
            .collect(),
    };
    println!(
        "\ngerando amostra de {} voz(es) em {}/",
        vozes.len(),
        pastas.curto(&pasta)
    );

    let cfg = pastas.config();
    let formato = if narrar_voz::tem_ffmpeg() {
        Formato::Mp3
    } else {
        Formato::Wav
    };
    for v in vozes {
        let pedido = Pedido {
            texto: FRASE_AMOSTRA.to_string(),
            destino: pasta.join(format!("voz-{v}.{}", extensao(formato))),
            motor: Motor::Piper,
            voz: v.clone(),
            ritmo: cfg.ritmo.clone(),
            formato,
            qualidade_mp3: cfg.qualidade_mp3,
            pronuncia: Vec::new(),
        };
        let r = sintetizar(pastas, &pedido)?;
        println!("  {v:<8} {}  {} KB", mmss(r.segundos), r.kb);
    }
    Ok(())
}

/// Texto vindo da entrada padrão (pipe).
pub fn narrar_texto(pastas: &Pastas, texto: &str, o: &Opcoes) -> Result<()> {
    let cfg = pastas.config();
    let motor = o.motor.unwrap_or(cfg.engine);
    if !garantir_modelo(pastas, motor, false) {
        bail!("não consegui preparar o modelo da voz");
    }
    let formato = o.formato.unwrap_or(cfg.formato);
    let voz = o.voz.clone().unwrap_or_else(|| voz_padrao(&cfg, motor));
    let destino = o
        .saida
        .clone()
        .unwrap_or_else(|| pastas.saida.join(format!("narracao.{}", extensao(formato))));
    let pedido = Pedido {
        texto: extrair::de_texto(texto, true),
        destino,
        motor,
        voz: voz.clone(),
        ritmo: o.ritmo.clone().unwrap_or_else(|| cfg.ritmo.clone()),
        formato,
        qualidade_mp3: cfg.qualidade_mp3,
        pronuncia: pronuncia_da_config(pastas, cfg.aplicar_pronuncia),
    };
    let r = sintetizar(pastas, &pedido)?;
    println!(
        "{}  ({}, {} KB, voz {voz})",
        r.arquivo.display(),
        mmss(r.segundos),
        r.kb
    );
    Ok(())
}

pub fn listar_vozes(pastas: &Pastas) {
    let cfg = pastas.config();
    let linha = |v: &InfoVoz, padrao: &str| {
        let desc = if v.descricao.is_empty() {
            String::new()
        } else {
            format!("  {}", v.descricao)
        };
        let marca = if v.id == padrao { "  (padrão)" } else { "" };
        println!("{}{desc}{marca}", v.id);
    };

    for v in vozes_do_motor(pastas, Motor::Piper) {
        linha(&v, &cfg.voz);
    }
    let estado = if narrar_voz::ia_instalada(pastas) {
        "baixado".to_string()
    } else {
        format!(
            "baixa {:.0} MB no 1º uso",
            narrar_voz::ia_falta_baixar(pastas) as f64 / 1e6
        )
    };
    println!("\nvoz de IA — kokoro ({estado}), use com --ia:");
    for v in vozes_do_motor(pastas, Motor::Ia) {
        linha(&v, &cfg.voz_ia);
    }
    let estado = if narrar_voz::qwen3_instalada(pastas) {
        "baixado".to_string()
    } else {
        format!(
            "baixa {:.0} MB no 1º uso",
            narrar_voz::qwen3_falta_baixar(pastas) as f64 / 1e6
        )
    };
    println!(
        "\nvoz expressiva — qwen3 ({estado}, {}), use com --qwen3:",
        narrar_voz::qwen3_acelerador()
    );
    for v in vozes_do_motor(pastas, Motor::Qwen3) {
        linha(&v, &cfg.voz_qwen3);
    }
    println!(
        "\nritmos das vozes de IA: {}  (padrão {})",
        narrar_nucleo::prosodia::NOMES_RITMOS.join(", "),
        cfg.ritmo
    );
}

/// Executa o `narrar-ui` que fica ao lado deste executável.
pub fn abrir_ui() -> Result<i32> {
    let exe = std::env::current_exe().context("não sei onde este executável está")?;
    let nome = if cfg!(windows) {
        "narrar-ui.exe"
    } else {
        "narrar-ui"
    };
    let ui = exe.parent().unwrap_or(Path::new(".")).join(nome);
    if !ui.exists() {
        bail!("não achei {nome} ao lado do narrar ({})", ui.display());
    }
    let status = std::process::Command::new(&ui)
        .status()
        .with_context(|| format!("não consegui abrir {}", ui.display()))?;
    Ok(status.code().unwrap_or(1))
}
