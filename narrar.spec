# -*- mode: python ; coding: utf-8 -*-
"""Empacota o narrar num executável autocontido.

Gera dois binários que dividem as mesmas dependências:

  narrar      console — a versão de terminal, aceita argumentos e abre o menu
  narrar-ui   janela  — abre direto a interface, sem console atrás

Rode pelo script da sua plataforma: ./build.sh (Linux/macOS) ou build.bat (Windows).
PyInstaller não faz cross-compile: o .exe do Windows tem de ser gerado no Windows.
"""
from pathlib import Path

from PyInstaller.utils.hooks import collect_data_files

RAIZ = Path(SPECPATH)

# O espeak-ng-data do Piper é obrigatório: é ele que converte texto em fonema,
# tanto para a voz do piper quanto para a voz de IA.
dados = collect_data_files("piper")

# O kokoro_onnx guarda o vocabulário de fonemas num config.json ao lado do
# código. Sendo dado e não módulo, o PyInstaller não o leva sozinho: sem esta
# linha o executável só falha na hora de falar, com "No such file or directory:
# _internal/kokoro_onnx/config.json".
dados += collect_data_files("kokoro_onnx")

# Só a biblioteca do espeak do `espeakng-loader`, 648 KB — o tokenizer do
# kokoro confere se ela carrega antes de deixar o modelo abrir. Os 19 MB de
# `espeak-ng-data` dele ficam de fora: a voz de IA usa os dados do piper.
try:
    import espeakng_loader
    _lib_espeak = Path(espeakng_loader.get_library_path())
    if _lib_espeak.exists():
        dados.append((str(_lib_espeak), "espeakng_loader"))
except ImportError:
    pass

# Uma voz vai embutida para o app funcionar assim que abre. As outras a pessoa
# copia para a pasta vozes/ ao lado do executável.
VOZ_EMBUTIDA = "pt_BR-faber-medium"
for sufixo in (".onnx", ".onnx.json"):
    arquivo = RAIZ / "vozes" / f"{VOZ_EMBUTIDA}{sufixo}"
    if arquivo.exists():
        dados.append((str(arquivo), "vozes"))

# O VERSION vai embutido: é por ele que o app se compara com a última release.
# Embutido, e não solto ao lado do executável, para a atualização não precisar
# lembrar de reescrever mais um arquivo — a versão vem junto com o binário.
if (RAIZ / "VERSION").exists():
    dados.append((str(RAIZ / "VERSION"), "."))

ocultos = [
    "lib.interface",     # importado dentro de função, o scanner não acha
    "lib.plataforma",
    "lib.ambiente",
    "lib.atualizacao",
    "lib.prosodia",
    "lib.vozes_ia",      # idem: só é importado quando a voz de IA é escolhida
    "kokoro_onnx",
    "pypdf",
]

# O modelo do kokoro (338 MB) não vai aqui: é baixado no primeiro uso e fica em
# vozes/kokoro/, ao lado do executável, para a release não triplicar de tamanho.
#
# O espeak do `espeakng-loader` também não: ele vem com o caminho dos dados
# cravado da máquina de compilação e falha em `phontab`. A voz de IA fonetiza
# com o espeak que o piper já traz, então esses 21 MB de dados seriam peso
# morto — nenhum hook os inclui, e é para continuar assim.

analise_cli = Analysis(
    ["narrar"],
    pathex=[str(RAIZ)],
    datas=dados,
    hiddenimports=ocultos,
    excludes=["matplotlib", "pytest", "PIL", "numpy.testing"],
    noarchive=False,
)

analise_ui = Analysis(
    ["narrar-ui"],
    pathex=[str(RAIZ)],
    datas=dados,
    hiddenimports=ocultos,
    excludes=["matplotlib", "pytest", "PIL", "numpy.testing"],
    noarchive=False,
)

pyz_cli = PYZ(analise_cli.pure)
pyz_ui = PYZ(analise_ui.pure)

exe_cli = EXE(
    pyz_cli, analise_cli.scripts, [],
    exclude_binaries=True,
    name="narrar",
    console=True,               # terminal: precisa imprimir
    disable_windowed_traceback=False,
)

exe_ui = EXE(
    pyz_ui, analise_ui.scripts, [],
    exclude_binaries=True,
    name="narrar-ui",
    console=False,              # janela: sem console atrás no Windows
    disable_windowed_traceback=False,
)

# Um COLLECT só, para as dependências pesadas (onnxruntime, a voz) não duplicarem.
COLLECT(
    exe_cli, exe_ui,
    analise_cli.binaries, analise_cli.datas,
    analise_ui.binaries, analise_ui.datas,
    strip=False,
    upx=False,
    name="narrar",
)
