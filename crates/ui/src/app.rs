//! Estado da janela e o que cada ação faz. O desenho fica em `tela_*.rs`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Instant;

use egui::{Context, Key, Modifiers};
use narrar_nucleo::caminhos::{Config, Formato, Motor, Tema};
use narrar_voz::InfoVoz;

use crate::biblioteca::{self, Indice};
use crate::colisao::{Acao, Item, Passo, Resolvedor};
use crate::formato::{dobrar, ordem_natural, plural};
use crate::mensagens::Aviso;
use crate::servico::Servico;
use crate::tema;
use crate::trabalho::{self, Evento, Nivel, Opcoes, Tarefa, Trabalho};

pub enum Depois {
    Narrar,
    Amostra,
    Baixar,
}

pub enum Dialogo {
    NovaPasta {
        nome: String,
        erro: Option<String>,
    },
    RenomearPasta {
        caminho: PathBuf,
        nome: String,
        erro: Option<String>,
    },
    ApagarPasta {
        caminho: PathBuf,
        dentro: usize,
    },
    ApagarOrigem {
        alvos: Vec<PathBuf>,
    },
    Mover {
        alvos: Vec<PathBuf>,
        destinos: Vec<PathBuf>,
        escolhido: usize,
    },
    Colisao {
        destino: PathBuf,
        com_indice: PathBuf,
        restantes: usize,
        todos: bool,
    },
    ConfirmarModelo {
        motor: Motor,
        bytes: u64,
        depois: Depois,
    },
    Ajustes,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TipoFluxo {
    Narrar,
    Converter,
}

/// A narração antes de começar: onde salvar e o que fazer com arquivos que já existem.
pub struct Fluxo {
    pub tipo: TipoFluxo,
    pub alvos: Vec<PathBuf>,
    pub opcoes: Opcoes,
    pub guardar_texto: bool,
    pub baixar_modelo: bool,
    pub resolvedor: Option<Resolvedor>,
}

pub enum Escolha {
    Destino(Option<PathBuf>),
    Adicionar(Vec<PathBuf>),
}

pub struct App {
    pub(crate) ctx: Context,
    pub(crate) svc: Arc<dyn Servico>,
    pub(crate) cfg: Config,
    cfg_salva: Config,
    pub(crate) reduzir_movimento: bool,
    pub(crate) indice: Indice,
    pub(crate) tamanhos: HashMap<PathBuf, u64>,
    pub(crate) pasta: PathBuf,
    pub(crate) busca: String,
    pub(crate) marcados: HashSet<PathBuf>,
    pub(crate) vozes: Vec<InfoVoz>,
    pub(crate) pronuncia_n: usize,
    pub(crate) guardar_texto: bool,
    pub(crate) ia_pronta: bool,
    pub(crate) ia_falta: u64,
    pub(crate) qwen3_pronta: bool,
    pub(crate) qwen3_falta: u64,
    pub(crate) ffmpeg: bool,
    pub(crate) dialogo: Option<Dialogo>,
    pub(crate) dialogo_novo: bool,
    pub(crate) aviso: Option<Aviso>,
    pub(crate) trabalho: Option<Trabalho>,
    pub(crate) fluxo: Option<Fluxo>,
    pub(crate) escolha_rx: Option<Receiver<Escolha>>,
    pub(crate) ultimo_audio: Option<PathBuf>,
    pub(crate) registro: Vec<(Nivel, String)>,
    pub(crate) registro_aberto: bool,
    tema_aplicado: Option<(Tema, f32)>,
    tinha_foco: bool,
    pub(crate) pedir_foco_busca: bool,
}

impl App {
    pub fn novo(ctx: &Context, svc: Arc<dyn Servico>) -> Self {
        let cfg = svc.config();
        let mut app = App {
            ctx: ctx.clone(),
            cfg_salva: cfg.clone(),
            cfg,
            reduzir_movimento: false,
            indice: Indice::default(),
            tamanhos: HashMap::new(),
            pasta: PathBuf::new(),
            busca: String::new(),
            marcados: HashSet::new(),
            vozes: Vec::new(),
            pronuncia_n: 0,
            guardar_texto: true,
            ia_pronta: false,
            ia_falta: 0,
            qwen3_pronta: false,
            qwen3_falta: 0,
            ffmpeg: true,
            dialogo: None,
            dialogo_novo: false,
            aviso: None,
            trabalho: None,
            fluxo: None,
            escolha_rx: None,
            ultimo_audio: None,
            registro: Vec::new(),
            registro_aberto: false,
            tema_aplicado: None,
            tinha_foco: true,
            pedir_foco_busca: false,
            svc,
        };
        app.atualizar();
        app.aplicar_tema(ctx);
        app.log_inicial();
        app
    }

