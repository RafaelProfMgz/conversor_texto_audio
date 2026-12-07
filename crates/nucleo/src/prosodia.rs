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
pub const LIMITE: usize = 260;

pub fn ritmo(_nome: &str) -> Ritmo {
    todo!()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fatia {
    pub texto: String,
    pub pausa_depois: f32,
}

/// Normaliza e fatia de uma vez. Devolve as fatias e as emendas consertadas.
pub fn preparar(_texto: &str, _ritmo: &Ritmo, _limite: usize) -> (Vec<Fatia>, usize) {
    todo!()
}
