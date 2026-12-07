use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use narrar_nucleo::caminhos::{Motor, Pastas};

use crate::{audio, kokoro, modelo, piper, qwen3, FalaError};

const FRASE: &str = "Olá, mundo! Isto é um teste de narração em português do Brasil.";

const TEXTO_LONGO: &str = "Dorian olhou a árvore, os galhos, as raízes: tudo parecia vivo. Nada respondia ao chamado dele, \
e mesmo assim ele continuou parado ali, esperando. Em 2024, ninguém mais lembrava do nome da aldeia. \
A chuva caiu sobre o telhado por três dias seguidos, e a gente da vila rezou para que o rio não subisse. \
Quando o sol voltou, o velho Caetano saiu de casa com a bengala e disse que nunca tinha visto nada igual. \
A menina correu até a ponte, olhou a água turva e voltou sem dizer uma palavra. \
Na manhã seguinte, o mercado abriu como se nada tivesse acontecido, e os vendedores gritavam os preços de sempre.";

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn pasta_espeak() -> PathBuf {
    std::env::temp_dir().join("narrar-voz-teste-espeak")
}

fn nada(_: usize, _: usize) {}

fn ler_wav(arquivo: &Path) -> (u32, usize) {
    let leitor = hound::WavReader::open(arquivo).unwrap();
    (leitor.spec().sample_rate, leitor.len() as usize)
}

fn temporario(nome: &str) -> PathBuf {
    std::env::temp_dir().join(format!("narrar-voz-{}-{nome}", std::process::id()))
}

fn modelo_faber() -> PathBuf {
    raiz().join("vozes/pt_BR-faber-medium.onnx")
}

#[test]
fn piper_gera_wav_na_taxa_da_voz() {
    let t = Instant::now();
    let voz = piper::falar(
        &pasta_espeak(),
        &modelo_faber(),
        FRASE,
        &nada,
        &AtomicBool::new(false),
    )
    .unwrap();
    let gasto = t.elapsed().as_secs_f32();

    assert_eq!(voz.taxa, 22050);
    let segundos = voz.dados.len() as f32 / voz.taxa as f32;
    assert!(
        (2.0..10.0).contains(&segundos),
        "duração estranha: {segundos}s"
    );
    assert!(voz.dados.iter().all(|a| a.abs() <= 1.0));
    assert!(voz.dados.iter().any(|a| a.abs() > 0.1));

    let wav = temporario("piper.wav");
    audio::gravar_wav(&voz.dados, voz.taxa, &wav).unwrap();
    let (taxa, quantas) = ler_wav(&wav);
    std::fs::remove_file(&wav).unwrap();
    assert_eq!(taxa, 22050);
    assert_eq!(quantas, voz.dados.len());
    eprintln!(
        "piper: {segundos:.1}s em {gasto:.2}s ({:.1}x, carregando o modelo)",
        segundos / gasto
    );
}

#[test]
fn piper_respeita_o_cancelamento() {
    let r = piper::falar(
        &pasta_espeak(),
        &modelo_faber(),
        FRASE,
        &nada,
        &AtomicBool::new(true),
    );
    assert!(matches!(r, Err(FalaError::Cancelado)));
}

#[test]
#[ignore = "mede o fator de tempo real do piper; rode com --ignored --nocapture"]
fn piper_fator_de_tempo_real() {
    let nao = AtomicBool::new(false);
    piper::falar(&pasta_espeak(), &modelo_faber(), "Aquecendo.", &nada, &nao).unwrap();
    let t = Instant::now();
    let voz = piper::falar(&pasta_espeak(), &modelo_faber(), TEXTO_LONGO, &nada, &nao).unwrap();
    let gasto = t.elapsed().as_secs_f32();
    let segundos = voz.dados.len() as f32 / voz.taxa as f32;
    eprintln!(
        "piper: {segundos:.1}s de áudio em {gasto:.2}s = {:.1}x tempo real",
        segundos / gasto
    );
}

fn pastas_com_ia() -> Option<Pastas> {
    let pastas = Pastas::em(raiz());
    if modelo::instalado(&pastas) {
        Some(pastas)
    } else {
        eprintln!("modelo do kokoro ausente em vozes/kokoro, teste pulado");
        None
    }
}

