"""Garante que o app rode no interpretador que tem as dependências.

O piper-tts e o pypdf moram no `.venv` do projeto, não no Python do sistema.
Quando alguém roda `./narrar` direto, o shebang cai no `python3` do sistema —
que não tem nenhum dos dois — e a síntese morre com ModuleNotFoundError bem
no meio do trabalho, depois de já ter lido o arquivo.

Este módulo resolve isso antes de começar: se faltar dependência e existir um
`.venv` ao lado do app, o processo se reapresenta ali, uma vez só. Se não der
para consertar, devolve o que falta para quem chamou avisar direito.

Só depende da biblioteca padrão — é o primeiro import do app, tem de funcionar
em qualquer Python.
"""
import os
import sys
from importlib.util import find_spec
from pathlib import Path

from . import plataforma

# Marca no ambiente para a troca de interpretador nunca virar laço infinito.
MARCA = "NARRAR_TROQUEI_DE_PYTHON"

# O que o app precisa e onde cada coisa é usada.
NECESSARIAS = {
    "piper": "gerar o áudio",
    "pypdf": "ler PDF",
}

# Onde o venv guarda o interpretador em cada sistema.
RELATIVOS = ("bin/python3", "bin/python", "Scripts/python.exe")


def faltando() -> list[str]:
    """Os pacotes que este interpretador não enxerga."""
    ausentes = []
    for nome in NECESSARIAS:
        try:
            if find_spec(nome) is None:
                ausentes.append(nome)
        except (ImportError, ValueError):
            ausentes.append(nome)
    return ausentes


def python_do_venv(raiz: Path) -> Path | None:
    """O interpretador do `.venv` do projeto, se ele existir.

    Devolve o caminho como está, sem resolver link simbólico: num venv o
    `bin/python` costuma ser um link para o Python do sistema, e é justamente
    o caminho de dentro do venv que faz o Python achar o `pyvenv.cfg` e
    enxergar os pacotes. Resolver o link devolveria o Python do sistema — o
    mesmo que já está falhando.
    """
    for relativo in RELATIVOS:
        candidato = raiz / ".venv" / relativo
        if candidato.exists():
            return candidato
    return None


def preparar(script: Path) -> list[str]:
    """Troca para o Python do `.venv` se for preciso.

    Devolve a lista do que ainda falta — vazia quando está tudo certo. Quando a
    troca acontece, esta função não retorna: o processo vira o outro Python.
    """
    if plataforma.congelado():          # o executável já leva tudo dentro
        return []

    ausentes = faltando()
    if not ausentes or os.environ.get(MARCA):
        return ausentes

    script = Path(script).resolve()
    py = python_do_venv(script.parent)
    if py is None:
        return ausentes
    if str(py) == sys.executable:
        return ausentes                 # já estamos nele e mesmo assim falta

    os.environ[MARCA] = "1"
    try:
        os.execv(str(py), [str(py), str(script), *sys.argv[1:]])
    except OSError:
        return ausentes                 # não deu para trocar: segue e avisa
    return ausentes                     # inalcançável


def recado(ausentes: list[str]) -> str:
    """Mensagem de instalação, pronta para o terminal ou para a janela."""
    itens = "\n".join(f"  · {n} — precisa para {NECESSARIAS[n]}" for n in ausentes)
    return (
        f"Faltam dependências para o narrar funcionar:\n{itens}\n\n"
        "Instale assim, na pasta do projeto:\n\n"
        "  python3 -m venv .venv\n"
        "  .venv/bin/pip install -r requirements.txt\n\n"
        "Ou, se você usa o uv:\n\n"
        "  uv venv --python 3.13 .venv\n"
        "  uv pip install --python .venv/bin/python -r requirements.txt\n\n"
        "Feito isso, o ./narrar acha o .venv sozinho — não precisa ativar nada."
    )
