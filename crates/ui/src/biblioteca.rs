//! A biblioteca é a pasta `entrada/`: índice dela na memória e as operações de arquivo.
//! Não conhece tela. O índice é refeito depois de cada operação e quando a janela
//! volta a ter foco, então a busca e a contagem de cada pasta não tocam o disco.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use narrar_nucleo::extrair;

use crate::formato::{dobrar, ordem_natural};

#[derive(Debug, Clone)]
pub struct Arquivo {
    pub caminho: PathBuf,
    /// Relativo à `entrada/`.
    pub rel: PathBuf,
    pub nome: String,
    pub chave: String,
    pub bytes: u64,
}

#[derive(Debug, Clone)]
pub struct Pasta {
    pub caminho: PathBuf,
    pub rel: PathBuf,
    pub nome: String,
    pub chave: String,
    /// Narráveis dentro dela, subpastas incluídas.
    pub arquivos: usize,
}

#[derive(Debug, Default, Clone)]
pub struct Indice {
    pub raiz: PathBuf,
    pub arquivos: Vec<Arquivo>,
    pub pastas: Vec<Pasta>,
}

impl Indice {
    pub fn varrer(raiz: &Path) -> Self {
        let mut indice = Indice {
            raiz: raiz.to_path_buf(),
            ..Default::default()
        };
        let mut contagem: HashMap<PathBuf, usize> = HashMap::new();
        let mut pilha = vec![raiz.to_path_buf()];
        while let Some(dir) = pilha.pop() {
            let Ok(entradas) = fs::read_dir(&dir) else {
                continue;
            };
            for e in entradas.flatten() {
                let caminho = e.path();
                let Ok(tipo) = e.file_type() else { continue };
                let nome = e.file_name().to_string_lossy().into_owned();
                if nome.starts_with('.') {
                    continue;
                }
                let rel = caminho.strip_prefix(raiz).unwrap_or(&caminho).to_path_buf();
                if tipo.is_dir() {
                    pilha.push(caminho.clone());
                    indice.pastas.push(Pasta {
                        chave: dobrar(&nome),
                        caminho,
                        rel,
                        nome,
                        arquivos: 0,
                    });
                } else {
                    let meta = if tipo.is_symlink() {
                        fs::metadata(&caminho)
                    } else {
                        e.metadata()
                    };
                    let Ok(meta) = meta else { continue };
                    if !meta.is_file() || !extrair::suportado(&caminho) {
                        continue;
                    }
                    for pai in rel.ancestors().skip(1) {
                        if !pai.as_os_str().is_empty() {
                            *contagem.entry(pai.to_path_buf()).or_default() += 1;
                        }
                    }
                    indice.arquivos.push(Arquivo {
                        chave: dobrar(&nome),
                        caminho,
                        rel,
                        nome,
                        bytes: meta.len(),
                    });
                }
            }
        }
        for p in &mut indice.pastas {
            p.arquivos = contagem.get(&p.rel).copied().unwrap_or(0);
        }
        indice
            .pastas
            .sort_by(|a, b| ordem_natural(&a.chave, &b.chave));
        indice
            .arquivos
            .sort_by(|a, b| ordem_natural(&a.chave, &b.chave));
        indice
    }

    /// Filhos diretos de `rel` (`""` é a raiz).
    pub fn conteudo(&self, rel: &Path) -> (Vec<&Pasta>, Vec<&Arquivo>) {
        let pastas = self
            .pastas
            .iter()
            .filter(|p| p.rel.parent() == Some(rel))
            .collect();
        let arquivos = self
            .arquivos
            .iter()
            .filter(|a| a.rel.parent() == Some(rel))
            .collect();
        (pastas, arquivos)
    }

    /// Busca em toda a biblioteca, ignorando maiúsculas e acentos.
    pub fn buscar(&self, termo: &str) -> Vec<&Arquivo> {
        let termo = dobrar(termo.trim());
        if termo.is_empty() {
            return Vec::new();
        }
        let mut achados: Vec<&Arquivo> = self
            .arquivos
            .iter()
            .filter(|a| a.chave.contains(&termo))
            .collect();
        achados.sort_by(|a, b| {
            ordem_natural(
                &dobrar(&a.rel.to_string_lossy()),
                &dobrar(&b.rel.to_string_lossy()),
            )
        });
        achados
    }

