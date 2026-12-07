//! Compila o espeak-ng em C, estático, no mesmo commit que o piper-tts 1.7 usa,
//! e embute os dados do pt-BR. Commit e dados diferentes dos do piper dão
//! fonemas diferentes (`kõw` no lugar de `kõŋ`) e as vozes soam estranhas.

use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

const COMMIT: &str = "724808c";
const SHA256_DO_TAR: &str = "e9781f9f9a510a58284220826cffd525a0c5478826dbd12558669c2f2b11337a";

const DADOS: &[&str] = &[
    "phontab",
    "phonindex",
    "phondata",
    "intonations",
    "pt_dict",
    "en_dict",
    "lang/roa/pt",
    "lang/roa/pt-BR",
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=ESPEAK_NG_SOURCE");

    let saida = PathBuf::from(env::var("OUT_DIR").unwrap());
    let fonte = obter_fonte(&saida);

    let instalado = cmake::Config::new(&fonte)
        .profile("Release")
        .define("BUILD_SHARED_LIBS", "OFF")
        .define("CMAKE_POSITION_INDEPENDENT_CODE", "ON")
        .define("USE_ASYNC", "OFF")
        .define("USE_MBROLA", "OFF")
        .define("USE_LIBSONIC", "OFF")
        .define("USE_LIBPCAUDIO", "OFF")
        .define("USE_KLATT", "OFF")
        .define("USE_SPEECHPLAYER", "OFF")
        .define("ENABLE_TESTS", "OFF")
        .cflag("-D_FILE_OFFSET_BITS=64 -DN_PATH_HOME=4096")
        .build();

    for pasta in [
        "lib",
        "lib64",
        "build/src/ucd-tools",
        "build/src/ucd-tools/Release",
    ] {
        let caminho = instalado.join(pasta);
        if caminho.exists() {
            println!("cargo:rustc-link-search=native={}", caminho.display());
        }
    }
    println!("cargo:rustc-link-lib=static=espeak-ng");
    println!("cargo:rustc-link-lib=static=ucd");

    embutir_dados(&instalado.join("share/espeak-ng-data"), &saida);
}

fn embutir_dados(origem: &Path, saida: &Path) {
    let mut codigo = String::from("pub static ARQUIVOS: &[(&str, &[u8])] = &[\n");
    for relativo in DADOS {
        let arquivo = origem.join(relativo);
        assert!(
            arquivo.exists(),
            "faltou {} nos dados do espeak-ng",
            arquivo.display()
        );
        codigo.push_str(&format!(
            "    ({:?}, include_bytes!({:?})),\n",
            relativo,
            arquivo.display().to_string()
        ));
    }
    codigo.push_str("];\n");
    fs::write(saida.join("espeak_dados.rs"), codigo).unwrap();
}

fn obter_fonte(saida: &Path) -> PathBuf {
    if let Ok(caminho) = env::var("ESPEAK_NG_SOURCE") {
        let caminho = PathBuf::from(caminho);
        assert!(
            caminho.is_dir(),
            "ESPEAK_NG_SOURCE precisa ser uma pasta com o espeak-ng"
        );
        return caminho;
    }

    let destino = saida.join("espeak-ng-src");
    let marca = destino.join(".sha256");
    if fs::read_to_string(&marca).is_ok_and(|s| s == SHA256_DO_TAR) {
        return destino;
    }
    let _ = fs::remove_dir_all(&destino);

    let url = format!("https://github.com/espeak-ng/espeak-ng/archive/{COMMIT}.tar.gz");
    let mut resposta = ureq::get(&url).call().unwrap_or_else(|e| {
        panic!("não baixei {url}: {e}; aponte ESPEAK_NG_SOURCE para o espeak-ng em {COMMIT}")
    });
    let compactado = resposta
        .body_mut()
        .with_config()
        .limit(256 * 1024 * 1024)
        .read_to_vec()
        .unwrap();

    let mut tar = Vec::new();
    flate2::read::GzDecoder::new(&compactado[..])
        .read_to_end(&mut tar)
        .unwrap();
    let soma: String = Sha256::digest(&tar)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        soma, SHA256_DO_TAR,
        "o tar do espeak-ng {COMMIT} não bate com o esperado"
    );

    for entrada in tar::Archive::new(&tar[..]).entries().unwrap() {
        let mut entrada = entrada.unwrap();
        let tipo = entrada.header().entry_type();
        if !(tipo.is_file() || tipo.is_dir()) {
            continue;
        }
        let caminho = entrada.path().unwrap().into_owned();
        let sem_raiz: PathBuf = caminho.components().skip(1).collect();
        let seguro = sem_raiz
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
        if sem_raiz.as_os_str().is_empty() || !seguro {
            continue;
        }
        let alvo = destino.join(sem_raiz);
        if let Some(pai) = alvo.parent() {
            fs::create_dir_all(pai).unwrap();
        }
        entrada.set_preserve_mtime(false);
        entrada.unpack(&alvo).unwrap();
    }
    fs::write(&marca, SHA256_DO_TAR).unwrap();
    destino
}
