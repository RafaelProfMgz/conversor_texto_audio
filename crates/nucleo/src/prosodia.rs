use std::sync::LazyLock;

use regex::Regex;

/// Silêncio, em segundos, que cada sinal pede. `velocidade` < 1 fala mais devagar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ritmo {
    pub velocidade: f32,
    pub paragrafo: f32,
    pub ponto: f32,
    pub reticencia: f32,
    pub doispontos: f32,
    pub travessao: f32,
    pub virgula: f32,
}

pub const RITMO_PADRAO: &str = "pausado";
pub const NOMES_RITMOS: &[&str] = &["ok", "pausado", "calmo"];

/// O kokoro corta em 510 fonemas. Uma fatia de texto rende mais fonema do que
/// caractere, então 260 deixa margem folgada e ainda cabe uma frase inteira.
pub const LIMITE: usize = 260;

/// Nenhuma engine faz pausa de leitor por conta própria (piper e kokoro leem a
/// ~190 palavras por minuto; audiolivro vive entre 150 e 160), então as pausas
/// são decididas aqui e a síntese roda uma vez por fatia.
///
/// Nome desconhecido cai no ritmo padrão.
pub fn ritmo(nome: &str) -> Ritmo {
    match nome {
        "ok" => Ritmo {
            velocidade: 1.0,
            paragrafo: 0.10,
            ponto: 0.05,
            reticencia: 0.05,
            doispontos: 0.05,
            travessao: 0.05,
            virgula: 0.0,
        },
        "calmo" => Ritmo {
            velocidade: 0.95,
            paragrafo: 0.85,
            ponto: 0.55,
            reticencia: 0.65,
            doispontos: 0.40,
            travessao: 0.40,
            virgula: 0.25,
        },
        _ => Ritmo {
            velocidade: 1.0,
            paragrafo: 0.65,
            ponto: 0.40,
            reticencia: 0.50,
            doispontos: 0.30,
            travessao: 0.30,
            virgula: 0.18,
        },
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fatia {
    pub texto: String,
    pub pausa_depois: f32,
}

fn fim_de_frase(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…')
}

fn abre_frase(c: char) -> bool {
    matches!(c, 'A'..='Z' | 'À'..='Ú' | '“' | '«' | '"')
}

fn fecha_aspas(c: char) -> bool {
    matches!(c, '"' | '”' | '’' | '»')
}

fn espaco_de_linha(c: char) -> bool {
    c.is_whitespace() && c != '\n' && c != '\r'
}

/// Põe espaço entre o fim de uma frase e o começo da seguinte quando a extração
/// as emendou (`reencarnação.“Sim`). Devolve o texto e quantas emendas achou.
///
/// Só age quando o que vem depois é maiúscula ou aspa, então `3.14` fica como
/// está. Quebra de linha não é consumida: a linha em branco entre parágrafos
/// precisa chegar intacta em `fatiar`.
pub fn normalizar(texto: &str) -> (String, usize) {
    let c: Vec<char> = texto.chars().collect();
    let mut saida = String::with_capacity(texto.len() + 16);
    let mut emendas = 0;
    let mut i = 0;
    while i < c.len() {
        if !fim_de_frase(c[i]) {
            saida.push(c[i]);
            i += 1;
            continue;
        }
        let mut fim_da_serie = i;
        while fim_da_serie < c.len() && fim_de_frase(c[fim_da_serie]) {
            fim_da_serie += 1;
        }

        let pular_espaco = |de: usize| {
            let mut k = de;
            while k < c.len() && espaco_de_linha(c[k]) {
                k += 1;
            }
            k
        };
        let fecho = c.get(fim_da_serie).copied().filter(|&f| fecha_aspas(f));
        let com_fecho = fecho.and_then(|f| {
            let k = pular_espaco(fim_da_serie + 1);
            (k < c.len() && abre_frase(c[k])).then_some((Some(f), k))
        });
        let achado = com_fecho.or_else(|| {
            let k = pular_espaco(fim_da_serie);
            (k < c.len() && abre_frase(c[k])).then_some((None, k))
        });

        saida.extend(&c[i..fim_da_serie]);
        match achado {
            Some((fecho, k)) => {
                saida.extend(fecho);
                saida.push(' ');
                emendas += 1;
                i = k;
            }
            None => i = fim_da_serie,
        }
    }
    (saida, emendas)
}

/// Parte o texto nos espaços que vêm logo depois de uma das `marcas`.
fn dividir_apos<'a>(texto: &'a str, marcas: &str) -> Vec<&'a str> {
    let mut partes = Vec::new();
    let mut inicio = 0;
    let mut anterior: Option<char> = None;
    let mut it = texto.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if c.is_whitespace() && anterior.is_some_and(|a| marcas.contains(a)) {
            let mut fim = i + c.len_utf8();
            while let Some(&(j, d)) = it.peek() {
                if !d.is_whitespace() {
                    break;
                }
                fim = j + d.len_utf8();
                it.next();
            }
            partes.push(&texto[inicio..i]);
            inicio = fim;
            anterior = Some(' ');
        } else {
            anterior = Some(c);
        }
    }
    partes.push(&texto[inicio..]);
    partes
}

