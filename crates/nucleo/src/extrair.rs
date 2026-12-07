use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;

use regex::{Captures, Regex};

pub const SUPORTADOS: &[&str] = &["pdf", "md", "markdown", "txt"];

#[derive(Debug, thiserror::Error)]
pub enum ExtracaoError {
    #[error("formato não suportado: {0}")]
    Formato(String),
    #[error("não consegui ler {0}: {1}")]
    Leitura(String, String),
    #[error("o PDF não tem texto (é imagem escaneada?)")]
    SemTexto,
}

pub fn suportado(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUPORTADOS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

fn regex(padrao: &str) -> Regex {
    Regex::new(padrao).expect("expressão regular fixa")
}

/// Arquivo -> texto limpo, pronto para falar.
pub fn de_arquivo(caminho: &Path, limpar: bool) -> Result<String, ExtracaoError> {
    let nome = caminho.display().to_string();
    if !caminho.exists() {
        return Err(ExtracaoError::Leitura(nome, "o arquivo não existe".into()));
    }

    let sufixo = caminho
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if sufixo == "pdf" {
        return de_pdf(caminho);
    }
    if !SUPORTADOS.contains(&sufixo.as_str()) {
        return Err(ExtracaoError::Formato(format!(
            ".{sufixo} (aceito: {})",
            SUPORTADOS
                .iter()
                .map(|s| format!(".{s}"))
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }

    let bytes = std::fs::read(caminho).map_err(|e| ExtracaoError::Leitura(nome, e.to_string()))?;
    Ok(de_texto(&decodificar(bytes), limpar))
}

/// UTF-8 e, se não for, Latin-1: arquivo de texto antigo no Windows costuma ser CP1252.
fn decodificar(bytes: Vec<u8>) -> String {
    let texto = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) => e.into_bytes().iter().map(|&b| b as char).collect(),
    };
    texto
        .strip_prefix('\u{feff}')
        .unwrap_or(&texto)
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

pub fn de_texto(texto: &str, limpar: bool) -> String {
    if limpar {
        limpar_markdown(texto)
    } else {
        texto.trim().to_string()
    }
}

/// "123 palavras, 4 parágrafos, ~1 min de áudio", a 185 palavras por minuto.
pub fn resumo(texto: &str) -> String {
    let palavras = texto.split_whitespace().count();
    let paragrafos = texto.matches("\n\n").count() + 1;
    let minutos = palavras as f64 / 185.0;
    format!("{palavras} palavras, {paragrafos} parágrafos, ~{minutos:.0} min de áudio")
}

// ------------------------------------------------------------------ markdown

/// Tira a marcação e deixa só o que se lê em voz alta.
pub fn limpar_markdown(texto: &str) -> String {
    static ETAPAS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
        [
            (r"(?s)\A---\n.*?\n---\n", ""),
            (r"(?s)```.*?```", " "),
            (r"(?m)^ {4,}\S.*$", ""),
            (r"!\[[^\]]*\]\([^)]*\)", ""),
            (r"\[([^\]]+)\]\([^)]*\)", "${1}"),
            (r"(?m)^\s*\|.*\|\s*$", ""),
            (r"(?m)^\s*#{1,6}\s*", ""),
            (r"(?m)^\s*>\s?\[!\w+\]\s*", ""),
            (r"(?m)^\s*>\s?", ""),
            (r"(?m)^\s*[-*+]\s+", ""),
            (r"(?m)^\s*\d+\.\s+", ""),
            (r"`([^`]*)`", "${1}"),
        ]
        .into_iter()
        .map(|(p, r)| (regex(p), r))
        .collect()
    });
    static ENFASE: LazyLock<Regex> =
        LazyLock::new(|| regex(r"\*\*([^*]*)\*\*|\*([^*]*)\*|__([^_]*)__"));
    static REGUA: LazyLock<Regex> = LazyLock::new(|| regex(r"(?m)^\s*[-=_*]{3,}\s*$"));
    static LINHAS: LazyLock<Regex> = LazyLock::new(|| regex(r"\n{3,}"));

    let mut t = texto.to_string();
    for (re, troca) in ETAPAS.iter() {
        t = re.replace_all(&t, *troca).into_owned();
    }
    t = ENFASE
        .replace_all(&t, |c: &Captures| {
            (1..=3)
                .find_map(|i| c.get(i))
                .map_or("", |m| m.as_str())
                .to_string()
        })
        .into_owned();
    t = REGUA.replace_all(&t, "").into_owned();
    LINHAS.replace_all(&t, "\n\n").trim().to_string()
}

// ----------------------------------------------------------------------- pdf

/// Quebras de linha como o `str.splitlines` do Python as enxerga.
fn linhas(texto: &str) -> impl Iterator<Item = &str> {
    texto.split(|c| {
        matches!(
            c,
            '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}'
                ..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}'
        )
    })
}