    pub fn tem_pasta(&self, rel: &Path) -> bool {
        rel.as_os_str().is_empty() || self.pastas.iter().any(|p| p.rel == rel)
    }

    /// A raiz e todas as subpastas, para escolher um destino.
    pub fn destinos(&self) -> Vec<PathBuf> {
        let mut v = vec![self.raiz.clone()];
        let mut resto: Vec<&Pasta> = self.pastas.iter().collect();
        resto.sort_by(|a, b| {
            ordem_natural(
                &dobrar(&a.rel.to_string_lossy()),
                &dobrar(&b.rel.to_string_lossy()),
            )
        });
        v.extend(resto.into_iter().map(|p| p.caminho.clone()));
        v
    }
}

/// Valida o nome digitado para uma pasta.
pub fn nome_de_pasta(bruto: &str) -> Result<String, String> {
    let nome = bruto.trim().trim_matches(['/', '\\']).trim();
    if nome.is_empty() {
        return Err("Escreva um nome para a pasta.".into());
    }
    if nome == "." || nome == ".." || nome.contains(['/', '\\', '\0']) {
        return Err("Esse nome não serve. Não use / nem \\.".into());
    }
    Ok(nome.to_string())
}

pub fn criar_pasta(onde: &Path, nome: &str) -> Result<PathBuf, String> {
    let nome = nome_de_pasta(nome)?;
    let destino = onde.join(&nome);
    if destino.exists() {
        return Err(format!("Já existe “{nome}” aqui. Escolha outro nome."));
    }
    fs::create_dir_all(&destino).map_err(|e| format!("Não consegui criar a pasta: {e}"))?;
    Ok(destino)
}

pub fn renomear_pasta(caminho: &Path, nome: &str) -> Result<PathBuf, String> {
    let nome = nome_de_pasta(nome)?;
    let destino = caminho.with_file_name(&nome);
    if destino == caminho {
        return Ok(destino);
    }
    if destino.exists() {
        return Err(format!("Já existe “{nome}” aqui. Escolha outro nome."));
    }
    fs::rename(caminho, &destino).map_err(|e| format!("Não consegui renomear: {e}"))?;
    Ok(destino)
}

/// Só apaga pastas dentro da biblioteca; a própria `entrada/` nunca.
pub fn apagar_pasta(raiz: &Path, caminho: &Path) -> Result<(), String> {
    if caminho == raiz || !caminho.starts_with(raiz) {
        return Err("Essa pasta não fica dentro da biblioteca.".into());
    }
    fs::remove_dir_all(caminho).map_err(|e| format!("Não consegui apagar a pasta: {e}"))
}

#[derive(Debug, Default)]
pub struct Movimento {
    pub feitos: Vec<(PathBuf, PathBuf)>,
    pub avisos: Vec<String>,
}

pub fn mover(arquivos: &[PathBuf], destino: &Path) -> Movimento {
    let mut m = Movimento::default();
    for origem in arquivos {
        if origem.parent() == Some(destino) {
            continue;
        }
        let Some(nome) = origem.file_name() else {
            continue;
        };
        let alvo = destino.join(nome);
        let nome = nome.to_string_lossy();
        if alvo.exists() {
            m.avisos
                .push(format!("Já existe “{nome}” na pasta de destino; não movi."));
            continue;
        }
        let r = fs::rename(origem, &alvo)
            .or_else(|_| fs::copy(origem, &alvo).and_then(|_| fs::remove_file(origem)));
        match r {
            Ok(()) => m.feitos.push((origem.clone(), alvo)),
            Err(e) => m.avisos.push(format!("Não consegui mover “{nome}”: {e}")),
        }
    }
    m
}