fn fatias_de(texto: &str) -> Vec<kokoro::Fatia<'_>> {
    texto
        .split_inclusive(['.', '!', '?'])
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .map(|f| kokoro::Fatia {
            texto: f,
            pausa_depois: 0.4,
        })
        .collect()
}

fn falar_ia(
    pastas: &Pastas,
    voz: &str,
    fatias: &[kokoro::Fatia],
) -> Result<piper::Amostras, FalaError> {
    let entrada = kokoro::Entrada {
        pasta_espeak: &pasta_espeak(),
        modelo: &modelo::caminho(pastas, modelo::ARQUIVOS[0].caminho),
        vozes: &modelo::caminho(pastas, modelo::ARQUIVOS[1].caminho),
        voz,
        velocidade: 1.0,
    };
    kokoro::falar(&entrada, fatias, &nada, &AtomicBool::new(false))
}

#[test]
fn kokoro_gera_wav_a_24khz() {
    let Some(pastas) = pastas_com_ia() else {
        return;
    };
    let fatias = fatias_de(FRASE);
    let t = Instant::now();
    let voz = falar_ia(&pastas, "alex", &fatias).unwrap();
    let gasto = t.elapsed().as_secs_f32();

    assert_eq!(voz.taxa, 24_000);
    let segundos = voz.dados.len() as f32 / voz.taxa as f32;
    assert!(
        (2.0..14.0).contains(&segundos),
        "duração estranha: {segundos}s"
    );
    assert!(voz.dados.iter().any(|a| a.abs() > 0.05));

    let wav = temporario("kokoro.wav");
    audio::gravar_wav(&voz.dados, voz.taxa, &wav).unwrap();
    let (taxa, quantas) = ler_wav(&wav);
    std::fs::remove_file(&wav).unwrap();
    assert_eq!(taxa, 24_000);
    assert_eq!(quantas, voz.dados.len());
    eprintln!(
        "kokoro: {segundos:.1}s em {gasto:.2}s ({:.1}x, carregando o modelo)",
        segundos / gasto
    );
}

#[test]
fn kokoro_conhece_as_tres_vozes() {
    let Some(pastas) = pastas_com_ia() else {
        return;
    };
    let fatias = fatias_de("Bom dia.");
    for (voz, _) in kokoro::VOZES {
        let r = falar_ia(&pastas, voz, &fatias).unwrap();
        assert!(!r.dados.is_empty(), "voz {voz} sem áudio");
    }
    assert!(matches!(
        falar_ia(&pastas, "inexistente", &fatias),
        Err(FalaError::VozAusente(_))
    ));
}

#[test]
#[ignore = "mede o fator de tempo real do kokoro; rode com --ignored --nocapture"]
fn kokoro_fator_de_tempo_real() {
    let Some(pastas) = pastas_com_ia() else {
        return;
    };
    falar_ia(&pastas, "alex", &fatias_de("Aquecendo.")).unwrap();
    let t = Instant::now();
    let voz = falar_ia(&pastas, "alex", &fatias_de(TEXTO_LONGO)).unwrap();
    let gasto = t.elapsed().as_secs_f32();
    let segundos = voz.dados.len() as f32 / voz.taxa as f32;
    eprintln!(
        "kokoro: {segundos:.1}s de áudio em {gasto:.2}s = {:.1}x tempo real",
        segundos / gasto
    );
}

#[test]
fn estilo_do_npz_tem_510_linhas() {
    let Some(pastas) = pastas_com_ia() else {
        return;
    };
    let estilo = kokoro::ler_estilo(
        &modelo::caminho(&pastas, modelo::ARQUIVOS[1].caminho),
        "pm_alex",
    )
    .unwrap();
    assert_eq!(estilo.len(), 510 * 256);
    assert!(estilo.iter().any(|v| *v != 0.0));
}

#[test]
fn tamanhos_do_modelo_ia_batem_com_a_release() {
    let soma: u64 = modelo::ARQUIVOS.iter().map(|a| a.tamanho).sum();
    assert_eq!(soma, 325_532_387 + 28_214_398);
    let vazia = Pastas::em(temporario("sem-modelo"));
    assert!(!modelo::instalado(&vazia));
    assert_eq!(modelo::falta_baixar(&vazia), soma);
}