/// Junta as linhas que a diagramação do PDF quebrou no meio da frase.
///
/// Sem isso cada quebra de linha vira uma pausa e a leitura fica picada.
/// Linha em branco é a única fronteira de parágrafo que vale.
pub fn remontar(bruto: &str) -> String {
    static URL: LazyLock<Regex> = LazyLock::new(|| regex(r"^https?://\S+$"));
    static PAGINA: LazyLock<Regex> = LazyLock::new(|| regex(r"^[-—–\s]*\d+[-—–\s]*$"));
    static HIFEN: LazyLock<Regex> = LazyLock::new(|| regex(r"(\w)-\s+(\w)"));
    static ESPACOS: LazyLock<Regex> = LazyLock::new(|| regex(r"[ \t]{2,}"));

    let bruto = bruto.replace("\r\n", "\n").replace('\u{c}', "\n\n");
    let mut paragrafos: Vec<String> = Vec::new();
    let mut atual: Vec<&str> = Vec::new();
    for ln in linhas(&bruto) {
        let s = ln.trim();
        if URL.is_match(s) || PAGINA.is_match(s) {
            continue;
        }
        if !s.is_empty() {
            atual.push(s);
        } else if !atual.is_empty() {
            paragrafos.push(atual.join(" "));
            atual.clear();
        }
    }
    if !atual.is_empty() {
        paragrafos.push(atual.join(" "));
    }

    let texto = paragrafos.join("\n\n");
    let texto = HIFEN.replace_all(&texto, "${1}${2}");
    ESPACOS.replace_all(&texto, " ").trim().to_string()
}

fn pdf_com_poppler(caminho: &Path) -> Option<String> {
    let mut cmd = Command::new("pdftotext");
    cmd.args(["-layout"]).arg(caminho).arg("-");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let saida = cmd.output().ok().filter(|o| o.status.success())?;
    Some(remontar(&String::from_utf8_lossy(&saida.stdout)))
}

/// Mesmo sem o poppler instalado o app lê PDF; a diagramação em colunas sai pior.
fn pdf_em_rust(caminho: &Path) -> Result<String, ExtracaoError> {
    let nome = caminho.display().to_string();
    let bytes =
        std::fs::read(caminho).map_err(|e| ExtracaoError::Leitura(nome.clone(), e.to_string()))?;
    let lido = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(&bytes))
        .map_err(|_| ExtracaoError::Leitura(nome.clone(), "PDF fora do padrão".into()))?
        .map_err(|e| ExtracaoError::Leitura(nome, format!("PDF ilegível ou protegido: {e}")))?;
    if lido.trim().is_empty() {
        return Err(ExtracaoError::SemTexto);
    }
    let texto = remontar(&lido);
    if texto.is_empty() {
        return Err(ExtracaoError::SemTexto);
    }
    Ok(texto)
}

