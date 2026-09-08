"""Narração com o Kokoro, a voz de IA — texto em áudio, offline.

Responsabilidade única: recebe fatias de texto e devolve as amostras de áudio.
Não sabe de arquivo de saída nem de janela; quem chama é que grava e mostra.

Duas decisões valem explicação.

A primeira é a fonetização. O `kokoro-onnx` fonetiza com o `espeakng-loader`,
que vem com o caminho dos dados cravado da máquina onde foi compilado
(`/home/runner/...`) e falha em `phontab` mesmo recebendo o caminho certo. Em
vez de exigir espeak-ng instalado no sistema — que a pessoa que baixa a release
não tem —, aqui se fonetiza com o espeak que o **piper já traz dentro dele** e
entrega o resultado pronto ao kokoro com `is_phonemes=True`. Assim o espeak do
kokoro nunca é inicializado e o app não ganha dependência nova: os 59 fonemas
do trecho de referência batem 100% com o vocabulário do modelo.

A segunda é o ritmo, que fica em `prosodia`: uma chamada de síntese por frase,
com silêncio explícito entre elas. O `sentence_pause` do kokoro não serve
porque só vale entre lotes de 510 fonemas.

O modelo tem 338 MB e não vai no pacote da release: é baixado na primeira vez
que a voz de IA é usada e fica em `vozes/kokoro/`.
"""
import urllib.error
import urllib.request
from pathlib import Path

import numpy as np

from . import caminhos, prosodia

# O modelo e as vozes moram na release do kokoro-onnx, que é o formato ONNX que
# este app usa. Versão fixa: modelo novo pode mudar o vocabulário de fonemas.
BASE = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0"
# Tamanho exato de cada arquivo, medido no download. Serve só para a barra de
# progresso saber o total antes de começar — um valor arredondado faria a barra
# passar de 100%.
ARQUIVOS = {
    "kokoro-v1.0.onnx": (f"{BASE}/kokoro-v1.0.onnx", 325_532_387),
    "voices-v1.0.bin": (f"{BASE}/voices-v1.0.bin", 28_214_398),
}

TEMPO_LIMITE = 30
TAXA = 24_000                       # o kokoro devolve 24 kHz

# A voz do espeak que gera os fonemas. `pt-br` e `pt` são vozes diferentes: a
# brasileira palataliza (`gente` -> ʒˈẽntʃɪ) e vocaliza o l final (`final` ->
# finˈaʊ); a europeia não. Narração em português do Brasil pede a primeira.
ESPEAK_VOZ = "pt-br"

# As três vozes pt-BR do modelo. O resto das 54 é de outro idioma.
VOZES = {
    "alex": "pm_alex",
    "santa": "pm_santa",
    "dora": "pf_dora",
}
VOZ_PADRAO = "alex"


class VozIAError(Exception):
    pass


# -------------------------------------------------------------------- modelo

def pasta() -> Path:
    return caminhos.VOZES / "kokoro"


def caminho(arquivo: str) -> Path:
    return pasta() / arquivo


def instalado() -> bool:
    """Se o modelo já está no disco, inteiro."""
    return all(caminho(n).exists() and caminho(n).stat().st_size > 1_000_000
               for n in ARQUIVOS)


def falta_baixar() -> int:
    """Quantos bytes faltam, somando os arquivos que ainda não estão aqui."""
    return sum(tam for n, (_, tam) in ARQUIVOS.items() if not caminho(n).exists())


def baixar(progresso=None) -> None:
    """Traz o modelo para `vozes/kokoro/`.

    `progresso` recebe (bytes_lidos, bytes_totais) somando os dois arquivos, no
    mesmo contrato que `atualizacao.baixar` usa.
    """
    pasta().mkdir(parents=True, exist_ok=True)
    total = sum(tam for _, tam in ARQUIVOS.values())
    lido = 0

    for nome, (url, _) in ARQUIVOS.items():
        destino = caminho(nome)
        if destino.exists() and destino.stat().st_size > 1_000_000:
            lido += destino.stat().st_size
            if progresso:
                progresso(lido, total)
            continue

        # Baixa para um nome temporário: interromper no meio não pode deixar
        # um modelo truncado que o onnxruntime tentaria carregar depois.
        parcial = destino.with_suffix(destino.suffix + ".parcial")
        req = urllib.request.Request(url, headers={"User-Agent": "narrar-vozes-ia"})
        try:
            with urllib.request.urlopen(req, timeout=TEMPO_LIMITE) as resp:
                with open(parcial, "wb") as saida:
                    while pedaco := resp.read(512 * 1024):
                        saida.write(pedaco)
                        lido += len(pedaco)
                        if progresso:
                            progresso(min(lido, total), total)
        except (urllib.error.URLError, TimeoutError, OSError) as e:
            parcial.unlink(missing_ok=True)
            raise VozIAError(f"não consegui baixar {nome}: {e}") from e
        parcial.replace(destino)


# --------------------------------------------------------------- fonetização

_fonetizador = None


