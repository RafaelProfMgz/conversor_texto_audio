use regex::{NoExpand, RegexBuilder};

/// Troca palavra inteira, sem ligar para maiúscula. Devolve o texto e quantas trocas fez.
pub fn aplicar(texto: &str, tabela: &[(String, String)]) -> (String, usize) {
    let mut texto = texto.to_string();
    let mut total = 0;
    for (original, falado) in tabela {
        if original.is_empty() {
            continue;
        }
        let Ok(padrao) = RegexBuilder::new(&format!(r"\b{}\b", regex::escape(original)))
            .case_insensitive(true)
            .build()
        else {
            continue;
        };
        total += padrao.find_iter(&texto).count();
        texto = padrao
            .replace_all(&texto, NoExpand(falado.as_str()))
            .into_owned();
    }
    (texto, total)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn tabela(pares: &[(&str, &str)]) -> Vec<(String, String)> {
        pares
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn troca_palavra_inteira_sem_caixa() {
        let t = tabela(&[("PDF", "pê dê éfe"), ("Klein", "Clain")]);
        let (saida, n) = aplicar("O pdf e o PDF. Klein, klein; Kleinman.", &t);
        assert_eq!(saida, "O pê dê éfe e o pê dê éfe. Clain, Clain; Kleinman.");
        assert_eq!(n, 4);
    }

    #[test]
    fn cifrao_no_valor_vale_literalmente() {
        let t = tabela(&[("R", "$1 erre")]);
        let (saida, n) = aplicar("R e C++ aqui", &t);
        assert_eq!(saida, "$1 erre e C++ aqui");
        assert_eq!(n, 1);
    }

    #[test]
    fn tabela_vazia_nao_mexe() {
        assert_eq!(aplicar("texto", &[]), ("texto".to_string(), 0));
    }

    #[test]
    fn acentuada_respeita_fronteira_de_palavra() {
        let t = tabela(&[("é", "eh")]);
        let (saida, n) = aplicar("é café é", &t);
        assert_eq!(saida, "eh café eh");
        assert_eq!(n, 2);
    }
}
