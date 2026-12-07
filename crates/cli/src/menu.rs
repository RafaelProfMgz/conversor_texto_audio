use std::path::PathBuf;
use std::sync::atomic::Ordering;

use narrar_nucleo::caminhos::{Motor, Pastas};
use narrar_nucleo::prosodia::NOMES_RITMOS;

use crate::acoes::{self, vozes_do_motor, Opcoes};
use crate::perguntas::{ler, Memoria};
use crate::CANCELAR;

fn escolher_arquivo(pastas: &Pastas) -> Option<PathBuf> {
    let arquivos = pastas.listar_entrada();
    if arquivos.is_empty() {
        println!(
            "\nnada em {}/ — copie um .pdf, .md ou .txt para lá primeiro.",
            pastas.curto(&pastas.entrada)
        );
        return None;
    }
    println!();
    for (i, a) in arquivos.iter().enumerate() {
        let kb = std::fs::metadata(a).map(|m| m.len() / 1024).unwrap_or(0);
        let rotulo = a.strip_prefix(&pastas.entrada).unwrap_or(a);
        println!("  {}  {}  ({kb} KB)", i + 1, rotulo.display());
    }
    let escolha = ler("\nnúmero do arquivo (enter para voltar): ")?;
    let n: usize = escolha.trim().parse().ok()?;
    arquivos.get(n.checked_sub(1)?).cloned()
}

fn motor_nome(m: Motor) -> &'static str {
    match m {
        Motor::Piper => "piper",
        Motor::Ia => "ia",
        Motor::Qwen3 => "qwen3",
    }
}

fn voz_do_motor(cfg: &narrar_nucleo::caminhos::Config) -> &str {
    match cfg.engine {
        Motor::Piper => &cfg.voz,
        Motor::Ia => &cfg.voz_ia,
        Motor::Qwen3 => &cfg.voz_qwen3,
    }
}

fn ids(pastas: &Pastas, motor: Motor) -> Vec<String> {
    vozes_do_motor(pastas, motor)
        .into_iter()
        .map(|v| v.id)
        .collect()
}

fn configurar(pastas: &Pastas) {
    let mut cfg = pastas.config();
    let piper = ids(pastas, Motor::Piper);
    println!("\nvoz padrão atual: {}", cfg.voz);
    println!("vozes instaladas: {}", piper.join(", "));
    let resposta = |pergunta: String| ler(&pergunta).unwrap_or_default().trim().to_lowercase();

    let nova = ler("nova voz padrão (enter para manter): ")
        .unwrap_or_default()
        .trim()
        .to_string();
    if !nova.is_empty() {
        if piper.contains(&nova) {
            cfg.voz = nova;
        } else {
            println!("  '{nova}' não está instalada — mantendo {}", cfg.voz);
        }
    }

    let e = resposta(format!(
        "engine: piper, ia ou qwen3 (atual {}, enter para manter): ",
        motor_nome(cfg.engine)
    ));
    match e.as_str() {
        "piper" => cfg.engine = Motor::Piper,
        "ia" => cfg.engine = Motor::Ia,
        "qwen3" => cfg.engine = Motor::Qwen3,
        "" => {}
        outro => println!(
            "  '{outro}' não existe — mantendo {}",
            motor_nome(cfg.engine)
        ),
    }

    let ia = ids(pastas, Motor::Ia);
    let vi = resposta(format!(
        "voz de IA [{}] (atual {}, enter para manter): ",
        ia.join("/"),
        cfg.voz_ia
    ));
    if ia.contains(&vi) {
        cfg.voz_ia = vi;
    } else if !vi.is_empty() {
        println!("  '{vi}' não é voz de IA — mantendo {}", cfg.voz_ia);
    }

    let qwen3 = ids(pastas, Motor::Qwen3);
    let vq = resposta(format!(
        "voz expressiva [{}] (atual {}, enter para manter): ",
        qwen3.join("/"),
        cfg.voz_qwen3
    ));
    if qwen3.contains(&vq) {
        cfg.voz_qwen3 = vq;
    } else if !vq.is_empty() {
        println!("  '{vq}' não é voz expressiva — mantendo {}", cfg.voz_qwen3);
    }

    let ri = resposta(format!(
        "ritmo das vozes de IA [{}] (atual {}, enter para manter): ",
        NOMES_RITMOS.join("/"),
        cfg.ritmo
    ));
    if NOMES_RITMOS.contains(&ri.as_str()) {
        cfg.ritmo = ri;
    } else if !ri.is_empty() {
        println!("  '{ri}' não existe — mantendo {}", cfg.ritmo);
    }

    let q = resposta(format!(
        "qualidade do mp3, 0 melhor a 9 pior (atual {}, enter para manter): ",
        cfg.qualidade_mp3
    ));
    if let Ok(q) = q.parse::<u8>() {
        if q <= 9 {
            cfg.qualidade_mp3 = q;
        }
    }

    let sn = |b: bool| if b { "s" } else { "n" };
    let p = resposta(format!(
        "aplicar a tabela de pronúncia? s/n (atual {}): ",
        sn(cfg.aplicar_pronuncia)
    ));
    if matches!(p.as_str(), "s" | "n") {
        cfg.aplicar_pronuncia = p == "s";
    }
    let v = resposta(format!(
        "procurar versão nova ao abrir o app? s/n (atual {}): ",
        sn(cfg.verificar_atualizacao)
    ));
    if matches!(v.as_str(), "s" | "n") {
        cfg.verificar_atualizacao = v == "s";
    }

    match pastas.salvar_config(&cfg) {
        Ok(()) => println!(
            "\nsalvo em {}",
            pastas.curto(&pastas.config.join("config.json"))
        ),
        Err(e) => println!("\n  erro ao salvar: {e}"),
    }
}