pub fn apagar_arquivos(arquivos: &[PathBuf]) -> (Vec<PathBuf>, Vec<String>) {
    let (mut feitos, mut avisos) = (Vec::new(), Vec::new());
    for a in arquivos {
        match fs::remove_file(a) {
            Ok(()) => feitos.push(a.clone()),
            Err(e) => avisos.push(format!("Não consegui apagar “{}”: {e}", a.display())),
        }
    }
    (feitos, avisos)
}

#[derive(Debug, Default)]
pub struct Copia {
    pub copiados: Vec<PathBuf>,
    pub avisos: Vec<String>,
}

/// Copia arquivos de fora para `onde`; não sobrescreve nem aceita formato que o app não lê.
pub fn copiar_para(onde: &Path, origens: &[PathBuf]) -> Copia {
    let mut c = Copia::default();
    if let Err(e) = fs::create_dir_all(onde) {
        c.avisos
            .push(format!("Não consegui abrir a pasta de destino: {e}"));
        return c;
    }
    for origem in origens {
        let Some(nome) = origem.file_name() else {
            continue;
        };
        let nome = nome.to_string_lossy().into_owned();
        if !extrair::suportado(origem) {
            c.avisos.push(format!(
                "“{nome}” não é PDF, Markdown nem texto; deixei de fora."
            ));
            continue;
        }
        let destino = onde.join(&nome);
        if destino.exists() {
            c.avisos
                .push(format!("Já existe “{nome}” nessa pasta; não copiei."));
            continue;
        }
        match fs::copy(origem, &destino) {
            Ok(_) => c.copiados.push(destino),
            Err(e) => c.avisos.push(format!("Não consegui copiar “{nome}”: {e}")),
        }
    }
    c
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta_de_teste(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("narrar-ui-teste-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn escrever(p: &Path, texto: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, texto).unwrap();
    }

    #[test]
    fn indice_lista_busca_e_conta() {
        let r = pasta_de_teste("indice");
        escrever(&r.join("solto.txt"), "a");
        escrever(&r.join("Obra/Capítulo 2.md"), "b");
        escrever(&r.join("Obra/Capítulo 10.md"), "c");
        escrever(&r.join("Obra/Parte/x.pdf"), "d");
        escrever(&r.join("Obra/ignorar.png"), "e");
        let i = Indice::varrer(&r);
        let (pastas, arquivos) = i.conteudo(Path::new(""));
        assert_eq!(pastas.len(), 1);
        assert_eq!(pastas[0].arquivos, 3);
        assert_eq!(arquivos.len(), 1);
        let (_, obra) = i.conteudo(Path::new("Obra"));
        let nomes: Vec<_> = obra.iter().map(|a| a.nome.as_str()).collect();
        assert_eq!(nomes, ["Capítulo 2.md", "Capítulo 10.md"]);
        assert_eq!(i.buscar("capitulo").len(), 2);
        assert_eq!(i.buscar("X.PDF").len(), 1);
        assert!(i.buscar("   ").is_empty());
        let _ = fs::remove_dir_all(&r);
    }

    #[test]
    fn operacoes_de_pasta_e_arquivo() {
        let r = pasta_de_teste("ops");
        let a = criar_pasta(&r, " Contos ").unwrap();
        assert!(criar_pasta(&r, "Contos").is_err());
        assert!(criar_pasta(&r, "a/b").is_err());
        assert!(nome_de_pasta("..").is_err());
        let b = renomear_pasta(&a, "Novelas").unwrap();
        assert!(b.is_dir());
        escrever(&r.join("um.txt"), "1");
        let m = mover(&[r.join("um.txt")], &b);
        assert_eq!(m.feitos.len(), 1);
        assert!(b.join("um.txt").is_file());
        escrever(&r.join("um.txt"), "1");
        assert_eq!(mover(&[r.join("um.txt")], &b).avisos.len(), 1);
        let c = copiar_para(&r, &[b.join("um.txt"), r.join("img.png")]);
        assert_eq!(c.avisos.len(), 2);
        assert!(apagar_pasta(&r, &r).is_err());
        assert!(apagar_pasta(&r, Path::new("/tmp")).is_err());
        apagar_pasta(&r, &b).unwrap();
        assert!(!b.exists());
        let _ = fs::remove_dir_all(&r);
    }
}
