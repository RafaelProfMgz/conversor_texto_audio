use std::path::Path;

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

/// Arquivo -> texto limpo, pronto para falar.
pub fn de_arquivo(_caminho: &Path, _limpar: bool) -> Result<String, ExtracaoError> {
    todo!()
}

pub fn de_texto(_texto: &str, _limpar: bool) -> String {
    todo!()
}

/// "1.234 palavras, ~8 min" — o mesmo texto que a versão Python mostrava.
pub fn resumo(_texto: &str) -> String {
    todo!()
}
