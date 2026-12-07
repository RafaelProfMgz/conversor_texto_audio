//! Erros em português, com o que fazer a seguir.

use narrar_nucleo::extrair::ExtracaoError;
use narrar_voz::FalaError;

#[derive(Debug, Clone, PartialEq)]
pub struct Aviso {
    pub titulo: String,
    pub detalhe: String,
    pub proximo: String,
}

impl Aviso {
    pub fn novo(
        titulo: impl Into<String>,
        detalhe: impl Into<String>,
        proximo: impl Into<String>,
    ) -> Self {
        Self {
            titulo: titulo.into(),
            detalhe: detalhe.into(),
            proximo: proximo.into(),
        }
    }
}

pub fn da_fala(e: &FalaError) -> Aviso {
    match e {
        FalaError::VozAusente(v) => Aviso::novo(
            format!("A voz “{v}” não está instalada"),
            "O modelo dessa voz não está na pasta vozes/.",
            "Escolha outra voz na lista ou copie o modelo para vozes/.",
        ),
        FalaError::ModeloIaAusente => Aviso::novo(
            "O modelo da voz Natural ainda não foi baixado",
            "Sem ele a voz Natural não fala.",
            "Use “Baixar modelo” no painel Narração, ou troque para a voz Rápida.",
        ),
        FalaError::ModeloQwen3Ausente => Aviso::novo(
            "O modelo da voz Expressiva ainda não foi baixado",
            "Sem ele a voz Expressiva não fala.",
            "Use “Baixar modelo” no painel Narração, ou troque para a voz Rápida.",
        ),
        FalaError::TextoVazio => Aviso::novo(
            "Não há texto para falar",
            "O arquivo foi lido, mas veio vazio.",
            "Confira o arquivo. Se for um PDF escaneado, passe por um OCR antes.",
        ),
        FalaError::Cancelado => Aviso::novo("Cancelado", "A narração foi interrompida.", ""),
        FalaError::Outro(m) => Aviso::novo(
            "Não consegui gerar o áudio",
            m.clone(),
            "Tente de novo. Se repetir, abra o registro e veja o que aconteceu.",
        ),
    }
}

pub fn da_extracao(e: &ExtracaoError) -> Aviso {
    match e {
        ExtracaoError::Formato(f) => Aviso::novo(
            format!("Formato não suportado: {f}"),
            "O narrar lê PDF, Markdown e texto.",
            "Converta o arquivo para .pdf, .md ou .txt.",
        ),
        ExtracaoError::Leitura(arq, motivo) => Aviso::novo(
            format!("Não consegui ler {arq}"),
            motivo.clone(),
            "Confira se o arquivo abre em outro programa e se não está em uso.",
        ),
        ExtracaoError::SemTexto => Aviso::novo(
            "O PDF não tem texto",
            "Parece uma imagem escaneada.",
            "Passe o PDF por um OCR e adicione de novo.",
        ),
    }
}

/// Frase curta para uma linha do registro.
pub fn linha_de_erro(a: &Aviso) -> String {
    if a.proximo.is_empty() {
        format!("{}. {}", a.titulo, a.detalhe)
    } else {
        format!("{}. {} {}", a.titulo, a.detalhe, a.proximo)
    }
}
