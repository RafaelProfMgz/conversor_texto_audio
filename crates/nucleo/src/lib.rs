//! Tudo o que não é voz nem tela: onde as coisas moram, extração de texto,
//! pronúncia e prosódia. As duas cascas (`narrar` e `narrar-ui`) e o crate
//! `narrar-voz` dependem só desta API pública.

pub mod caminhos;
pub mod extrair;
pub mod pronuncia;
pub mod prosodia;
