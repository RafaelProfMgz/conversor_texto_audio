"""Onde as coisas moram e o que está configurado.

Único lugar do app que sabe de caminho e de arquivo de configuração. Os outros
módulos pedem aqui em vez de montar caminho na mão.
"""
import json
from pathlib import Path

from . import plataforma

# Ao lado do executável quando congelado; a raiz do projeto quando rodando do fonte.
RAIZ = plataforma.pasta_do_app()

ENTRADA = RAIZ / "entrada"   # PDFs, .md e .txt que você quer ouvir
TEXTO = RAIZ / "texto"       # o texto limpo que saiu da extração
SAIDA = RAIZ / "saida"       # os .mp3 prontos
VOZES = RAIZ / "vozes"       # os modelos do Piper e, em kokoro/, o da voz de IA
CONFIG = RAIZ / "config"

PADRAO = {
    # O piper segue sendo o padrão: é o que já funciona, é rápido e não depende
    # de baixar nada. A voz de IA entra quando a pessoa escolher.
    "engine": "piper",
    "voz": "faber",                  # voz do piper
    "voz_ia": "alex",                # voz do kokoro; nomes não se misturam
    "ritmo": "pausado",              # só a voz de IA usa
    "qualidade_mp3": 4,
    "formato": "mp3",
    "aplicar_pronuncia": True,
    "verificar_atualizacao": True,   # procurar versão nova ao abrir o app
}


def config() -> dict:
    """Config do app, com os valores padrão preenchendo o que faltar."""
    arq = CONFIG / "config.json"
    dados = dict(PADRAO)
    if arq.exists():
        dados.update(json.loads(arq.read_text(encoding="utf-8")))
    return dados


def salvar_config(dados: dict) -> None:
    CONFIG.mkdir(exist_ok=True)
    (CONFIG / "config.json").write_text(
        json.dumps(dados, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


PRONUNCIA_PADRAO = {
    "MCP": "eme cê pê",
    "CSV": "cê ésse vê",
    "PDF": "pê dê éfe",
}


def pronuncia() -> dict[str, str]:
    """Tabela de substituição aplicada antes de falar.

    Serve para nome próprio que a voz pt-BR erra: a chave é como está escrito no
    texto, o valor é como deve ser falado.
    """
    arq = CONFIG / "pronuncia.json"
    if not arq.exists():                    # primeira execução: cria um exemplo
        CONFIG.mkdir(parents=True, exist_ok=True)
        arq.write_text(json.dumps(PRONUNCIA_PADRAO, ensure_ascii=False, indent=2) + "\n",
                       encoding="utf-8")
        return dict(PRONUNCIA_PADRAO)
    try:
        return json.loads(arq.read_text(encoding="utf-8"))
    except json.JSONDecodeError:
        return {}


def vozes_embutidas() -> Path:
    """A pasta de vozes que veio dentro do executável, se houver."""
    return plataforma.recursos_embutidos() / "vozes"


def pastas_de_vozes() -> list[Path]:
    """Onde procurar modelo de voz: ao lado do app e dentro do executável."""
    locais = [VOZES]
    embutida = vozes_embutidas()
    if embutida != VOZES and embutida.exists():
        locais.append(embutida)
    return locais


def vozes_instaladas() -> list[str]:
    """Nomes curtos das vozes disponíveis, ex.: ['cadu', 'faber', 'jeff']."""
    nomes = []
    for pasta in pastas_de_vozes():
        for m in sorted(pasta.glob("pt_BR-*.onnx")):
            curto = m.stem.replace("pt_BR-", "").replace("-medium", "").replace("-low", "")
            if curto not in nomes:
                nomes.append(curto)
    return sorted(nomes)


def modelo_da_voz(voz: str) -> Path | None:
    """Caminho do .onnx de uma voz, ou None se ela não está instalada."""
    for pasta in pastas_de_vozes():
        for m in sorted(pasta.glob(f"pt_BR-{voz}-*.onnx")):
            return m
    return None


# Quantos nomes tentar antes de desistir. Chegar aqui significa milhares de
# arquivos com o mesmo nome — é bug, não uso normal.
LIMITE_DE_INDICE = 9999


def com_indice(destino: Path) -> Path:
    """O primeiro nome livre na sequência: `voz.mp3`, `voz 1.mp3`, `voz 2.mp3`.

    O índice entra antes da extensão, não depois, para o arquivo continuar
    tocando com dois cliques. Devolve o próprio caminho quando ele está livre.
    """
    destino = Path(destino)
    if not destino.exists():
        return destino
    for n in range(1, LIMITE_DE_INDICE + 1):
        candidato = destino.with_name(f"{destino.stem} {n}{destino.suffix}")
        if not candidato.exists():
            return candidato
    raise OSError(f"não achei nome livre para {destino.name}")


def garantir_pastas() -> None:
    for p in (ENTRADA, TEXTO, SAIDA, VOZES, CONFIG):
        p.mkdir(exist_ok=True)
