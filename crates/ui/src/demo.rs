//! Modo demonstração (`NARRAR_DEMO=1`): vozes, arquivos e progresso falsos, numa
//! pasta temporária, para ver e testar a janela sem o núcleo e a voz prontos.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use narrar_nucleo::caminhos::{Config, Motor, Pastas};
use narrar_nucleo::extrair::ExtracaoError;
use narrar_voz::{FalaError, InfoVoz, Pedido, Progresso, Resultado};

use crate::servico::{Extraido, Servico};

const MODELO_IA: u64 = 338_000_000;
const MODELO_QWEN3: u64 = 3_150_230_015;
static CONTADOR: AtomicUsize = AtomicUsize::new(0);

pub fn ativo() -> bool {
    std::env::var("NARRAR_DEMO").is_ok_and(|v| v == "1")
}

pub struct DemoServico {
    pastas: Pastas,
    config: Mutex<Config>,
    ia: AtomicBool,
    qwen3: AtomicBool,
    passo: Duration,
}

impl DemoServico {
    pub fn novo() -> Self {
        let n = CONTADOR.fetch_add(1, Ordering::SeqCst);
        let raiz = std::env::temp_dir().join(format!("narrar-demo-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        let pastas = Pastas::em(&raiz);
        for d in [
            &pastas.entrada,
            &pastas.texto,
            &pastas.saida,
            &pastas.vozes,
            &pastas.config,
        ] {
            let _ = fs::create_dir_all(d);
        }
        preencher(&pastas.entrada);
        Self {
            pastas,
            config: Mutex::new(Config::default()),
            ia: AtomicBool::new(false),
            qwen3: AtomicBool::new(false),
            passo: Duration::from_millis(110),
        }
    }

    /// Sem espera entre os passos, para testes.
    pub fn rapido(mut self) -> Self {
        self.passo = Duration::ZERO;
        self
    }

    pub fn com_tema(self, tema: narrar_nucleo::caminhos::Tema) -> Self {
        self.config.lock().unwrap().tema = tema;
        self
    }

    pub fn com_motor(self, motor: Motor, voz: &str) -> Self {
        {
            let mut c = self.config.lock().unwrap();
            c.engine = motor;
            match motor {
                Motor::Piper => c.voz = voz.into(),
                Motor::Ia => c.voz_ia = voz.into(),
                Motor::Qwen3 => c.voz_qwen3 = voz.into(),
            }
        }
        self
    }

    pub fn raiz(&self) -> &Path {
        &self.pastas.raiz
    }
}

fn paragrafo(i: usize) -> String {
    format!(
        "Capítulo {i}. A chuva caía sobre os telhados da cidade baixa, e ninguém na estalagem \
         ousava falar do que tinha visto na estrada. O velho acendeu o lampião, olhou para a \
         janela e disse que o inverno chegaria cedo naquele ano.\n\n"
    )
}

fn escrever(caminho: PathBuf, kb: usize, ext: &str) {
    if let Some(p) = caminho.parent() {
        let _ = fs::create_dir_all(p);
    }
    let mut corpo = String::new();
    let mut i = 1;
    while corpo.len() < kb * 1024 {
        corpo.push_str(&paragrafo(i));
        i += 1;
    }
    let corpo = if ext == "md" {
        format!(
            "# {}\n\n{corpo}",
            caminho.file_stem().unwrap().to_string_lossy()
        )
    } else {
        corpo
    };
    let _ = fs::write(caminho, corpo);
}

fn preencher(entrada: &Path) {
    let obra = entrada.join("A Árvore do Ciclo Inevitável");
    for n in 1..=14 {
        escrever(obra.join(format!("Capítulo {n:02}.md")), 18 + n * 2, "md");
    }
    escrever(obra.join("Prólogo.md"), 9, "md");
    for (nome, kb) in [
        ("O pescador e a lua.md", 12),
        ("Carta ao irmão.md", 7),
        ("Sete portas.md", 21),
    ] {
        escrever(entrada.join("Contos").join(nome), kb, "md");
    }
    escrever(entrada.join("Notas de aula").join("Aula 1.txt"), 5, "txt");
    escrever(entrada.join("Guia de estudos.pdf"), 140, "pdf");
    escrever(entrada.join("Notas soltas.txt"), 3, "txt");
    escrever(entrada.join("Escaneado.pdf"), 64, "pdf");
}

fn silencio_wav(segundos: f32) -> Vec<u8> {
    let taxa = 16_000u32;
    let amostras = (segundos * taxa as f32) as u32;
    let dados = amostras * 2;
    let mut v = Vec::with_capacity(44 + dados as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + dados).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&taxa.to_le_bytes());
    v.extend_from_slice(&(taxa * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&dados.to_le_bytes());
    v.resize(44 + dados as usize, 0);
    v
}

fn voz(id: &str, nome: &str, motor: Motor, descricao: &str) -> InfoVoz {
    InfoVoz {
        id: id.into(),
        nome: nome.into(),
        motor,
        descricao: descricao.into(),
    }
}

impl Servico for DemoServico {
    fn pastas(&self) -> &Pastas {
        &self.pastas
    }

    fn config(&self) -> Config {
        self.config.lock().unwrap().clone()
    }

    fn salvar_config(&self, config: &Config) -> io::Result<()> {
        *self.config.lock().unwrap() = config.clone();
        Ok(())
    }

    fn pronuncia(&self) -> Vec<(String, String)> {
        vec![
            ("Aeon".into(), "Éon".into()),
            ("Lumen".into(), "Lúmen".into()),
        ]
    }

    fn vozes(&self) -> Vec<InfoVoz> {
        vec![
            voz("faber", "faber", Motor::Piper, "Masculina, grave e calma"),
            voz("cadu", "cadu", Motor::Piper, "Masculina, mais jovem"),
            voz(
                "edresson",
                "edresson",
                Motor::Piper,
                "Masculina, clara e direta",
            ),
            voz("alex", "alex", Motor::Ia, "Masculina, natural e quente"),
            voz("bela", "bela", Motor::Ia, "Feminina, suave"),
            voz(
                "tiago",
                "tiago",
                Motor::Ia,
                "Masculina, narrador de audiolivro",
            ),
            voz("lia", "lia", Motor::Ia, "Feminina, expressiva"),
            voz("clara", "clara", Motor::Qwen3, "Feminina, clara e viva"),
            voz("tomas", "tomas", Motor::Qwen3, "Masculina, de narrador"),
        ]
    }

    fn modelo_instalado(&self, motor: Motor) -> bool {
        match motor {
            Motor::Piper => true,
            Motor::Ia => self.ia.load(Ordering::SeqCst),
            Motor::Qwen3 => self.qwen3.load(Ordering::SeqCst),
        }
    }

    fn modelo_falta_baixar(&self, motor: Motor) -> u64 {
        if self.modelo_instalado(motor) {
            return 0;
        }
        match motor {
            Motor::Piper => 0,
            Motor::Ia => MODELO_IA,
            Motor::Qwen3 => MODELO_QWEN3,
        }
    }

    fn baixar_modelo(
        &self,
        motor: Motor,
        progresso: Progresso,
        cancelar: &AtomicBool,
    ) -> Result<(), FalaError> {
        let (marca, tamanho) = match motor {
            Motor::Piper => return Ok(()),
            Motor::Ia => (&self.ia, MODELO_IA),
            Motor::Qwen3 => (&self.qwen3, MODELO_QWEN3),
        };
        let passos = 40u64;
        for i in 0..=passos {
            if cancelar.load(Ordering::SeqCst) {
                return Err(FalaError::Cancelado);
            }
            progresso((tamanho * i / passos) as usize, tamanho as usize);
            std::thread::sleep(self.passo);
        }
        marca.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn sintetizar(
        &self,
        pedido: &Pedido,
        progresso: Progresso,
        cancelar: &AtomicBool,
    ) -> Result<Resultado, FalaError> {
        if pedido.texto.trim().is_empty() {
            return Err(FalaError::TextoVazio);
        }
        let fatias = 24;
        for i in 0..=fatias {
            if cancelar.load(Ordering::SeqCst) {
                return Err(FalaError::Cancelado);
            }
            progresso(i, fatias);
            std::thread::sleep(self.passo);
        }
        if let Some(p) = pedido.destino.parent() {
            let _ = fs::create_dir_all(p);
        }
        let wav = silencio_wav(0.4);
        fs::write(&pedido.destino, &wav).map_err(|e| FalaError::Outro(e.to_string()))?;
        let palavras = pedido.texto.split_whitespace().count();
        Ok(Resultado {
            arquivo: pedido.destino.clone(),
            segundos: palavras as f32 / 2.5,
            kb: (palavras as u64 * 6) / 10,
            palavras,
            trocas_de_pronuncia: pedido.pronuncia.len() * 3,
            emendas_de_pontuacao: 2,
            virou_wav: false,
        })
    }

    fn extrair(&self, caminho: &Path) -> Result<Extraido, ExtracaoError> {
        if caminho.file_name().is_some_and(|n| n == "Escaneado.pdf") {
            return Err(ExtracaoError::SemTexto);
        }
        let texto = fs::read_to_string(caminho)
            .map_err(|e| ExtracaoError::Leitura(caminho.display().to_string(), e.to_string()))?;
        let palavras = texto.split_whitespace().count();
        let resumo = format!("{palavras} palavras, ~{} min", (palavras / 150).max(1));
        Ok(Extraido { texto, resumo })
    }

    fn tem_ffmpeg(&self) -> bool {
        true
    }

    fn tocar(&self, _arquivo: &Path) -> bool {
        true
    }

    fn com_indice(&self, destino: &Path) -> PathBuf {
        let pai = destino.parent().unwrap_or(Path::new("."));
        let radical = destino
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let ext = destino
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        (1..)
            .map(|n| pai.join(format!("{radical} {n}{ext}")))
            .find(|p| !p.exists())
            .unwrap()
    }

    fn curto(&self, caminho: &Path) -> String {
        caminho
            .strip_prefix(&self.pastas.raiz)
            .unwrap_or(caminho)
            .display()
            .to_string()
    }

    fn demonstracao(&self) -> bool {
        true
    }
}