#[test]
#[ignore = "baixa 353 MB da internet"]
fn baixa_o_modelo_ia() {
    let pasta = temporario("baixar");
    let pastas = Pastas::em(&pasta);
    let ultimo = AtomicUsize::new(0);
    modelo::baixar(
        &pastas,
        &|feito, total| {
            assert!(feito <= total);
            ultimo.store(feito, Ordering::Relaxed);
        },
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(modelo::instalado(&pastas));
    assert_eq!(
        ultimo.load(Ordering::Relaxed) as u64,
        325_532_387 + 28_214_398
    );
    assert!(!modelo::caminho(&pastas, "kokoro-v1.0.onnx.part").exists());
    std::fs::remove_dir_all(&pasta).unwrap();
}

#[test]
#[ignore = "começa a baixar da internet e cancela"]
fn cancelar_o_download_nao_deixa_arquivo_parcial() {
    let pasta = temporario("cancelar");
    let pastas = Pastas::em(&pasta);
    let cancelar = AtomicBool::new(false);
    let r = std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            cancelar.store(true, Ordering::Relaxed);
        });
        modelo::baixar(&pastas, &nada, &cancelar)
    });
    assert!(matches!(r, Err(FalaError::Cancelado)));
    let restos: Vec<_> = std::fs::read_dir(modelo::KOKORO.pasta(&pastas))
        .unwrap()
        .collect();
    assert!(restos.is_empty(), "sobrou {restos:?}");
    std::fs::remove_dir_all(&pasta).unwrap();
}

#[test]
fn aparar_corta_o_silencio_das_pontas() {
    let mut sinal = vec![0.0f32; 12_000];
    sinal.extend((0..12_000).map(|i| (i as f32 * 0.2).sin() * 0.5));
    sinal.extend(vec![0.0f32; 12_000]);
    let cortado = kokoro::aparar(&sinal);
    assert!(
        cortado.len() < sinal.len() - 15_000,
        "ficou com {}",
        cortado.len()
    );
    assert!(cortado.len() >= 12_000);
    assert_eq!(
        kokoro::aparar(&[0.0f32; 5000]).len(),
        5000,
        "sinal mudo fica como está, como no librosa"
    );
}

#[test]
fn fonemas_longos_sao_partidos_em_espacos() {
    let longo = "abc ".repeat(300);
    let partes = kokoro::partir(longo.trim());
    assert!(partes.len() >= 3);
    assert!(partes
        .iter()
        .all(|p| p.chars().count() <= 510 && !p.starts_with(' ')));
    assert_eq!(partes.join(" "), longo.trim());
}

#[test]
fn wav_satura_em_vez_de_estourar() {
    let wav = temporario("satura.wav");
    audio::gravar_wav(&[2.0, -2.0, 0.5], 8000, &wav).unwrap();
    let amostras: Vec<i16> = hound::WavReader::open(&wav)
        .unwrap()
        .samples::<i16>()
        .map(|s| s.unwrap())
        .collect();
    std::fs::remove_file(&wav).unwrap();
    assert_eq!(amostras, vec![32767, -32767, 16383]);
}

#[test]
fn lista_as_vozes_dos_tres_motores() {
    let todas = crate::vozes(&Pastas::em(raiz()));
    let ids: Vec<(&str, Motor)> = todas.iter().map(|v| (v.id.as_str(), v.motor)).collect();
    assert_eq!(
        ids,
        vec![
            ("cadu", Motor::Piper),
            ("faber", Motor::Piper),
            ("jeff", Motor::Piper),
            ("alex", Motor::Ia),
            ("santa", Motor::Ia),
            ("dora", Motor::Ia),
            ("clara", Motor::Qwen3),
            ("tomas", Motor::Qwen3)
        ]
    );
}

#[test]
fn fonemas_do_texto_cabem_no_vocabulario_do_kokoro() {
    let frases = crate::espeak::fonetizar(&pasta_espeak(), "pt-br", TEXTO_LONGO).unwrap();
    let corrido = crate::espeak::ipa_corrido(&frases);
    let vocabulario = kokoro::vocabulario();
    let fora: Vec<char> = corrido
        .chars()
        .filter(|c| !vocabulario.contains_key(c))
        .collect();
    assert!(fora.is_empty(), "fora do vocabulário: {fora:?}");
}