fn de_pdf(caminho: &Path) -> Result<String, ExtracaoError> {
    match pdf_com_poppler(caminho) {
        Some(t) if !t.is_empty() => Ok(t),
        _ => pdf_em_rust(caminho),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn markdown_perde_a_marcacao() {
        let md = "---\ntitulo: x\n---\n# Capítulo 1\n\n> citação **forte** e *leve*\n\n\
                  - item um\n1. item dois\n\nVeja [o link](http://a.b) e ![img](x.png) `código`.\n\n\
                  ---\n\n```\nfn main() {}\n```\n\n| a | b |\n\n    recuado\n\nFim.";
        let t = limpar_markdown(md);
        assert!(!t.contains("titulo"));
        assert!(t.starts_with("Capítulo 1"));
        assert!(t.contains("citação forte e leve"));
        assert!(t.contains("item um\nitem dois"));
        assert!(t.contains("Veja o link e  código."));
        for lixo in ["http", "fn main", "| a", "recuado", "---", "#", "**"] {
            assert!(!t.contains(lixo), "sobrou {lixo:?} em {t:?}");
        }
        assert!(t.ends_with("Fim."));
        assert!(!t.contains("\n\n\n"));
    }

    #[test]
    fn markdown_admonicao_e_italico_com_sublinhado() {
        let t = limpar_markdown("> [!NOTE]\n> aviso __forte__\n");
        assert_eq!(t, "aviso forte");
    }

    #[test]
    fn de_texto_sem_limpar_so_apara() {
        assert_eq!(de_texto("  # Título \n", false), "# Título");
        assert_eq!(de_texto("  # Título \n", true), "Título");
    }

    #[test]
    fn pdf_junta_linhas_e_descarta_pagina_e_url() {
        let bruto =
            "https://exemplo.com/a\n\nA raposa salta\nsobre o cachor-\nro dormindo.\n\n  12  \n\
                     - 13 -\n\nSegundo   parágrafo.\u{c}Outra página aqui.\n";
        let t = remontar(bruto);
        assert_eq!(
            t,
            "A raposa salta sobre o cachorro dormindo.\n\nSegundo parágrafo.\n\nOutra página aqui."
        );
    }

    #[test]
    fn pdf_sem_texto_vira_vazio() {
        assert_eq!(remontar("\n 3 \n\u{c}\n"), "");
    }

    #[test]
    fn resumo_no_formato_antigo() {
        let t = "um dois três\n\nquatro cinco";
        assert_eq!(resumo(t), "5 palavras, 2 parágrafos, ~0 min de áudio");
        let longo = "palavra ".repeat(370);
        assert_eq!(
            resumo(&longo),
            "370 palavras, 1 parágrafos, ~2 min de áudio"
        );
    }

    fn pdf_minimo(linhas: &[&str]) -> Vec<u8> {
        let mut fluxo = String::from("BT /F1 12 Tf 14 TL 50 700 Td\n");
        for l in linhas {
            fluxo.push_str(&format!("({l}) Tj T*\n"));
        }
        fluxo.push_str("ET");
        let objetos = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
             /Resources << /Font << /F1 5 0 R >> >> >>"
                .to_string(),
            format!("<< /Length {} >>\nstream\n{fluxo}\nendstream", fluxo.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        ];
        let mut pdf = String::from("%PDF-1.4\n");
        let mut posicoes = Vec::new();
        for (i, o) in objetos.iter().enumerate() {
            posicoes.push(pdf.len());
            pdf.push_str(&format!("{} 0 obj\n{o}\nendobj\n", i + 1));
        }
        let xref = pdf.len();
        pdf.push_str(&format!(
            "xref\n0 {}\n0000000000 65535 f \n",
            objetos.len() + 1
        ));
        for p in posicoes {
            pdf.push_str(&format!("{p:010} 00000 n \n"));
        }
        pdf.push_str(&format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objetos.len() + 1
        ));
        pdf.into_bytes()
    }

    #[test]
    fn pdf_de_verdade_sai_remontado() {
        let dir = tempfile::tempdir().unwrap();
        let arq = dir.path().join("a.pdf");
        std::fs::write(
            &arq,
            pdf_minimo(&["A raposa salta sobre", "o cachorro dormindo."]),
        )
        .unwrap();
        for texto in [de_arquivo(&arq, true).unwrap(), pdf_em_rust(&arq).unwrap()] {
            assert_eq!(texto, "A raposa salta sobre o cachorro dormindo.");
        }
    }

    #[test]
    fn pdf_sem_texto_e_erro() {
        let dir = tempfile::tempdir().unwrap();
        let arq = dir.path().join("vazio.pdf");
        std::fs::write(&arq, pdf_minimo(&[])).unwrap();
        assert!(matches!(
            de_arquivo(&arq, true),
            Err(ExtracaoError::SemTexto)
        ));
        let lixo = dir.path().join("lixo.pdf");
        std::fs::write(&lixo, b"isto nao e pdf").unwrap();
        assert!(matches!(
            de_arquivo(&lixo, true),
            Err(ExtracaoError::Leitura(..))
        ));
    }

    #[test]
    fn arquivo_latin1_e_bom() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.txt");
        std::fs::write(&a, b"a\xe7\xe3o\r\nfim").unwrap();
        assert_eq!(de_arquivo(&a, true).unwrap(), "ação\nfim");
        let b = dir.path().join("b.md");
        std::fs::write(&b, "\u{feff}---\nx: 1\n---\nTexto").unwrap();
        assert_eq!(de_arquivo(&b, true).unwrap(), "Texto");
    }

    #[test]
    fn formato_e_arquivo_ausente() {
        let dir = tempfile::tempdir().unwrap();
        let x = dir.path().join("a.docx");
        std::fs::write(&x, "x").unwrap();
        assert!(matches!(
            de_arquivo(&x, true),
            Err(ExtracaoError::Formato(_))
        ));
        assert!(matches!(
            de_arquivo(&dir.path().join("nada.md"), true),
            Err(ExtracaoError::Leitura(..))
        ));
    }

    #[test]
    fn suportado_ignora_caixa() {
        assert!(suportado(Path::new("A.PDF")));
        assert!(!suportado(Path::new("a.docx")));
        assert!(!suportado(Path::new("semextensao")));
    }

    #[test]
    fn amostra_real_fica_sem_marcacao() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../texto");
        let Ok(lista) = std::fs::read_dir(dir) else {
            return;
        };
        for e in lista.flatten() {
            let t = de_arquivo(&e.path(), true).unwrap();
            assert!(!t.is_empty());
            assert!(!t.contains("**") && !t.contains("\n#"));
        }
    }
}