/// O silêncio que o último sinal do pedaço pede.
fn pausa_de(pedaco: &str, ritmo: &Ritmo) -> f32 {
    let limpo = pedaco.trim_end();
    if limpo.ends_with('…') || limpo.ends_with("...") {
        return ritmo.reticencia;
    }
    match limpo.chars().last() {
        Some(':' | ';') => ritmo.doispontos,
        Some('—' | '–') => ritmo.travessao,
        Some(',') => ritmo.virgula,
        _ => ritmo.ponto,
    }
}

/// Frase que passa do limite do modelo: quebra na pontuação interna e, se
/// ainda passar, na última palavra que couber.
fn quebrar_frase_longa(frase: &str, limite: usize) -> Vec<String> {
    let mut pedacos = Vec::new();
    for parte in dividir_apos(frase, ",;:—–") {
        let mut parte: Vec<char> = parte.trim().chars().collect();
        while parte.len() > limite {
            let corte = match parte[..limite].iter().rposition(|&c| c == ' ') {
                Some(c) if c > 0 => c,
                _ => limite,
            };
            let (cabe, resto) = parte.split_at(corte);
            pedacos.push(cabe.iter().collect::<String>().trim().to_string());
            parte = resto.iter().collect::<String>().trim().chars().collect();
        }
        if !parte.is_empty() {
            pedacos.push(parte.into_iter().collect());
        }
    }
    pedacos
}

/// Texto em fatias com a pausa de cada uma. Corta na frase e respeita parágrafo.
pub fn fatiar(texto: &str, ritmo: &Ritmo, limite: usize) -> Vec<Fatia> {
    static PARAGRAFO: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\n\s*\n").expect("expressão regular fixa"));
    static TEM_LETRA: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\w").expect("expressão regular fixa"));

    let paragrafos: Vec<&str> = PARAGRAFO
        .split(texto)
        .filter(|p| !p.trim().is_empty())
        .collect();
    let mut saida = Vec::new();

    for (i, paragrafo) in paragrafos.iter().enumerate() {
        let mut pedacos: Vec<String> = Vec::new();
        for frase in dividir_apos(&paragrafo.replace('\n', " "), ".!?…") {
            let frase = frase.trim();
            if frase.is_empty() {
                continue;
            }
            if frase.chars().count() <= limite {
                pedacos.push(frase.to_string());
            } else {
                pedacos.extend(quebrar_frase_longa(frase, limite));
            }
        }

        // Uma aspa ou travessão que sobrou da quebra não tem o que sintetizar:
        // o piper devolve WAV vazio e o módulo de WAV estoura.
        pedacos.retain(|p| TEM_LETRA.is_match(p));

        let total = pedacos.len();
        for (j, pedaco) in pedacos.into_iter().enumerate() {
            let pausa_depois = if j + 1 < total {
                pausa_de(&pedaco, ritmo)
            } else if i + 1 < paragrafos.len() {
                ritmo.paragrafo
            } else {
                0.0
            };
            saida.push(Fatia {
                texto: pedaco,
                pausa_depois,
            });
        }
    }
    saida
}