    fn log_inicial(&mut self) {
        if self.svc.demonstracao() {
            self.log(
                Nivel::Aviso,
                "Modo demonstração: vozes, arquivos e progresso são de mentira.",
            );
        }
        if self.indice.arquivos.is_empty() {
            self.log(
                Nivel::Suave,
                "A biblioteca está vazia. Use “Adicionar” ou solte arquivos na janela.",
            );
        } else {
            self.log(Nivel::Suave, "Marque um ou mais arquivos e clique em Narrar. A marca acompanha você entre pastas e buscas.");
        }
    }

    // ------------------------------------------------------------ estado básico

    pub fn log(&mut self, nivel: Nivel, texto: impl Into<String>) {
        self.registro.push((nivel, texto.into()));
        if self.registro.len() > 600 {
            self.registro.drain(..100);
        }
    }

    pub(crate) fn ocupado(&self) -> bool {
        self.trabalho.is_some() || self.fluxo.is_some() || self.escolha_rx.is_some()
    }

    pub(crate) fn pode_narrar(&self) -> bool {
        !self.ocupado() && !self.marcados.is_empty()
    }

    pub fn atualizar(&mut self) {
        self.indice = Indice::varrer(&self.svc.pastas().entrada);
        self.tamanhos = self
            .indice
            .arquivos
            .iter()
            .map(|a| (a.caminho.clone(), a.bytes))
            .collect();
        self.marcados.retain(|p| self.tamanhos.contains_key(p));
        if !self.indice.tem_pasta(&self.pasta) {
            self.pasta = PathBuf::new();
        }
        self.vozes = self.svc.vozes();
        self.pronuncia_n = self.svc.pronuncia().len();
        self.ffmpeg = self.svc.tem_ffmpeg();
        self.atualizar_modelo();
        self.escolher_vozes_validas();
    }

    pub(crate) fn atualizar_modelo(&mut self) {
        self.ia_pronta = self.svc.modelo_instalado(Motor::Ia);
        self.ia_falta = if self.ia_pronta {
            0
        } else {
            self.svc.modelo_falta_baixar(Motor::Ia)
        };
        self.qwen3_pronta = self.svc.modelo_instalado(Motor::Qwen3);
        self.qwen3_falta = if self.qwen3_pronta {
            0
        } else {
            self.svc.modelo_falta_baixar(Motor::Qwen3)
        };
    }

    pub(crate) fn modelo_pronto(&self, motor: Motor) -> bool {
        match motor {
            Motor::Piper => true,
            Motor::Ia => self.ia_pronta,
            Motor::Qwen3 => self.qwen3_pronta,
        }
    }

    pub(crate) fn modelo_falta(&self, motor: Motor) -> u64 {
        match motor {
            Motor::Piper => 0,
            Motor::Ia => self.ia_falta,
            Motor::Qwen3 => self.qwen3_falta,
        }
    }

    fn escolher_vozes_validas(&mut self) {
        let primeira =
            |v: &[InfoVoz], m: Motor| v.iter().find(|x| x.motor == m).map(|x| x.id.clone());
        if !self
            .vozes
            .iter()
            .any(|v| v.motor == Motor::Piper && v.id == self.cfg.voz)
        {
            if let Some(id) = primeira(&self.vozes, Motor::Piper) {
                self.cfg.voz = id;
            }
        }
        if !self
            .vozes
            .iter()
            .any(|v| v.motor == Motor::Ia && v.id == self.cfg.voz_ia)
        {
            if let Some(id) = primeira(&self.vozes, Motor::Ia) {
                self.cfg.voz_ia = id;
            }
        }
        if !self
            .vozes
            .iter()
            .any(|v| v.motor == Motor::Qwen3 && v.id == self.cfg.voz_qwen3)
        {
            if let Some(id) = primeira(&self.vozes, Motor::Qwen3) {
                self.cfg.voz_qwen3 = id;
            }
        }
    }

