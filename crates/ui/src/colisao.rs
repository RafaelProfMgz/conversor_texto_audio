//! Quando o destino já existe: sobrescrever, salvar com índice ou cancelar, com a
//! opção de repetir a resposta nos próximos. É uma máquina de passos para a janela
//! perguntar uma colisão por vez sem travar.

use std::path::PathBuf;

use crate::servico::Servico;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acao {
    Cancelar,
    Sobrescrever,
    Indice,
}

/// Um arquivo de origem e o que será gravado a partir dele (áudio, texto).
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub origem: PathBuf,
    pub saidas: Vec<PathBuf>,
}

#[derive(Debug, PartialEq)]
pub enum Passo {
    Perguntar {
        destino: PathBuf,
        com_indice: PathBuf,
        /// Itens depois deste; zero esconde "fazer o mesmo com os próximos".
        restantes: usize,
    },
    Pronto(Vec<Item>),
    Abortado,
}

pub struct Resolvedor {
    itens: Vec<Item>,
    i: usize,
    j: usize,
    politica: Option<Acao>,
    atual: Vec<PathBuf>,
    plano: Vec<Item>,
}

impl Resolvedor {
    pub fn novo(itens: Vec<Item>) -> Self {
        Self {
            itens,
            i: 0,
            j: 0,
            politica: None,
            atual: Vec::new(),
            plano: Vec::new(),
        }
    }

    /// Anda até a próxima pergunta. `resposta` vale para a pergunta anterior.
    pub fn avancar(&mut self, svc: &dyn Servico, mut resposta: Option<(Acao, bool)>) -> Passo {
        loop {
            if self.i >= self.itens.len() {
                return if self.plano.is_empty() {
                    Passo::Abortado
                } else {
                    Passo::Pronto(std::mem::take(&mut self.plano))
                };
            }
            let item = &self.itens[self.i];
            if self.j >= item.saidas.len() {
                self.plano.push(Item {
                    origem: item.origem.clone(),
                    saidas: std::mem::take(&mut self.atual),
                });
                self.i += 1;
                self.j = 0;
                continue;
            }
            let destino = item.saidas[self.j].clone();
            let acao = if !destino.exists() {
                Some(Acao::Sobrescrever)
            } else if let Some((acao, todos)) = resposta.take() {
                if todos {
                    self.politica = Some(acao);
                }
                Some(acao)
            } else {
                self.politica
            };
            match acao {
                None => {
                    return Passo::Perguntar {
                        com_indice: svc.com_indice(&destino),
                        destino,
                        restantes: self.itens.len() - self.i - 1,
                    }
                }
                Some(Acao::Sobrescrever) => {
                    self.atual.push(destino);
                    self.j += 1;
                }
                Some(Acao::Indice) => {
                    self.atual.push(svc.com_indice(&destino));
                    self.j += 1;
                }
                Some(Acao::Cancelar) => {
                    if self.politica == Some(Acao::Cancelar) {
                        return Passo::Abortado;
                    }
                    self.atual.clear();
                    self.i += 1;
                    self.j = 0;
                }
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::demo::DemoServico;
    use std::fs;

    fn item(dir: &std::path::Path, nome: &str, existe: bool) -> Item {
        let saida = dir.join(nome);
        if existe {
            fs::write(&saida, "x").unwrap();
        }
        Item {
            origem: dir.join("origem.txt"),
            saidas: vec![saida],
        }
    }

    fn dir(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("narrar-colisao-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn sem_colisao_vai_direto() {
        let svc = DemoServico::novo();
        let d = dir("livre");
        let mut r = Resolvedor::novo(vec![item(&d, "a.mp3", false)]);
        assert!(matches!(r.avancar(&svc, None), Passo::Pronto(p) if p.len() == 1));
    }

    #[test]
    fn para_todos_nao_pergunta_de_novo() {
        let svc = DemoServico::novo();
        let d = dir("todos");
        let mut r = Resolvedor::novo(vec![item(&d, "a.mp3", true), item(&d, "b.mp3", true)]);
        let Passo::Perguntar { restantes, .. } = r.avancar(&svc, None) else {
            panic!()
        };
        assert_eq!(restantes, 1);
        let Passo::Pronto(plano) = r.avancar(&svc, Some((Acao::Sobrescrever, true))) else {
            panic!()
        };
        assert_eq!(plano.len(), 2);
        assert_eq!(plano[1].saidas[0], d.join("b.mp3"));
    }

    #[test]
    fn cancelar_um_pula_so_ele() {
        let svc = DemoServico::novo();
        let d = dir("pula");
        let mut r = Resolvedor::novo(vec![item(&d, "a.mp3", true), item(&d, "b.mp3", false)]);
        r.avancar(&svc, None);
        let Passo::Pronto(plano) = r.avancar(&svc, Some((Acao::Cancelar, false))) else {
            panic!()
        };
        assert_eq!(plano.len(), 1);
        assert_eq!(plano[0].saidas[0], d.join("b.mp3"));
    }

    #[test]
    fn cancelar_para_todos_aborta() {
        let svc = DemoServico::novo();
        let d = dir("aborta");
        let mut r = Resolvedor::novo(vec![item(&d, "a.mp3", true), item(&d, "b.mp3", false)]);
        r.avancar(&svc, None);
        assert_eq!(
            r.avancar(&svc, Some((Acao::Cancelar, true))),
            Passo::Abortado
        );
    }

    #[test]
    fn indice_nao_sobrescreve() {
        let svc = DemoServico::novo();
        let d = dir("indice");
        let mut r = Resolvedor::novo(vec![item(&d, "a.mp3", true)]);
        r.avancar(&svc, None);
        let Passo::Pronto(plano) = r.avancar(&svc, Some((Acao::Indice, false))) else {
            panic!()
        };
        assert_ne!(plano[0].saidas[0], d.join("a.mp3"));
    }
}
