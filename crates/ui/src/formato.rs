//! Textos curtos de tamanho, tempo e plural, no jeito brasileiro (vírgula decimal).

pub fn tamanho(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.0} KB", b / KB)
    } else if b < KB * KB * KB {
        virgula(format!("{:.1} MB", b / (KB * KB)))
    } else {
        virgula(format!("{:.2} GB", b / (KB * KB * KB)))
    }
}

/// O nome que a janela dá a cada motor.
pub fn nome_do_motor(motor: narrar_nucleo::caminhos::Motor) -> &'static str {
    use narrar_nucleo::caminhos::Motor;
    match motor {
        Motor::Piper => "Rápida",
        Motor::Ia => "Natural",
        Motor::Qwen3 => "Expressiva",
    }
}

pub fn megabytes(bytes: u64) -> String {
    format!("{} MB", (bytes as f64 / 1_000_000.0).round() as u64)
}

fn virgula(s: String) -> String {
    s.replace('.', ",")
}

pub fn duracao(segundos: f32) -> String {
    let s = segundos.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// "faltam ~2 min 10 s". Abaixo de 5 s não vale a precisão.
pub fn restante(segundos: f32) -> String {
    let s = segundos.max(0.0).round() as u64;
    if s < 5 {
        return "quase pronto".into();
    }
    if s < 60 {
        return format!("faltam ~{s} s");
    }
    let min = s / 60;
    if min < 60 {
        return format!("faltam ~{min} min {:02} s", s % 60);
    }
    format!("faltam ~{} h {:02} min", min / 60, min % 60)
}

pub fn plural(n: usize, singular: &str, plural: &str) -> String {
    format!("{n} {}", if n == 1 { singular } else { plural })
}

/// Minúsculas e sem acento, para a busca achar "capitulo" em "Capítulo".
pub fn dobrar(texto: &str) -> String {
    texto
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            outro => outro,
        })
        .collect()
}

/// Ordem "natural": `cap 2` vem antes de `cap 10`.
pub fn ordem_natural(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ia = a.chars().peekable();
    let mut ib = b.chars().peekable();
    loop {
        match (ia.peek().copied(), ib.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let na = numero(&mut ia);
                let nb = numero(&mut ib);
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                ia.next();
                ib.next();
            }
        }
    }
}

fn numero(it: &mut std::iter::Peekable<std::str::Chars>) -> String {
    let mut s = String::new();
    while let Some(&c) = it.peek() {
        if !c.is_ascii_digit() {
            break;
        }
        s.push(c);
        it.next();
    }
    s
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tamanhos() {
        assert_eq!(tamanho(900), "900 B");
        assert_eq!(tamanho(2048), "2 KB");
        assert_eq!(tamanho(1_500_000), "1,4 MB");
    }

    #[test]
    fn ordem() {
        let mut v = vec!["cap 10", "cap 2", "cap 1"];
        v.sort_by(|a, b| ordem_natural(a, b));
        assert_eq!(v, ["cap 1", "cap 2", "cap 10"]);
    }

    #[test]
    fn dobra() {
        assert_eq!(dobrar("Capítulo Ação"), "capitulo acao");
    }

    #[test]
    fn restantes() {
        assert_eq!(restante(2.0), "quase pronto");
        assert_eq!(restante(130.0), "faltam ~2 min 10 s");
    }
}
