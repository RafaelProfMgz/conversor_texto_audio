"""De texto para arquivo de áudio.

Responsabilidade única: recebe texto e devolve um .wav ou .mp3. Não sabe de
onde o texto veio nem como foi limpo.

Usa a API Python do Piper em vez do binário `piper`, para o app poder ser
empacotado num executável só, igual no Windows e no Linux. WAV é escrito pela
biblioteca padrão; MP3 depende do ffmpeg e, sem ele, o app grava WAV e avisa.
"""
import re
import subprocess
import wave
from pathlib import Path

from . import caminhos, plataforma


class FalaError(Exception):
    pass


_vozes_carregadas: dict[str, object] = {}       # o modelo leva segundos para carregar


def _carregar(voz: str):
    """Carrega o modelo da voz, reaproveitando entre chamadas."""
    if voz in _vozes_carregadas:
        return _vozes_carregadas[voz]

    modelo = caminhos.modelo_da_voz(voz)
    if modelo is None:
        disponiveis = ", ".join(caminhos.vozes_instaladas()) or "nenhuma"
        raise FalaError(f"voz '{voz}' não encontrada em {caminhos.VOZES} "
                        f"(disponíveis: {disponiveis})")
    try:
        from piper import PiperVoice
    except ImportError as e:
        raise FalaError("piper-tts não instalado — rode: "
                        "uv pip install -r requirements.txt") from e

    config = modelo.with_suffix(modelo.suffix + ".json")
    try:
        carregada = PiperVoice.load(modelo, config_path=config if config.exists() else None)
    except Exception as e:
        raise FalaError(f"não consegui carregar a voz '{voz}': {e}") from e

    _vozes_carregadas[voz] = carregada
    return carregada


def aplicar_pronuncia(texto: str, tabela: dict[str, str]) -> tuple[str, int]:
    """Troca as palavras da tabela de pronúncia. Devolve o texto e quantas trocas.

    Casa palavra inteira e ignora maiúscula, para pegar o nome no meio da frase
    e no começo dela.
    """
    if not tabela:
        return texto, 0
    total = 0
    for original, falado in tabela.items():
        padrao = re.compile(rf"\b{re.escape(original)}\b", re.IGNORECASE)
        texto, n = padrao.subn(falado, texto)
        total += n
    return texto, total


def _para_mp3(wav: Path, destino: Path, qualidade: int) -> None:
    kwargs: dict = {"capture_output": True, "text": True}
    if plataforma.WINDOWS:
        kwargs["creationflags"] = getattr(subprocess, "CREATE_NO_WINDOW", 0)
    r = subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", str(wav),
                        "-codec:a", "libmp3lame", "-q:a", str(qualidade),
                        str(destino)], **kwargs)
    if r.returncode != 0:
        raise FalaError(f"ffmpeg falhou: {r.stderr.strip()[:300]}")


def duracao_wav(arquivo: Path) -> float:
    """Duração em segundos, lida do cabeçalho do WAV — sem depender do ffprobe."""
    try:
        with wave.open(str(arquivo), "rb") as w:
            return w.getnframes() / float(w.getframerate())
    except (wave.Error, OSError):
        return 0.0


def sintetizar(texto: str, destino: Path, voz: str = "faber",
               qualidade_mp3: int = 4,
               pronuncia: dict[str, str] | None = None) -> dict:
    """Gera o áudio. Devolve um dicionário com o que aconteceu."""
    texto, trocas = aplicar_pronuncia(texto, pronuncia or {})
    if not texto.strip():
        raise FalaError("texto vazio — nada para falar")

    destino = Path(destino)
    destino.parent.mkdir(parents=True, exist_ok=True)

    queria_mp3 = destino.suffix.lower() == ".mp3"
    virou_wav = False
    if queria_mp3 and not plataforma.tem_ffmpeg():
        destino = destino.with_suffix(".wav")           # sem ffmpeg, WAV serve
        queria_mp3, virou_wav = False, True

    carregada = _carregar(voz)
    wav_final = destino if not queria_mp3 else destino.with_suffix(".wav.tmp")

    try:
        with wave.open(str(wav_final), "wb") as arquivo_wav:
            carregada.synthesize_wav(texto, arquivo_wav)    # type: ignore[attr-defined]
    except Exception as e:
        wav_final.unlink(missing_ok=True)
        raise FalaError(f"a síntese falhou: {e}") from e

    segundos = duracao_wav(wav_final)
    if queria_mp3:
        try:
            _para_mp3(wav_final, destino, qualidade_mp3)
        finally:
            wav_final.unlink(missing_ok=True)

    return {
        "arquivo": destino,
        "voz": voz,
        "modelo": caminhos.modelo_da_voz(voz).name,     # type: ignore[union-attr]
        "segundos": segundos,
        "kb": destino.stat().st_size // 1024,
        "palavras": len(texto.split()),
        "trocas_de_pronuncia": trocas,
        "virou_wav": virou_wav,
    }