def _fonetizar(texto: str) -> str:
    """Texto em fonemas IPA, pelo espeak que vem dentro do piper."""
    global _fonetizador
    if _fonetizador is None:
        try:
            from piper.phonemize_espeak import EspeakPhonemizer
        except ImportError as e:
            raise VozIAError("piper-tts não instalado — é dele que vem o espeak "
                             "que fonetiza para a voz de IA") from e
        try:
            _fonetizador = EspeakPhonemizer()
        except Exception as e:
            raise VozIAError(f"não consegui iniciar o espeak do piper: {e}") from e

    try:
        frases = _fonetizador.phonemize(ESPEAK_VOZ, texto)
    except Exception as e:
        raise VozIAError(f"a fonetização falhou: {e}") from e
    return " ".join("".join(f) for f in frases).strip()


# --------------------------------------------------------------------- síntese

_modelo = None


def _config_espeak():
    """Aponta o kokoro para um espeak que existe, sem carregar os dados dele.

    O construtor do `Kokoro` monta um tokenizer, e o tokenizer confere onde o
    espeak mora — mesmo que nós nunca o usemos, porque entregamos fonema
    pronto. Deixado por conta dele, o caminho vem do `espeakng-loader` e o
    executável empacotado morre com "data path not exists".

    Então os dois caminhos vêm daqui: os dados são os do piper, que já vão no
    pacote e são um espeak-ng-data de verdade; a biblioteca é a do
    `espeakng-loader`, 648 KB que carregam sem problema. O que não presta nela
    são só os 19 MB de dados, que ficam fora do pacote.
    """
    from kokoro_onnx.config import EspeakConfig

    dados = lib = None
    try:
        from piper.phonemize_espeak import ESPEAK_DATA_DIR
        if Path(ESPEAK_DATA_DIR).exists():
            dados = str(ESPEAK_DATA_DIR)
    except ImportError:
        pass
    try:
        import espeakng_loader
        caminho_lib = Path(espeakng_loader.get_library_path())
        if caminho_lib.exists():
            lib = str(caminho_lib)
    except ImportError:
        pass

    # Faltando um dos dois, devolve None e o kokoro procura o espeak do
    # sistema sozinho — é o que ele já faz de fábrica.
    if not (dados and lib):
        return None
    return EspeakConfig(lib_path=lib, data_path=dados)


def _carregar():
    """Carrega o modelo, reaproveitando entre chamadas."""
    global _modelo
    if _modelo is not None:
        return _modelo

    if not instalado():
        raise VozIAError("o modelo da voz de IA ainda não foi baixado")
    try:
        from kokoro_onnx import Kokoro
    except ImportError as e:
        raise VozIAError("kokoro-onnx não instalado — rode: "
                         "uv pip install -r requirements.txt") from e
    try:
        _modelo = Kokoro(str(caminho("kokoro-v1.0.onnx")),
                         str(caminho("voices-v1.0.bin")),
                         espeak_config=_config_espeak())
    except Exception as e:
        raise VozIAError(f"não consegui carregar o modelo da voz de IA: {e}") from e
    return _modelo


def vozes_disponiveis() -> list[str]:
    return list(VOZES)


def sintetizar(texto: str, voz: str = VOZ_PADRAO, ritmo: str = prosodia.RITMO_PADRAO,
               progresso=None) -> tuple[np.ndarray, int, int]:
    """Fala o texto. Devolve (amostras, taxa, emendas de pontuação consertadas).

    `progresso` recebe (fatia_atual, fatias_totais) — narrar um capítulo leva
    minutos e quem chama precisa poder mostrar onde está.
    """
    if voz not in VOZES:
        raise VozIAError(f"voz '{voz}' não existe na voz de IA "
                         f"(disponíveis: {', '.join(VOZES)})")
    if ritmo not in prosodia.RITMOS:
        raise VozIAError(f"ritmo '{ritmo}' não existe "
                         f"(disponíveis: {', '.join(prosodia.RITMOS)})")

    passo = prosodia.RITMOS[ritmo]
    fatias, emendas = prosodia.preparar(texto, passo)
    if not fatias:
        raise VozIAError("texto vazio — nada para falar")

    modelo = _carregar()
    partes: list[np.ndarray] = []

    for i, (pedaco, silencio) in enumerate(fatias, 1):
        fonemas = _fonetizar(pedaco)
        if not fonemas:
            continue
        try:
            amostras, taxa = modelo.create(fonemas, voice=VOZES[voz],
                                           speed=passo.velocidade,
                                           is_phonemes=True)
        except Exception as e:
            raise VozIAError(f"a síntese falhou na fatia {i}: {e}") from e
        partes.append(np.asarray(amostras, dtype=np.float32).squeeze())
        if silencio > 0:
            partes.append(np.zeros(int(taxa * silencio), dtype=np.float32))
        if progresso:
            progresso(i, len(fatias))

    if not partes:
        raise VozIAError("nada foi sintetizado — o texto não tem fala")
    return np.concatenate(partes), TAXA, emendas
