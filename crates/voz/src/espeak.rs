//! Fonetização pt-BR com o espeak-ng em C estático. O espeak guarda estado
//! global: tudo passa pelo `Mutex` de `ESPEAK`.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use unicode_normalization::UnicodeNormalization;

use crate::FalaError;

mod dados {
    include!(concat!(env!("OUT_DIR"), "/espeak_dados.rs"));
}

extern "C" {
    fn espeak_Initialize(
        saida: c_int,
        tamanho_buffer: c_int,
        caminho: *const c_char,
        opcoes: c_int,
    ) -> c_int;
    fn espeak_SetVoiceByName(nome: *const c_char) -> c_int;
    fn espeak_TextToPhonemesWithTerminator(
        texto: *mut *const c_void,
        modo_texto: c_int,
        modo_fonemas: c_int,
        terminador: *mut c_int,
    ) -> *const c_char;
    fn espeak_Info(caminho_dados: *mut *const c_char) -> *const c_char;
}

const SAIDA_SINCRONA: c_int = 2;
const NAO_SAIR_NO_ERRO: c_int = 0x8000;
const FONEMAS_IPA: c_int = 0x02;

const FIM_DE_FRASE: c_int = 0x80000;
const PONTO: c_int = 0x80028;
const INTERROGACAO: c_int = 0x82028;
const EXCLAMACAO: c_int = 0x8302d;
const VIRGULA: c_int = 0x41014;
const DOIS_PONTOS: c_int = 0x4001e;
const PONTO_E_VIRGULA: c_int = 0x4101e;

static ESPEAK: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Grava os dados do espeak ao lado das vozes, só o que falta.
fn gravar_dados(raiz: &Path) -> Result<(), FalaError> {
    for (relativo, bytes) in dados::ARQUIVOS {
        let destino = raiz.join("espeak-ng-data").join(relativo);
        if std::fs::metadata(&destino).is_ok_and(|m| m.len() == bytes.len() as u64) {
            continue;
        }
        if let Some(pai) = destino.parent() {
            std::fs::create_dir_all(pai)
                .map_err(|e| FalaError::Outro(format!("não criei {}: {e}", pai.display())))?;
        }
        std::fs::write(&destino, bytes)
            .map_err(|e| FalaError::Outro(format!("não gravei {}: {e}", destino.display())))?;
    }
    Ok(())
}

fn iniciar(pasta: &Path) -> Result<(), FalaError> {
    gravar_dados(pasta)?;
    let texto = pasta.to_string_lossy().into_owned();
    let c = CString::new(texto.clone())
        .map_err(|_| FalaError::Outro("caminho com byte nulo".into()))?;
    // SAFETY: `c` vive durante a chamada e o espeak copia o caminho.
    let taxa = unsafe { espeak_Initialize(SAIDA_SINCRONA, 0, c.as_ptr(), NAO_SAIR_NO_ERRO) };
    if taxa < 0 {
        return Err(FalaError::Outro("o espeak-ng não iniciou".into()));
    }
    let mut usado: *const c_char = std::ptr::null();
    // SAFETY: devolve ponteiro para string estática do espeak.
    unsafe { espeak_Info(&mut usado) };
    let usado = if usado.is_null() {
        String::new()
    } else {
        // SAFETY: não nulo e terminado em zero pelo espeak.
        unsafe { CStr::from_ptr(usado) }
            .to_string_lossy()
            .into_owned()
    };
    if !usado.starts_with(&texto) {
        return Err(FalaError::Outro(format!(
            "o espeak-ng carregou dados de '{usado}' e não de '{texto}'"
        )));
    }
    Ok(())
}

fn rotulo(terminador: c_int) -> &'static str {
    match terminador & 0xFFFFF {
        PONTO => ".",
        INTERROGACAO => "?",
        EXCLAMACAO => "!",
        VIRGULA => ",",
        DOIS_PONTOS => ":",
        PONTO_E_VIRGULA => ";",
        _ => "",
    }
}