    pub(crate) fn vozes_do_motor(&self) -> Vec<&InfoVoz> {
        self.vozes
            .iter()
            .filter(|v| v.motor == self.cfg.engine)
            .collect()
    }

    pub(crate) fn voz_atual(&self) -> &str {
        match self.cfg.engine {
            Motor::Piper => &self.cfg.voz,
            Motor::Ia => &self.cfg.voz_ia,
            Motor::Qwen3 => &self.cfg.voz_qwen3,
        }
    }

    pub(crate) fn pasta_aberta(&self) -> PathBuf {
        self.svc.pastas().entrada.join(&self.pasta)
    }

    pub(crate) fn buscando(&self) -> bool {
        !self.busca.trim().is_empty()
    }

    pub(crate) fn marcados_ordenados(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = self.marcados.iter().cloned().collect();
        v.sort_by(|a, b| {
            ordem_natural(&dobrar(&a.to_string_lossy()), &dobrar(&b.to_string_lossy()))
        });
        v
    }

    pub(crate) fn tamanho_marcado(&self) -> u64 {
        self.marcados
            .iter()
            .filter_map(|p| self.tamanhos.get(p))
            .sum()
    }

    pub(crate) fn entrar(&mut self, rel: PathBuf) {
        self.pasta = rel;
        self.busca.clear();
    }

    fn aplicar_tema(&mut self, ctx: &Context) {
        let atual = (self.cfg.tema, self.cfg.escala_texto);
        if self.tema_aplicado != Some(atual) {
            tema::aplicar(ctx, atual.0, atual.1);
            self.tema_aplicado = Some(atual);
        }
    }

    // ----------------------------------------------------------- a cada quadro

    pub(crate) fn preparar(&mut self, ctx: &Context) {
        self.aplicar_tema(ctx);
        self.bombear();
        let foco = ctx.input(|i| i.focused);
        if foco && !self.tinha_foco && self.trabalho.is_none() {
            self.atualizar();
        }
        self.tinha_foco = foco;
        self.atalhos(ctx);
        self.soltar_arquivos(ctx);
    }