/// Normaliza e fatia de uma vez. Devolve as fatias e as emendas consertadas.
pub fn preparar(texto: &str, ritmo: &Ritmo, limite: usize) -> (Vec<Fatia>, usize) {
    let (limpo, emendas) = normalizar(texto);
    (fatiar(&limpo, ritmo, limite), emendas)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn textos(f: &[Fatia]) -> Vec<&str> {
        f.iter().map(|x| x.texto.as_str()).collect()
    }

    #[test]
    fn normalizar_abre_emenda_de_frase() {
        let (t, n) =
            normalizar("Acabou a reencarnação.“Sim, disse. \"O que?!?!\"Ei. Era 3.14 e fim.");
        assert_eq!(
            t,
            "Acabou a reencarnação. “Sim, disse. \"O que?!?!\" Ei. Era 3.14 e fim."
        );
        assert_eq!(n, 4);
    }

    #[test]
    fn normalizar_preserva_linha_em_branco_entre_paragrafos() {
        let (t, _) = normalizar("Fim da cena.\n\nSim, disse ele.");
        assert_eq!(t, "Fim da cena.\n\nSim, disse ele.");
    }

    #[test]
    fn ritmos_tem_os_numeros_do_python() {
        let p = ritmo("pausado");
        assert_eq!(
            (
                p.velocidade,
                p.paragrafo,
                p.ponto,
                p.reticencia,
                p.doispontos,
                p.travessao,
                p.virgula
            ),
            (1.0, 0.65, 0.40, 0.50, 0.30, 0.30, 0.18)
        );
        let c = ritmo("calmo");
        assert_eq!(
            (
                c.velocidade,
                c.paragrafo,
                c.ponto,
                c.reticencia,
                c.doispontos,
                c.travessao,
                c.virgula
            ),
            (0.95, 0.85, 0.55, 0.65, 0.40, 0.40, 0.25)
        );
        let o = ritmo("ok");
        assert_eq!(
            (
                o.velocidade,
                o.paragrafo,
                o.ponto,
                o.reticencia,
                o.doispontos,
                o.travessao,
                o.virgula
            ),
            (1.0, 0.10, 0.05, 0.05, 0.05, 0.05, 0.0)
        );
        assert_eq!(ritmo("inexistente"), p);
    }

    #[test]
    fn fatias_e_pausas_por_pontuacao() {
        let r = ritmo("pausado");
        let (f, emendas) = preparar(
            "Primeira frase. Segunda?\nTerceira…\n\nOutro parágrafo! Fim.",
            &r,
            LIMITE,
        );
        assert_eq!(emendas, 2);
        assert_eq!(
            textos(&f),
            [
                "Primeira frase.",
                "Segunda?",
                "Terceira…",
                "Outro parágrafo!",
                "Fim."
            ]
        );
        let pausas: Vec<f32> = f.iter().map(|x| x.pausa_depois).collect();
        assert_eq!(pausas, [0.40, 0.40, 0.65, 0.40, 0.0]);
    }

    #[test]
    fn pausa_de_paragrafo_e_de_sinais_internos() {
        let f = fatiar("Ele disse: vamos — depois.", &ritmo("calmo"), 15);
        assert_eq!(textos(&f), ["Ele disse:", "vamos —", "depois."]);
        let pausas: Vec<f32> = f.iter().map(|x| x.pausa_depois).collect();
        assert_eq!(pausas, [0.40, 0.40, 0.0]);
        let r = ritmo("pausado");
        let f = fatiar("Veja:\n\nSegunda frase. —\n\nFim", &r, LIMITE);
        assert_eq!(textos(&f), ["Veja:", "Segunda frase.", "Fim"]);
        let pausas: Vec<f32> = f.iter().map(|x| x.pausa_depois).collect();
        assert_eq!(pausas, [0.65, 0.65, 0.0]);
    }

    #[test]
    fn frase_longa_quebra_na_pontuacao_interna_e_depois_na_palavra() {
        let r = ritmo("pausado");
        let f = fatiar(
            "um dois, tres quatro; cinco seis sete oito nove dez onze",
            &r,
            20,
        );
        assert_eq!(
            textos(&f),
            [
                "um dois,",
                "tres quatro;",
                "cinco seis sete",
                "oito nove dez onze"
            ]
        );
        let pausas: Vec<f32> = f.iter().map(|x| x.pausa_depois).collect();
        assert_eq!(pausas, [0.18, 0.30, 0.40, 0.0]);
        assert!(f.iter().all(|x| x.texto.chars().count() <= 20));
    }

    #[test]
    fn palavra_maior_que_o_limite_e_cortada() {
        let f = fatiar(&"a".repeat(25), &ritmo("ok"), 10);
        assert_eq!(textos(&f), ["aaaaaaaaaa", "aaaaaaaaaa", "aaaaa"]);
    }

    #[test]
    fn fatia_sem_letra_some() {
        let f = fatiar("Olá. —… Tchau.", &ritmo("pausado"), LIMITE);
        assert_eq!(textos(&f), ["Olá.", "Tchau."]);
        assert!(fatiar("   \n\n  ", &ritmo("ok"), LIMITE).is_empty());
    }

    #[test]
    fn ultimo_paragrafo_sem_letra_deixa_a_pausa_no_anterior() {
        let f = fatiar("Primeiro.\n\n—", &ritmo("pausado"), LIMITE);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].pausa_depois, 0.65);
    }
}