fn pedido_para(destino: PathBuf, formato: narrar_nucleo::caminhos::Formato) -> crate::Pedido {
    crate::Pedido {
        texto: String::new(),
        destino,
        motor: Motor::Piper,
        voz: "faber".into(),
        ritmo: "pausado".into(),
        formato,
        qualidade_mp3: 4,
        pronuncia: Vec::new(),
    }
}

#[test]
fn grava_mp3_com_ffmpeg_ou_vira_wav() {
    use narrar_nucleo::caminhos::Formato;
    let amostras = piper::Amostras {
        dados: (0..22050).map(|i| (i as f32 * 0.05).sin() * 0.3).collect(),
        taxa: 22050,
    };
    let destino = temporario("saida/capitulo.mp3");
    let r = crate::gravar(
        &destino,
        &pedido_para(destino.clone(), Formato::Mp3),
        &amostras,
        "um dois três",
        2,
        1,
    )
    .unwrap();
    assert_eq!(r.virou_wav, !audio::tem_ffmpeg());
    assert_eq!(
        r.arquivo.extension().unwrap(),
        if r.virou_wav { "wav" } else { "mp3" }
    );
    assert!(r.arquivo.exists() && r.kb > 0);
    assert!((r.segundos - 1.0).abs() < 0.01);
    assert_eq!(
        (r.palavras, r.trocas_de_pronuncia, r.emendas_de_pontuacao),
        (3, 2, 1)
    );
    assert!(!r.arquivo.with_extension("wav.tmp").exists());

    let wav = crate::gravar(
        &destino,
        &pedido_para(destino.clone(), Formato::Wav),
        &amostras,
        "x",
        0,
        0,
    )
    .unwrap();
    assert!(!wav.virou_wav);
    assert_eq!(ler_wav(&wav.arquivo), (22050, 22050));
    std::fs::remove_dir_all(destino.parent().unwrap()).unwrap();
}

const TAMANHO_QWEN3: u64 = 3_150_230_015;

#[test]
fn tamanhos_do_modelo_qwen3_batem_com_a_revisao_fixada() {
    assert_eq!(modelo::QWEN3.total(), TAMANHO_QWEN3);
    let vazia = Pastas::em(temporario("sem-qwen3"));
    assert!(!modelo::QWEN3.instalado(&vazia));
    assert_eq!(modelo::QWEN3.falta_baixar(&vazia), TAMANHO_QWEN3);
    assert!(modelo::BASE_QWEN3.contains("/resolve/177cd39e"));
}

#[test]
fn copia_do_talker_vira_link_e_conta_como_instalado() {
    let pasta = temporario("copias");
    let pastas = Pastas::em(&pasta);
    let dir = modelo::QWEN3.pasta(&pastas);
    for a in modelo::ARQUIVOS_QWEN3.iter() {
        let destino = dir.join(a.caminho);
        std::fs::create_dir_all(destino.parent().unwrap()).unwrap();
        std::fs::File::create(&destino)
            .unwrap()
            .set_len(a.tamanho)
            .unwrap();
    }
    assert_eq!(modelo::QWEN3.falta_baixar(&pastas), 0);
    assert!(!modelo::QWEN3.instalado(&pastas));
    modelo::QWEN3
        .baixar(&pastas, &nada, &AtomicBool::new(false))
        .unwrap();
    assert!(modelo::QWEN3.instalado(&pastas));
    std::fs::remove_dir_all(&pasta).unwrap();
}

fn pastas_com_qwen3() -> Pastas {
    let pastas = Pastas::em(raiz());
    assert!(
        modelo::QWEN3.instalado(&pastas),
        "modelo ausente em vozes/qwen3; rode o teste de download antes"
    );
    pastas
}

fn falar_qwen3(pastas: &Pastas, voz: &str, texto: &str) -> Result<piper::Amostras, FalaError> {
    let fatias = fatias_de(texto);
    let entrada = qwen3::Entrada {
        pasta: &modelo::QWEN3.pasta(pastas),
        voz,
    };
    qwen3::falar(&entrada, &fatias, &nada, &AtomicBool::new(false))
}

