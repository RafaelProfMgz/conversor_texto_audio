"""Consertar a pontuação do texto e cortá-lo em pedaços com pausa própria.

Responsabilidade única: entra texto corrido, sai uma lista de (pedaço, quanto
silêncio vem depois). Não sabe de voz, de engine nem de arquivo.

Existe por dois problemas medidos nos capítulos deste projeto:

O primeiro é de texto. A extração de PDF e de markdown emenda a frase seguinte
sem espaço — `reencarnação.“Sim`, `"O que?!?!"Ei`. Nos oito capítulos de
`texto/` isso acontece em 53% das fronteiras de frase, 2.112 no total. Sem o
espaço nenhuma engine enxerga o fim da frase e lê tudo de enfiada.

O segundo é de ritmo. Nenhuma engine testada faz pausa de leitor por conta
própria: o piper lê a 191 palavras por minuto e o kokoro a 189, quando narração
de audiolivro vive entre 150 e 160. O `kokoro-onnx` tem `sentence_pause`, mas
ele só vale entre lotes de 510 fonemas — não tem relação com frase, e mexer
nele muda 0,4 s num trecho de 30 s. Quem tem de decidir a pausa é este módulo:
uma chamada de síntese por frase, com silêncio explícito entre elas.
"""
import re
from dataclasses import dataclass, field

# Pontuação de fim de frase colada na palavra seguinte. A aspa de fechamento
# fica com a frase que termina; a de abertura vai com a que começa.
_COLADO = re.compile(r'([.!?…]+)(["”’»]?)\s*(?=[A-ZÀ-Ú“«"])')

_FIM_DE_FRASE = re.compile(r"(?<=[.!?…])\s+")
_INTERNO = re.compile(r"(?<=[,;:—–])\s+")
_PARAGRAFO = re.compile(r"\n\s*\n")
_TEM_LETRA = re.compile(r"\w", re.UNICODE)

# O kokoro corta em 510 fonemas. Uma fatia de texto rende mais fonema do que
# caractere, então 260 deixa margem folgada e ainda cabe uma frase inteira.
LIMITE = 260


@dataclass(frozen=True)
class Ritmo:
    """Quanto silêncio cada sinal de pontuação pede, em segundos.

    `velocidade` multiplica a fala da engine: abaixo de 1 ela fala mais devagar.
    """
    velocidade: float = 1.0
    paragrafo: float = 0.65
    ponto: float = 0.40
    reticencia: float = 0.50
    doispontos: float = 0.30
    travessao: float = 0.30
    virgula: float = 0.18


# Os três ritmos, com as palavras/min medidas no trecho de referência do
# capítulo 1. A faixa de narração profissional de audiolivro é 150–160.
RITMOS: dict[str, Ritmo] = {
    # Sem pausa de leitor: só o mínimo para não estalar na junção das fatias.
    # É o ritmo que o kokoro tem de fábrica — corrido, ~185 wpm.
    "ok": Ritmo(velocidade=1.0, paragrafo=0.10, ponto=0.05, reticencia=0.05,
                doispontos=0.05, travessao=0.05, virgula=0.0),
    # ~155 wpm: dentro da faixa de audiolivro.
    "pausado": Ritmo(),
    # ~145 wpm: pausa maior e fala um pouco mais lenta.
    "calmo": Ritmo(velocidade=0.95, paragrafo=0.85, ponto=0.55, reticencia=0.65,
                   doispontos=0.40, travessao=0.40, virgula=0.25),
}

RITMO_PADRAO = "pausado"


def normalizar(texto: str) -> tuple[str, int]:
    """Devolve o texto com espaço depois da pontuação, e quantas emendas abriu.

    Não estraga número: `3.14` fica como está, porque a regra só age quando o
    que vem depois é maiúscula ou aspa.
    """
    return _COLADO.subn(r"\1\2 ", texto)


def _pausa_de(pedaco: str, ritmo: Ritmo) -> float:
    """O silêncio que o último sinal do pedaço pede."""
    limpo = pedaco.rstrip()
    if limpo.endswith("…") or limpo.endswith("..."):
        return ritmo.reticencia
    fim = limpo[-1:] if limpo else ""
    if fim in ".!?":
        return ritmo.ponto
    if fim in ":;":
        return ritmo.doispontos
    if fim in "—–":
        return ritmo.travessao
    if fim == ",":
        return ritmo.virgula
    return ritmo.ponto          # quebra por tamanho, no meio da frase


def _quebrar_frase_longa(frase: str, limite: int) -> list[str]:
    """Frase que passa do limite do modelo: quebra na pontuação interna e, se
    ainda passar, na última palavra que couber."""
    pedacos = []
    for parte in _INTERNO.split(frase):
        parte = parte.strip()
        while len(parte) > limite:
            corte = parte.rfind(" ", 0, limite)
            if corte <= 0:                  # palavra única maior que o limite
                corte = limite
            pedacos.append(parte[:corte].strip())
            parte = parte[corte:].strip()
        if parte:
            pedacos.append(parte)
    return pedacos


def fatiar(texto: str, ritmo: Ritmo | None = None,
           limite: int = LIMITE) -> list[tuple[str, float]]:
    """Texto em [(pedaço, silêncio depois)]. Corta na frase, respeita parágrafo."""
    ritmo = ritmo or RITMOS[RITMO_PADRAO]
    saida: list[tuple[str, float]] = []
    paragrafos = [p for p in _PARAGRAFO.split(texto) if p.strip()]

    for i, paragrafo in enumerate(paragrafos):
        pedacos: list[str] = []
        for frase in _FIM_DE_FRASE.split(paragrafo.replace("\n", " ")):
            frase = frase.strip()
            if not frase:
                continue
            if len(frase) <= limite:
                pedacos.append(frase)
            else:
                pedacos.extend(_quebrar_frase_longa(frase, limite))

        # Fatia sem nenhuma letra — uma aspa ou travessão que sobrou da quebra —
        # não tem o que sintetizar: o piper devolve WAV vazio e o módulo wave
        # estoura em "# channels not specified".
        pedacos = [p for p in pedacos if _TEM_LETRA.search(p)]

        for j, pedaco in enumerate(pedacos):
            ultimo = j == len(pedacos) - 1
            if not ultimo:
                saida.append((pedaco, _pausa_de(pedaco, ritmo)))
            elif i < len(paragrafos) - 1:
                saida.append((pedaco, ritmo.paragrafo))
            else:
                saida.append((pedaco, 0.0))     # fim do texto: sem cauda
    return saida


def preparar(texto: str, ritmo: Ritmo | None = None,
             limite: int = LIMITE) -> tuple[list[tuple[str, float]], int]:
    """Normaliza e fatia de uma vez. Devolve as fatias e as emendas consertadas."""
    limpo, emendas = normalizar(texto)
    return fatiar(limpo, ritmo, limite), emendas
