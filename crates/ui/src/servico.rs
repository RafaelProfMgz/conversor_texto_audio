//! Tudo o que a janela pede aos outros crates passa por aqui. A versão real chama
//! `narrar-nucleo` e `narrar-voz`; a de demonstração (`demo.rs`) responde com dados
//! falsos para a tela poder ser vista e testada sem eles.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use narrar_nucleo::caminhos::{self, Config, Motor, Pastas};
use narrar_nucleo::extrair::{self, ExtracaoError};
use narrar_voz::{FalaError, InfoVoz, Pedido, Progresso, Resultado};

pub struct Extraido {
    pub texto: String,
    pub resumo: String,
}

pub trait Servico: Send + Sync {
    fn pastas(&self) -> &Pastas;
    fn config(&self) -> Config;
    fn salvar_config(&self, config: &Config) -> io::Result<()>;
    fn pronuncia(&self) -> Vec<(String, String)>;
    fn vozes(&self) -> Vec<InfoVoz>;
    fn modelo_instalado(&self, motor: Motor) -> bool;
    fn modelo_falta_baixar(&self, motor: Motor) -> u64;
    fn baixar_modelo(
        &self,
        motor: Motor,
        progresso: Progresso,
        cancelar: &AtomicBool,
    ) -> Result<(), FalaError>;
    fn sintetizar(
        &self,
        pedido: &Pedido,
        progresso: Progresso,
        cancelar: &AtomicBool,
    ) -> Result<Resultado, FalaError>;
    fn extrair(&self, caminho: &Path) -> Result<Extraido, ExtracaoError>;
    fn tem_ffmpeg(&self) -> bool;
    fn tocar(&self, arquivo: &Path) -> bool;
    fn com_indice(&self, destino: &Path) -> PathBuf;
    fn curto(&self, caminho: &Path) -> String;
    fn demonstracao(&self) -> bool {
        false
    }
}

pub struct ServicoReal {
    pastas: Pastas,
}

impl ServicoReal {
    pub fn novo() -> io::Result<Self> {
        let pastas = Pastas::descobrir();
        pastas.garantir()?;
        Ok(Self { pastas })
    }
}

impl Servico for ServicoReal {
    fn pastas(&self) -> &Pastas {
        &self.pastas
    }

    fn config(&self) -> Config {
        self.pastas.config()
    }

    fn salvar_config(&self, config: &Config) -> io::Result<()> {
        self.pastas.salvar_config(config)
    }

    fn pronuncia(&self) -> Vec<(String, String)> {
        self.pastas.pronuncia()
    }

    fn vozes(&self) -> Vec<InfoVoz> {
        narrar_voz::vozes(&self.pastas)
    }

    fn modelo_instalado(&self, motor: Motor) -> bool {
        match motor {
            Motor::Piper => true,
            Motor::Ia => narrar_voz::ia_instalada(&self.pastas),
            Motor::Qwen3 => narrar_voz::qwen3_instalada(&self.pastas),
        }
    }

    fn modelo_falta_baixar(&self, motor: Motor) -> u64 {
        match motor {
            Motor::Piper => 0,
            Motor::Ia => narrar_voz::ia_falta_baixar(&self.pastas),
            Motor::Qwen3 => narrar_voz::qwen3_falta_baixar(&self.pastas),
        }
    }

    fn baixar_modelo(
        &self,
        motor: Motor,
        progresso: Progresso,
        cancelar: &AtomicBool,
    ) -> Result<(), FalaError> {
        match motor {
            Motor::Piper => Ok(()),
            Motor::Ia => narrar_voz::baixar_ia(&self.pastas, progresso, cancelar),
            Motor::Qwen3 => narrar_voz::baixar_qwen3(&self.pastas, progresso, cancelar),
        }
    }

    fn sintetizar(
        &self,
        pedido: &Pedido,
        progresso: Progresso,
        cancelar: &AtomicBool,
    ) -> Result<Resultado, FalaError> {
        narrar_voz::sintetizar(&self.pastas, pedido, progresso, cancelar)
    }

    fn extrair(&self, caminho: &Path) -> Result<Extraido, ExtracaoError> {
        let texto = extrair::de_arquivo(caminho, true)?;
        let resumo = extrair::resumo(&texto);
        Ok(Extraido { texto, resumo })
    }

    fn tem_ffmpeg(&self) -> bool {
        narrar_voz::tem_ffmpeg()
    }

    fn tocar(&self, arquivo: &Path) -> bool {
        narrar_voz::tocar(arquivo)
    }

    fn com_indice(&self, destino: &Path) -> PathBuf {
        caminhos::com_indice(destino)
    }

    fn curto(&self, caminho: &Path) -> String {
        self.pastas.curto(caminho)
    }
}