fn parciais_em(pasta: &Path) -> usize {
    std::fs::read_dir(pasta)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".part"))
        .count()
}

#[test]
#[ignore = "baixa 3,1 GB da internet para vozes/qwen3"]
fn baixa_o_modelo_qwen3() {
    let pastas = Pastas::em(raiz());
    let ultimo = AtomicUsize::new(0);
    modelo::QWEN3
        .baixar(
            &pastas,
            &|feito, total| {
                assert!(feito <= total);
                ultimo.store(feito, Ordering::Relaxed);
            },
            &AtomicBool::new(false),
        )
        .unwrap();
    assert!(modelo::QWEN3.instalado(&pastas));
    assert_eq!(ultimo.load(Ordering::Relaxed) as u64, TAMANHO_QWEN3);
    assert_eq!(parciais_em(&modelo::QWEN3.pasta(&pastas).join("int4")), 0);
}

#[test]
#[ignore = "começa a baixar da internet e cancela"]
fn cancelar_o_download_do_qwen3_nao_deixa_arquivo_parcial() {
    let pasta = temporario("cancelar-qwen3");
    let pastas = Pastas::em(&pasta);
    let cancelar = AtomicBool::new(false);
    let r = std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            cancelar.store(true, Ordering::Relaxed);
        });
        modelo::QWEN3.baixar(&pastas, &nada, &cancelar)
    });
    assert!(matches!(r, Err(FalaError::Cancelado)));
    assert_eq!(
        parciais_em(&modelo::QWEN3.pasta(&pastas).join("embeddings")),
        0
    );
    std::fs::remove_dir_all(&pasta).unwrap();
}

#[test]
#[ignore = "precisa de vozes/qwen3 (3,1 GB) e leva minutos"]
fn qwen3_gera_wav_a_24khz_nas_duas_vozes() {
    let pastas = pastas_com_qwen3();
    for voz in ["clara", "tomas"] {
        let t = Instant::now();
        let r = falar_qwen3(&pastas, voz, FRASE).unwrap();
        let gasto = t.elapsed().as_secs_f32();
        assert_eq!(r.taxa, 24_000);
        let segundos = r.dados.len() as f32 / r.taxa as f32;
        assert!(
            (2.0..14.0).contains(&segundos),
            "{voz}: duração estranha: {segundos}s"
        );
        assert!(r.dados.iter().all(|a| a.is_finite()));
        assert!(r.dados.iter().any(|a| a.abs() > 0.05));
        eprintln!(
            "qwen3 {voz}: {segundos:.1}s em {gasto:.1}s ({:.2}x, carregando o modelo)",
            segundos / gasto
        );
    }
    assert!(matches!(
        falar_qwen3(&pastas, "inexistente", FRASE),
        Err(FalaError::VozAusente(_))
    ));
}

#[test]
#[ignore = "precisa de vozes/qwen3"]
fn qwen3_respeita_o_cancelamento() {
    let pastas = pastas_com_qwen3();
    let fatias = fatias_de(FRASE);
    let entrada = qwen3::Entrada {
        pasta: &modelo::QWEN3.pasta(&pastas),
        voz: "clara",
    };
    let r = qwen3::falar(&entrada, &fatias, &nada, &AtomicBool::new(true));
    assert!(matches!(r, Err(FalaError::Cancelado)));
}

#[test]
#[ignore = "mede o fator de tempo real do qwen3; rode com --ignored --nocapture"]
fn qwen3_fator_de_tempo_real() {
    let pastas = pastas_com_qwen3();
    falar_qwen3(&pastas, "clara", "Aquecendo.").unwrap();
    let t = Instant::now();
    let r = falar_qwen3(&pastas, "clara", TEXTO_LONGO).unwrap();
    let gasto = t.elapsed().as_secs_f32();
    let segundos = r.dados.len() as f32 / r.taxa as f32;
    eprintln!(
        "qwen3 ({}): {segundos:.1}s de áudio em {gasto:.1}s = {:.2}x tempo real",
        qwen3::acelerador(),
        segundos / gasto
    );
}