    fn atalhos(&mut self, ctx: &Context) {
        let narrar = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            self.pedir_foco_busca = true;
        }
        if narrar && self.dialogo.is_none() && self.pode_narrar() {
            self.iniciar_narrar();
        }
        if self.dialogo.is_none() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if let Some(t) = &mut self.trabalho {
                t.pedir_cancelamento();
            } else if self.buscando() {
                self.busca.clear();
            }
        }
    }

    fn soltar_arquivos(&mut self, ctx: &Context) {
        let soltos: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !soltos.is_empty() {
            self.copiar_para_biblioteca(&soltos);
        }
    }

    pub(crate) fn fim_do_quadro(&mut self, ctx: &Context) {
        let arrastando = ctx.input(|i| i.pointer.any_down());
        if self.cfg != self.cfg_salva && !arrastando {
            self.cfg.escala_texto = self
                .cfg
                .escala_texto
                .clamp(tema::ESCALA_MIN, tema::ESCALA_MAX);
            if let Err(e) = self.svc.salvar_config(&self.cfg) {
                self.log(
                    Nivel::Aviso,
                    format!("Não consegui salvar as preferências: {e}. Confira se a pasta config/ aceita escrita."),
                );
            }
            self.cfg_salva = self.cfg.clone();
        }
        if self.trabalho.is_some() {
            if self.reduzir_movimento {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(33));
            }
        }
    }

    // ------------------------------------------------------ eventos de fundo

    fn bombear(&mut self) {
        if let Some(rx) = &self.escolha_rx {
            match rx.try_recv() {
                Ok(e) => {
                    self.escolha_rx = None;
                    self.tratar_escolha(e);
                }
                Err(TryRecvError::Disconnected) => {
                    self.escolha_rx = None;
                    self.fluxo = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let mut fim = None;
        let mut eventos = Vec::new();
        if let Some(t) = &self.trabalho {
            loop {
                match t.rx.try_recv() {
                    Ok(e) => eventos.push(e),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        fim = Some((false, 1));
                        break;
                    }
                }
            }
        }
        for e in eventos {
            match e {
                Evento::Linha(n, t) => self.log(n, t),
                Evento::Etapa(texto) => {
                    if let Some(t) = &mut self.trabalho {
                        t.etapa = texto;
                        t.fracao = None;
                        t.detalhe.clear();
                        t.inicio_etapa = Instant::now();
                    }
                }
                Evento::Status(texto) => {
                    if let Some(t) = &mut self.trabalho {
                        t.status = texto;
                    }
                }
                Evento::Andamento { fracao, detalhe } => {
                    if let Some(t) = &mut self.trabalho {
                        t.fracao = fracao;
                        t.detalhe = detalhe;
                    }
                }
                Evento::Audio(p) => self.ultimo_audio = Some(p),
                Evento::Erro(a) => self.aviso = Some(a),
                Evento::Fim { cancelado, erros } => fim = Some((cancelado, erros)),
            }
        }
        if let Some((cancelado, erros)) = fim {
            self.trabalho = None;
            self.atualizar_modelo();
            if cancelado {
                self.log(Nivel::Aviso, "Cancelado.");
            } else if erros > 0 && self.aviso.is_none() {
                self.aviso = Some(Aviso::novo(
                    format!("{} deram erro", plural(erros, "arquivo", "arquivos")),
                    "O resto foi feito normalmente.",
                    "Abra o registro para ver o que aconteceu com cada um.",
                ));
                self.registro_aberto = true;
            }
        }
    }

    fn tratar_escolha(&mut self, e: Escolha) {
        match e {
            Escolha::Adicionar(arquivos) => {
                if !arquivos.is_empty() {
                    self.copiar_para_biblioteca(&arquivos);
                }
            }
            Escolha::Destino(None) => self.fluxo = None,
            Escolha::Destino(Some(caminho)) => self.destino_escolhido(caminho),
        }
    }

    // -------------------------------------------------------------- biblioteca

    pub(crate) fn copiar_para_biblioteca(&mut self, origens: &[PathBuf]) {
        let onde = self.pasta_aberta();
        let c = biblioteca::copiar_para(&onde, origens);
        let curto = self.svc.curto(&onde);
        for p in &c.copiados {
            let nome = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            self.log(Nivel::Ok, format!("copiado para {curto}/: {nome}"));
        }
        for a in &c.avisos {
            self.log(Nivel::Aviso, a.clone());
        }
        if !c.avisos.is_empty() && c.copiados.is_empty() {
            self.aviso = Some(Aviso::novo(
                "Nenhum arquivo foi adicionado",
                c.avisos.first().cloned().unwrap_or_default(),
                "Use arquivos .pdf, .md ou .txt que ainda não estejam na pasta.",
            ));
        }
        self.atualizar();
    }

    pub(crate) fn abrir_seletor_de_arquivos(&mut self, ctx: &Context) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let escolhidos = rfd::FileDialog::new()
                .set_title("Escolha os arquivos para adicionar")
                .add_filter("PDF, Markdown e texto", &["pdf", "md", "markdown", "txt"])
                .pick_files()
                .unwrap_or_default();
            let _ = tx.send(Escolha::Adicionar(escolhidos));
            ctx.request_repaint();
        });
        self.escolha_rx = Some(rx);
    }

    pub(crate) fn criar_pasta(&mut self, nome: &str) -> Result<(), String> {
        let destino = biblioteca::criar_pasta(&self.pasta_aberta(), nome)?;
        self.log(
            Nivel::Ok,
            format!("pasta criada: {}/", self.svc.curto(&destino)),
        );
        self.atualizar();
        Ok(())
    }

    pub(crate) fn renomear_pasta(&mut self, caminho: &Path, nome: &str) -> Result<(), String> {
        let novo = biblioteca::renomear_pasta(caminho, nome)?;
        self.marcados = self
            .marcados
            .iter()
            .map(|p| match p.strip_prefix(caminho) {
                Ok(resto) => novo.join(resto),
                Err(_) => p.clone(),
            })
            .collect();
        let entrada = self.svc.pastas().entrada.clone();
        if let (Ok(antigo), Ok(depois)) =
            (caminho.strip_prefix(&entrada), novo.strip_prefix(&entrada))
        {
            if let Ok(resto) = self.pasta.strip_prefix(antigo) {
                self.pasta = depois.join(resto);
            }
        }
        self.log(
            Nivel::Ok,
            format!("pasta renomeada: {}/", self.svc.curto(&novo)),
        );
        self.atualizar();
        Ok(())
    }

    pub(crate) fn apagar_pasta(&mut self, caminho: &Path) {
        let raiz = self.svc.pastas().entrada.clone();
        match biblioteca::apagar_pasta(&raiz, caminho) {
            Ok(()) => {
                self.marcados.retain(|p| !p.starts_with(caminho));
                self.log(
                    Nivel::Aviso,
                    format!("pasta apagada: {}/", self.svc.curto(caminho)),
                );
            }
            Err(e) => {
                self.aviso = Some(Aviso::novo(
                    "Não consegui apagar a pasta",
                    e,
                    "Confira se algum programa está usando os arquivos dela.",
                ))
            }
        }
        self.atualizar();
    }

    pub(crate) fn mover(&mut self, alvos: &[PathBuf], destino: &Path) {
        let m = biblioteca::mover(alvos, destino);
        for (de, para) in &m.feitos {
            self.marcados.remove(de);
            self.marcados.insert(para.clone());
        }
        if !m.feitos.is_empty() {
            let msg = format!(
                "{} para {}/",
                plural(m.feitos.len(), "arquivo movido", "arquivos movidos"),
                self.svc.curto(destino)
            );
            self.log(Nivel::Ok, msg);
        }
        for a in &m.avisos {
            self.log(Nivel::Aviso, a.clone());
        }
        if let Some(a) = m.avisos.first() {
            self.aviso = Some(Aviso::novo(
                "Alguns arquivos ficaram onde estavam",
                a.clone(),
                "Renomeie o arquivo ou escolha outra pasta.",
            ));
        }
        self.atualizar();
    }

    pub(crate) fn apagar_origem(&mut self, alvos: &[PathBuf]) {
        let (feitos, avisos) = biblioteca::apagar_arquivos(alvos);
        for p in &feitos {
            self.marcados.remove(p);
        }
        if !feitos.is_empty() {
            self.log(
                Nivel::Aviso,
                format!("{} apagado(s) da biblioteca", feitos.len()),
            );
        }
        for a in &avisos {
            self.log(Nivel::Erro, a.clone());
        }
        if let Some(a) = avisos.first() {
            self.aviso = Some(Aviso::novo(
                "Alguns arquivos não foram apagados",
                a.clone(),
                "Confira se estão abertos em outro programa.",
            ));
        }
        self.atualizar();
    }

    pub(crate) fn alternar_marca(&mut self, caminho: &Path) {
        if !self.marcados.remove(caminho) {
            self.marcados.insert(caminho.to_path_buf());
        }
    }

    /// Marca todos os arquivos à vista; se já estão todos marcados, desmarca.
    pub(crate) fn marcar_visiveis(&mut self, visiveis: &[PathBuf]) {
        if visiveis.is_empty() {
            return;
        }
        if visiveis.iter().all(|p| self.marcados.contains(p)) {
            for p in visiveis {
                self.marcados.remove(p);
            }
        } else {
            self.marcados.extend(visiveis.iter().cloned());
        }
    }

    pub(crate) fn abrir_pasta(&mut self, pasta: &Path) {
        let _ = std::fs::create_dir_all(pasta);
        if open::that_detached(pasta).is_err() {
            self.aviso = Some(Aviso::novo(
                "Não consegui abrir a pasta",
                format!("Ela fica em {}", pasta.display()),
                "Abra esse caminho pelo gerenciador de arquivos.",
            ));
        }
    }

    pub(crate) fn tocar_ultimo(&mut self) {
        if let Some(p) = self.ultimo_audio.clone() {
            if !self.svc.tocar(&p) {
                self.aviso = Some(Aviso::novo(
                    "Não consegui tocar o áudio",
                    "Nenhum player respondeu.",
                    "Instale o ffmpeg (que traz o ffplay) ou abra o arquivo pelo gerenciador de arquivos.",
                ));
            }
        }
    }

    // ---------------------------------------------------------------- narração

    fn opcoes(&self) -> Opcoes {
        Opcoes {
            motor: self.cfg.engine,
            voz: self.voz_atual().to_string(),
            ritmo: self.cfg.ritmo.clone(),
            formato: self.cfg.formato,
            qualidade_mp3: self.cfg.qualidade_mp3,
            pronuncia: if self.cfg.aplicar_pronuncia {
                self.svc.pronuncia()
            } else {
                Vec::new()
            },
        }
    }

    fn precisa_baixar(&self) -> bool {
        !self.modelo_pronto(self.cfg.engine)
    }

    pub fn iniciar_narrar(&mut self) {
        if self.ocupado() {
            return;
        }
        if self.marcados.is_empty() {
            self.aviso = Some(Aviso::novo(
                "Nada marcado",
                "Escolha o que narrar na biblioteca.",
                "Marque um ou mais arquivos e tente de novo.",
            ));
            return;
        }
        if self.precisa_baixar() {
            self.dialogo = Some(Dialogo::ConfirmarModelo {
                motor: self.cfg.engine,
                bytes: self.modelo_falta(self.cfg.engine),
                depois: Depois::Narrar,
            });
            self.dialogo_novo = true;
            return;
        }
        self.escolher_destino(TipoFluxo::Narrar, false);
    }

    pub fn iniciar_conversao(&mut self) {
        if self.ocupado() {
            return;
        }
        if self.marcados.is_empty() {
            self.aviso = Some(Aviso::novo(
                "Nada marcado",
                "Escolha o que converter na biblioteca.",
                "Marque um ou mais arquivos e tente de novo.",
            ));
            return;
        }
        self.escolher_destino(TipoFluxo::Converter, false);
    }

    pub fn iniciar_amostra(&mut self, ctx: &Context) {
        if self.ocupado() {
            return;
        }
        if self.precisa_baixar() {
            self.dialogo = Some(Dialogo::ConfirmarModelo {
                motor: self.cfg.engine,
                bytes: self.modelo_falta(self.cfg.engine),
                depois: Depois::Amostra,
            });
            self.dialogo_novo = true;
            return;
        }
        self.comecar(
            ctx,
            Tarefa::Amostra {
                opcoes: self.opcoes(),
                baixar_modelo: false,
            },
        );
    }

    pub fn iniciar_download(&mut self) {
        if self.ocupado() {
            return;
        }
        self.dialogo = Some(Dialogo::ConfirmarModelo {
            motor: self.cfg.engine,
            bytes: self.modelo_falta(self.cfg.engine),
            depois: Depois::Baixar,
        });
        self.dialogo_novo = true;
    }

    pub(crate) fn modelo_confirmado(&mut self, ctx: &Context, depois: Depois, motor: Motor) {
        match depois {
            Depois::Narrar => self.escolher_destino(TipoFluxo::Narrar, true),
            Depois::Amostra => self.comecar(
                ctx,
                Tarefa::Amostra {
                    opcoes: self.opcoes(),
                    baixar_modelo: true,
                },
            ),
            Depois::Baixar => self.comecar(ctx, Tarefa::BaixarModelo(motor)),
        }
    }

    pub(crate) fn comecar(&mut self, ctx: &Context, tarefa: Tarefa) {
        self.aviso = None;
        self.trabalho = Some(trabalho::iniciar(ctx, self.svc.clone(), tarefa));
    }

    fn extensao(&self) -> &'static str {
        match self.cfg.formato {
            Formato::Mp3 => "mp3",
            Formato::Wav => "wav",
        }
    }

    fn escolher_destino(&mut self, tipo: TipoFluxo, baixar_modelo: bool) {
        let alvos = self.marcados_ordenados();
        let (pastas, ext) = (
            self.svc.pastas().clone(),
            if tipo == TipoFluxo::Narrar {
                self.extensao()
            } else {
                "md"
            },
        );
        let inicio = if tipo == TipoFluxo::Narrar {
            pastas.saida.clone()
        } else {
            pastas.texto.clone()
        };
        let _ = std::fs::create_dir_all(&inicio);
        self.fluxo = Some(Fluxo {
            tipo,
            opcoes: self.opcoes(),
            guardar_texto: self.guardar_texto && tipo == TipoFluxo::Narrar,
            baixar_modelo,
            resolvedor: None,
            alvos: alvos.clone(),
        });
        if self.svc.demonstracao() {
            let (tx, rx) = channel();
            let _ = tx.send(Escolha::Destino(Some(if alvos.len() == 1 {
                inicio.join(format!(
                    "{}.{ext}",
                    alvos[0].file_stem().unwrap_or_default().to_string_lossy()
                ))
            } else {
                inicio.clone()
            })));
            self.escolha_rx = Some(rx);
            return;
        }
        let (tx, rx) = channel();
        let (unico, sugestao) = (
            alvos.len() == 1,
            alvos
                .first()
                .and_then(|a| a.file_stem())
                .map(|s| format!("{}.{ext}", s.to_string_lossy()))
                .unwrap_or_default(),
        );
        let titulo = match (tipo, unico) {
            (TipoFluxo::Narrar, true) => "Salvar o áudio como".to_string(),
            (TipoFluxo::Narrar, false) => format!("Onde salvar os {} áudios", alvos.len()),
            (TipoFluxo::Converter, true) => "Salvar o texto como".to_string(),
            (TipoFluxo::Converter, false) => format!("Onde salvar os {} textos", alvos.len()),
        };
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let dialogo = rfd::FileDialog::new()
                .set_title(titulo)
                .set_directory(inicio);
            let escolhido = if unico {
                dialogo.set_file_name(sugestao).save_file()
            } else {
                dialogo.pick_folder()
            };
            let _ = tx.send(Escolha::Destino(escolhido));
            ctx.request_repaint();
        });
        self.escolha_rx = Some(rx);
    }

    fn destino_escolhido(&mut self, caminho: PathBuf) {
        let Some(fluxo) = &mut self.fluxo else { return };
        let ext = if fluxo.tipo == TipoFluxo::Narrar {
            match fluxo.opcoes.formato {
                Formato::Mp3 => "mp3",
                Formato::Wav => "wav",
            }
        } else {
            "md"
        };
        let unico = fluxo.alvos.len() == 1;
        let pasta_texto = self.svc.pastas().texto.clone();
        let itens: Vec<Item> = fluxo
            .alvos
            .iter()
            .map(|a| {
                let radical = a
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                let principal = if unico {
                    caminho.with_extension(ext)
                } else {
                    caminho.join(format!("{radical}.{ext}"))
                };
                let mut saidas = vec![principal];
                if fluxo.guardar_texto {
                    saidas.push(pasta_texto.join(format!("{radical}.md")));
                }
                Item {
                    origem: a.clone(),
                    saidas,
                }
            })
            .collect();
        fluxo.resolvedor = Some(Resolvedor::novo(itens));
        self.seguir_colisoes(None);
    }

    pub(crate) fn seguir_colisoes(&mut self, resposta: Option<(Acao, bool)>) {
        let svc = self.svc.clone();
        let passo = match self.fluxo.as_mut().and_then(|f| f.resolvedor.as_mut()) {
            Some(r) => r.avancar(&*svc, resposta),
            None => return,
        };
        match passo {
            Passo::Perguntar {
                destino,
                com_indice,
                restantes,
            } => {
                self.dialogo = Some(Dialogo::Colisao {
                    destino,
                    com_indice,
                    restantes,
                    todos: false,
                });
                self.dialogo_novo = true;
            }
            Passo::Abortado => {
                self.fluxo = None;
                self.log(Nivel::Suave, "Nada foi gravado.");
            }
            Passo::Pronto(itens) => self.partir(itens),
        }
    }

    fn partir(&mut self, itens: Vec<Item>) {
        let Some(fluxo) = self.fluxo.take() else {
            return;
        };
        let tarefa = match fluxo.tipo {
            TipoFluxo::Narrar => Tarefa::Narrar {
                itens,
                opcoes: fluxo.opcoes,
                baixar_modelo: fluxo.baixar_modelo,
            },
            TipoFluxo::Converter => Tarefa::Converter { itens },
        };
        let ctx = self.ctx.clone();
        self.comecar(&ctx, tarefa);
    }
}