/// Tira o que o espeak marca entre parênteses ao trocar de idioma: `(en)`.
fn sem_troca_de_idioma(fonemas: &str) -> String {
    let mut saida = String::with_capacity(fonemas.len());
    let mut resto = fonemas;
    while let Some(abre) = resto.find('(') {
        match resto[abre..].find(')') {
            Some(fecha) if fecha > 1 => {
                saida.push_str(&resto[..abre]);
                resto = &resto[abre + fecha + 1..];
            }
            _ => {
                saida.push_str(&resto[..=abre]);
                resto = &resto[abre + 1..];
            }
        }
    }
    saida.push_str(resto);
    saida
}

/// Texto em fonemas IPA, uma lista por frase, cada fonema decomposto em NFD
/// como o piper faz (o acento de `ã` vira um fonema à parte).
pub fn fonetizar(pasta: &Path, voz: &str, texto: &str) -> Result<Vec<Vec<String>>, FalaError> {
    let mut estado = ESPEAK.lock().unwrap_or_else(|e| e.into_inner());
    if estado.is_none() {
        iniciar(pasta)?;
        *estado = Some(pasta.to_path_buf());
    }

    let voz_c = CString::new(voz).map_err(|_| FalaError::Outro("voz inválida".into()))?;
    // SAFETY: `voz_c` é um C string válido.
    if unsafe { espeak_SetVoiceByName(voz_c.as_ptr()) } != 0 {
        return Err(FalaError::Outro(format!(
            "o espeak-ng não conhece a voz '{voz}'"
        )));
    }

    let limpo: String = texto.chars().filter(|c| *c != '\0').collect();
    let texto_c = CString::new(limpo).expect("sem bytes nulos");
    let mut ponteiro = texto_c.as_ptr() as *const c_void;

    let mut frases: Vec<Vec<String>> = Vec::new();
    let mut atual: Vec<String> = Vec::new();
    while !ponteiro.is_null() {
        let mut terminador: c_int = 0;
        // SAFETY: `ponteiro` aponta para `texto_c`, que vive até o fim do laço;
        // o espeak só avança o ponteiro dentro dele ou o zera no fim.
        let fonemas = unsafe {
            espeak_TextToPhonemesWithTerminator(&mut ponteiro, 0, FONEMAS_IPA, &mut terminador)
        };
        if fonemas.is_null() {
            break;
        }
        // SAFETY: não nulo, terminado em zero, válido até a próxima chamada.
        let bruto = unsafe { CStr::from_ptr(fonemas) }
            .to_string_lossy()
            .into_owned();
        let mut clausula = sem_troca_de_idioma(&bruto);
        let marca = rotulo(terminador);
        clausula.push_str(marca);
        if matches!(marca, "," | ":" | ";") {
            clausula.push(' ');
        }
        atual.extend(clausula.nfd().map(|c| c.to_string()));

        if terminador & FIM_DE_FRASE == FIM_DE_FRASE {
            frases.push(std::mem::take(&mut atual));
        }
    }
    if !atual.is_empty() {
        frases.push(atual);
    }
    Ok(frases)
}

/// Frases em uma linha só, como o kokoro espera: frases separadas por espaço.
pub fn ipa_corrido(frases: &[Vec<String>]) -> String {
    frases
        .iter()
        .map(|f| f.concat())
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn fonemas_iguais_ao_piper_python() {
        let gabarito: serde_json::Value =
            serde_json::from_str(include_str!("../testes/gabarito_fonemas.json")).unwrap();
        let pasta = std::env::temp_dir().join("narrar-voz-teste-espeak");
        for caso in gabarito.as_array().unwrap() {
            let texto = caso["texto"].as_str().unwrap();
            let esperado: Vec<&str> = caso["frases"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f.as_str().unwrap())
                .collect();
            let obtido: Vec<String> = fonetizar(&pasta, "pt-br", texto)
                .unwrap()
                .iter()
                .map(|f| f.concat())
                .collect();
            assert_eq!(obtido, esperado, "texto: {texto}");
        }
    }
}
