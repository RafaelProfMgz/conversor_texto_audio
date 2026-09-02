"""O que muda entre Windows, Linux e macOS.

Responsabilidade única: esconder a diferença de sistema operacional. Nenhum
outro módulo do app importa `os.name`, `sys.platform` ou chama abridor de
arquivo — todos pedem aqui.
"""
import os
import shutil
import subprocess
import sys
from pathlib import Path

WINDOWS = sys.platform.startswith("win")
MACOS = sys.platform == "darwin"
LINUX = not WINDOWS and not MACOS


def congelado() -> bool:
    """True quando rodando dentro do executável do PyInstaller."""
    return getattr(sys, "frozen", False)


def pasta_do_app() -> Path:
    """A pasta onde o app vive — ao lado do .exe quando congelado.

    No executável, `__file__` aponta para a pasta temporária de extração, que é
    apagada ao sair. As pastas de trabalho (entrada, saída) têm de ficar ao lado
    do binário, onde a pessoa consegue enxergar.
    """
    if congelado():
        return Path(sys.executable).resolve().parent
    return Path(__file__).resolve().parent.parent


def recursos_embutidos() -> Path:
    """Onde estão os arquivos que foram embutidos no executável."""
    if congelado():
        return Path(getattr(sys, "_MEIPASS", pasta_do_app()))
    return pasta_do_app()


def _rodar_solto(comando: list[str]) -> None:
    """Dispara e esquece, sem prender o app nem abrir console no Windows."""
    kwargs: dict = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
    if WINDOWS:
        kwargs["creationflags"] = getattr(subprocess, "CREATE_NO_WINDOW", 0)
    subprocess.Popen(comando, **kwargs)


def abrir_pasta(pasta: Path) -> bool:
    """Abre a pasta no explorador de arquivos do sistema."""
    pasta = Path(pasta)
    try:
        if WINDOWS:
            os.startfile(pasta)                       # type: ignore[attr-defined]
        elif MACOS:
            _rodar_solto(["open", str(pasta)])
        else:
            _rodar_solto(["xdg-open", str(pasta)])
        return True
    except OSError:
        return False


def tocar(arquivo: Path) -> bool:
    """Toca um áudio com o que houver no sistema."""
    arquivo = Path(arquivo)
    if not arquivo.exists():
        return False
    try:
        if WINDOWS:
            os.startfile(arquivo)                     # type: ignore[attr-defined]
            return True
        if MACOS:
            _rodar_solto(["afplay", str(arquivo)])
            return True
        if shutil.which("ffplay"):
            _rodar_solto(["ffplay", "-nodisp", "-autoexit", "-loglevel", "quiet", str(arquivo)])
            return True
        if arquivo.suffix.lower() == ".wav" and shutil.which("paplay"):
            _rodar_solto(["paplay", str(arquivo)])
            return True
        _rodar_solto(["xdg-open", str(arquivo)])
        return True
    except OSError:
        return False


def tem_ffmpeg() -> bool:
    """MP3 depende do ffmpeg. Sem ele o app grava WAV e avisa."""
    return shutil.which("ffmpeg") is not None


def formatos_de_audio() -> list[str]:
    """Formatos que dá para gerar nesta máquina. WAV é sempre nativo."""
    return ["mp3", "wav"] if tem_ffmpeg() else ["wav"]
