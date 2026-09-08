"""De texto para arquivo de áudio.

Responsabilidade única: recebe texto e devolve um .wav ou .mp3. Não sabe de
onde o texto veio nem como foi limpo.

São duas engines. O piper é o padrão: rápido (25x tempo real), leve e já
empacotado. A voz de IA é o kokoro, em `vozes_ia`: soa melhor e respeita a
pontuação, ao preço de ~4x tempo real e de um modelo de 338 MB baixado no
primeiro uso. Este módulo só escolhe entre as duas e grava o arquivo — quem
fala é cada engine.

Usa a API Python do Piper em vez do binário `piper`, para o app poder ser
empacotado num executável só, igual no Windows e no Linux. WAV é escrito pela
biblioteca padrão; MP3 depende do ffmpeg e, sem ele, o app grava WAV e avisa.
"""
import re
import subprocess
import wave
from pathlib import Path

from . import caminhos, plataforma, prosodia

PIPER = "piper"
IA = "ia"
ENGINES = (PIPER, IA)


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


def _gravar_wav(amostras, taxa: int, destino: Path) -> None:
    """Grava float32 de -1..1 como WAV PCM 16 bits, com a biblioteca padrão.

    Satura em vez de deixar estourar: a soma das fatias pode passar de 1 na
    junção e o inteiro daria a volta, virando estalo no áudio.
    """
    import numpy as np

    pcm = (np.clip(np.asarray(amostras, dtype=np.float32), -1.0, 1.0) * 32767)
    with wave.open(str(destino), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(taxa)
        w.writeframes(pcm.astype("<i2").tobytes())


def duracao_wav(arquivo: Path) -> float:
    """Duração em segundos, lida do cabeçalho do WAV — sem depender do ffprobe."""
    try:
        with wave.open(str(arquivo), "rb") as w:
            return w.getnframes() / float(w.getframerate())
    except (wave.Error, OSError):
        return 0.0


def sintetizar(texto: str, destino: Path, voz: str = "faber",
               qualidade_mp3: int = 4,
               pronuncia: dict[str, str] | None = None,
               engine: str = PIPER, ritmo: str = prosodia.RITMO_PADRAO,
               progresso=None) -> dict:
    """Gera o áudio. Devolve um dicionário com o que aconteceu.

    `engine` escolhe entre o piper e a voz de IA; `ritmo` só vale para a voz de
    IA. `progresso` recebe (fatia, total) e também só vale para ela — o piper
    fala o texto inteiro numa chamada e não tem onde reportar.
    """
    if engine not in ENGINES:
        raise FalaError(f"engine '{engine}' não existe (use: {', '.join(ENGINES)})")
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

    wav_final = destino if not queria_mp3 else destino.with_suffix(".wav.tmp")
    emendas = 0
    modelo_usado = ""

    if engine == PIPER:
        carregada = _carregar(voz)
        modelo_usado = caminhos.modelo_da_voz(voz).name        # type: ignore[union-attr]
        try:
            with wave.open(str(wav_final), "wb") as arquivo_wav:
                carregada.synthesize_wav(texto, arquivo_wav)   # type: ignore[attr-defined]
        except Exception as e:
            wav_final.unlink(missing_ok=True)
            raise FalaError(f"a síntese falhou: {e}") from e
    else:
        from . import vozes_ia
        modelo_usado = f"kokoro/{vozes_ia.VOZES.get(voz, voz)}"
        try:
            amostras, taxa, emendas = vozes_ia.sintetizar(
                texto, voz=voz, ritmo=ritmo, progresso=progresso)
            _gravar_wav(amostras, taxa, wav_final)
        except vozes_ia.VozIAError as e:
            wav_final.unlink(missing_ok=True)
            raise FalaError(str(e)) from e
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
        "engine": engine,
        "ritmo": ritmo if engine == IA else "",
        "emendas_de_pontuacao": emendas,
        "modelo": modelo_usado,
        "segundos": segundos,
        "kb": destino.stat().st_size // 1024,
        "palavras": len(texto.split()),
        "trocas_de_pronuncia": trocas,
        "virou_wav": virou_wav,
    }