fn opcoes_do_menu() -> Opcoes {
    Opcoes {
        guardar_texto: true,
        ..Opcoes::default()
    }
}

pub fn rodar(pastas: &Pastas) -> i32 {
    let mut cfg = pastas.config();
    loop {
        if CANCELAR.load(Ordering::SeqCst) {
            return 130;
        }
        let voz = match cfg.engine {
            Motor::Ia => format!("voz de IA: {} ({})", cfg.voz_ia, cfg.ritmo),
            Motor::Qwen3 => format!("voz expressiva: {} ({})", cfg.voz_qwen3, cfg.ritmo),
            Motor::Piper => format!("voz: {}", cfg.voz),
        };
        println!(
            "\nnarrar\n  {voz}  ·  entrada/: {} arquivo(s)\n\n  \
             1  narrar um arquivo\n  \
             2  converter para texto, sem áudio\n  \
             3  narrar a pasta entrada/ inteira\n  \
             4  gerar amostra das vozes\n  \
             5  configurar\n  \
             6  abrir a interface gráfica\n  \
             0  sair",
            pastas.listar_entrada().len()
        );
        let Some(op) = ler("opção: ") else {
            return 0;
        };

        match op.trim() {
            "0" | "q" | "" => return 0,
            "1" => {
                let Some(arq) = escolher_arquivo(pastas) else {
                    continue;
                };
                let vozes = ids(pastas, cfg.engine);
                let v = ler(&format!(
                    "voz [{}] (enter = {}): ",
                    vozes.join("/"),
                    voz_do_motor(&cfg)
                ))
                .unwrap_or_default();
                let v = v.trim().to_string();
                let mut o = opcoes_do_menu();
                o.voz = vozes.contains(&v).then_some(v);
                if let Err(e) = acoes::narrar(pastas, &arq, &o, &mut Memoria::default()) {
                    println!("  erro: {e}");
                }
            }
            "2" => {
                let Some(arq) = escolher_arquivo(pastas) else {
                    continue;
                };
                if let Err(e) = acoes::converter(pastas, &arq, None, &mut Memoria::default()) {
                    println!("  erro: {e}");
                }
            }
            "3" => {
                let arquivos = pastas.listar_entrada();
                if arquivos.is_empty() {
                    println!("\nnada em entrada/");
                    continue;
                }
                println!(
                    "\nvai narrar {} arquivo(s) com a voz '{}'",
                    arquivos.len(),
                    voz_do_motor(&cfg)
                );
                let confirma = ler("confirma? s/n: ").unwrap_or_default();
                if !confirma.trim().eq_ignore_ascii_case("s") {
                    continue;
                }
                let mut memoria = Memoria::default();
                for a in arquivos {
                    match acoes::narrar(pastas, &a, &opcoes_do_menu(), &mut memoria) {
                        Ok(None) if memoria.cancelou_tudo() => break,
                        Ok(_) => {}
                        Err(e) => println!(
                            "  erro em {}: {e}",
                            a.file_name().unwrap_or_default().to_string_lossy()
                        ),
                    }
                    if CANCELAR.load(Ordering::SeqCst) {
                        return 130;
                    }
                }
            }
            "4" => {
                if let Err(e) = acoes::amostras(pastas, None) {
                    println!("  erro: {e}");
                }
            }
            "5" => {
                configurar(pastas);
                cfg = pastas.config();
            }
            "6" => {
                if let Err(e) = acoes::abrir_ui() {
                    println!("  erro: {e}");
                }
                cfg = pastas.config();
            }
            _ => println!("opção inválida"),
        }
    }
}
