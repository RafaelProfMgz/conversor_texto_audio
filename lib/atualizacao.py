"""Buscar, baixar e instalar uma versão nova do narrar.

Responsabilidade única: conversar com a API de releases do GitHub, trazer o
pacote e trocar os arquivos do app. Não sabe de janela nem de terminal — quem
chama é que decide como perguntar e como mostrar o progresso.

A troca não acontece com o app rodando. Sobrescrever o `_internal/` de um
PyInstaller em execução derruba o processo no meio, porque as bibliotecas
estão mapeadas em memória. Então os arquivos novos ficam numa pasta de espera
e um script solto — que vive fora da pasta do app — aguarda o processo sair,
faz a troca e reabre o narrar.

Só a cópia compilada se atualiza sozinha. Rodando do código-fonte quem manda é
o git, e o pacote da release sobrescreveria os próprios scripts do projeto.
"""
import json
import os
import re
import shlex
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import urllib.error
import urllib.request
from dataclasses import dataclass
from pathlib import Path

from . import plataforma

REPO = "RafaelProfMgz/conversor_texto_audio"
ASSET = "narrar-linux.tar.gz"
TEMPO_LIMITE = 20
PASTA_ESPERA = ".atualizacao"

# O que a release substitui. O resto — entrada, texto, saida, config, vozes —
# é da pessoa e fica onde está.
PARTES_DO_APP = ("narrar", "narrar-ui", "README.md")


class AtualizacaoError(Exception):
    pass


@dataclass
class Novidade:
    """Uma versão publicada, mais nova do que a que está rodando."""
    tag: str
    versao: str
    url: str
    tamanho: int
    notas: str


# ------------------------------------------------------------------- versão

def _numeros(versao: str) -> tuple[int, ...]:
    """'v1.2.3' vira (1, 2, 3). Para na primeira parte que não é número."""
    nums: list[int] = []
    for parte in re.split(r"[.\-+_]", versao.strip().lstrip("vV")):
        if not parte.isdigit():
            break
        nums.append(int(parte))
    return tuple(nums) or (0,)


def mais_nova(candidata: str, atual: str) -> bool:
    return _numeros(candidata) > _numeros(atual)


def arquivo_versao() -> Path:
    """O VERSION embutido no executável, ou o do projeto quando roda do fonte."""
    return plataforma.recursos_embutidos() / "VERSION"


def versao_atual() -> str:
    try:
        return arquivo_versao().read_text(encoding="utf-8").strip() or "0.0.0"
    except OSError:
        return "0.0.0"


def repositorio() -> str:
    """O repo de onde baixar. Do `git remote` quando dá, senão o embutido."""
    if plataforma.congelado():
        return REPO
    try:
        r = subprocess.run(["git", "remote", "get-url", "origin"],
                           capture_output=True, text=True, timeout=5,
                           cwd=str(plataforma.pasta_do_app()))
        url = r.stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return REPO
    if not url:
        return REPO
    url = url.removeprefix("https://github.com/").removeprefix("git@github.com:")
    return url.removesuffix(".git") or REPO


# -------------------------------------------------------------------- buscar

def verificar(tempo_limite: int = TEMPO_LIMITE) -> Novidade | None:
    """A release mais nova, se houver uma acima da versão atual.

    Devolve None quando já está em dia — nunca levanta erro por isso. Levanta
    AtualizacaoError só quando a consulta em si falhou, para quem chamou poder
    diferenciar “está em dia” de “não deu para saber”.
    """
    api = f"https://api.github.com/repos/{repositorio()}/releases/latest"
    req = urllib.request.Request(api, headers={
        "User-Agent": "narrar-atualizacao",
        "Accept": "application/vnd.github+json",
    })
    try:
        with urllib.request.urlopen(req, timeout=tempo_limite) as resp:
            dados = json.load(resp)
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return None                     # repo ainda sem release publicada
        raise AtualizacaoError(f"o GitHub respondeu {e.code}") from e
    except (urllib.error.URLError, TimeoutError, OSError) as e:
        raise AtualizacaoError(f"não consegui falar com o GitHub: {e}") from e
    except (json.JSONDecodeError, UnicodeDecodeError) as e:
        raise AtualizacaoError("a resposta do GitHub veio quebrada") from e

    tag = (dados.get("tag_name") or "").strip()
    if not tag or not mais_nova(tag, versao_atual()):
        return None

    for a in dados.get("assets") or []:
        nome = a.get("name", "")
        if nome == ASSET or (nome.startswith("narrar") and nome.endswith(".tar.gz")):
            return Novidade(tag=tag, versao=tag.lstrip("vV"),
                            url=a.get("browser_download_url", ""),
                            tamanho=a.get("size") or 0,
                            notas=(dados.get("body") or "").strip())
    return None                              # release sem pacote: nada a fazer


def baixar(nov: Novidade, progresso=None) -> Path:
    """Traz o pacote para uma pasta temporária.

    `progresso` recebe (bytes_lidos, bytes_totais) a cada pedaço; `bytes_totais`
    vem 0 quando o servidor não informa o tamanho.
    """
    destino = Path(tempfile.gettempdir()) / f"narrar-{nov.versao}.tar.gz"
    req = urllib.request.Request(nov.url, headers={"User-Agent": "narrar-atualizacao"})
    try:
        with urllib.request.urlopen(req, timeout=TEMPO_LIMITE) as resp:
            total = int(resp.headers.get("Content-Length") or nov.tamanho or 0)
            lido = 0
            with open(destino, "wb") as saida:
                while pedaco := resp.read(256 * 1024):
                    saida.write(pedaco)
                    lido += len(pedaco)
                    if progresso:
                        progresso(lido, total)
    except (urllib.error.URLError, TimeoutError, OSError) as e:
        destino.unlink(missing_ok=True)
        raise AtualizacaoError(f"o download falhou: {e}") from e
    return destino


# ------------------------------------------------------------------ instalar

def pode_instalar() -> tuple[bool, str]:
    """Se dá para trocar os arquivos daqui, e o porquê quando não dá."""
    if not plataforma.congelado():
        return False, ("esta cópia roda a partir do código-fonte — "
                       "atualize com ./atualizar-git")
    if plataforma.WINDOWS:
        return False, ("por enquanto a release só traz o pacote de Linux — "
                       "no Windows, gere o executável com build.bat")
    return True, ""


def instalar(pacote: Path) -> None:
    """Prepara a troca e agenda o script que a executa depois que o app sair.

    Volta logo: quem chamou deve fechar o app em seguida. É o script solto que
    faz a troca e reabre o narrar já na versão nova.
    """
    liberado, motivo = pode_instalar()
    if not liberado:
        raise AtualizacaoError(motivo)

    raiz = plataforma.pasta_do_app()
    espera = raiz / PASTA_ESPERA
    shutil.rmtree(espera, ignore_errors=True)
    espera.mkdir(parents=True, exist_ok=True)

    try:
        with tarfile.open(pacote, "r:gz") as tar:
            # filter="data" recusa caminho absoluto e ".." dentro do pacote.
            try:
                tar.extractall(path=espera, filter="data")
            except TypeError:               # Python anterior ao 3.12
                tar.extractall(path=espera)
    except (tarfile.TarError, OSError) as e:
        shutil.rmtree(espera, ignore_errors=True)
        raise AtualizacaoError(f"não consegui abrir o pacote: {e}") from e

    novo = espera / "narrar"
    if not (novo / "_internal").is_dir() or not (novo / "narrar").is_file():
        shutil.rmtree(espera, ignore_errors=True)
        raise AtualizacaoError("o pacote baixado não tem a cara esperada")

    script = _script_de_troca(raiz, novo)
    try:
        subprocess.Popen(["/bin/sh", str(script)], start_new_session=True,
                         cwd=str(raiz), stdin=subprocess.DEVNULL,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except OSError as e:
        shutil.rmtree(espera, ignore_errors=True)
        raise AtualizacaoError(f"não consegui agendar a troca: {e}") from e


def _script_de_troca(raiz: Path, novo: Path) -> Path:
    """Escreve o script que troca os arquivos.

    Ele mora fora da pasta do app de propósito: no fim apaga a pasta de espera,
    e o shell lê o script enquanto executa — apagar o próprio arquivo no meio
    do caminho deixaria a troca pela metade.
    """
    # Quem reabre é o executável que estava rodando; se o nome não existir mais
    # do outro lado da troca, cai para a janela e depois para o terminal. Sem
    # essa escada um `exec` que falha deixa a pessoa sem app aberto.
    preferido = Path(sys.executable).name if plataforma.congelado() else "narrar-ui"
    corpo = f"""#!/bin/sh
# Gerado pelo narrar. Espera o app fechar, troca os arquivos e reabre.
pid={os.getpid()}
raiz={shlex.quote(str(raiz))}
novo={shlex.quote(str(novo))}

# até 30s esperando o processo sair
i=0
while [ $i -lt 300 ]; do
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.1
    i=$((i + 1))
done

cd "$raiz" || exit 1

# o _internal é o que mais pesa: sai do caminho primeiro e só some no fim,
# para haver como voltar atrás se a troca falhar
rm -rf _internal.antigo
[ -d _internal ] && mv _internal _internal.antigo
if ! mv "$novo/_internal" ./_internal; then
    [ -d _internal.antigo ] && mv _internal.antigo _internal
    exit 1
fi

for f in {' '.join(PARTES_DO_APP)}; do
    [ -e "$novo/$f" ] && mv -f "$novo/$f" "./$f"
done
chmod +x ./narrar ./narrar-ui 2>/dev/null

# vozes que a versão nova trouxe e a pessoa ainda não tem
if [ -d "$novo/vozes" ]; then
    mkdir -p vozes
    cp -n "$novo"/vozes/* vozes/ 2>/dev/null
fi

rm -rf _internal.antigo "$raiz/{PASTA_ESPERA}"

for exe in {shlex.quote(preferido)} narrar-ui narrar; do
    if [ -x "$raiz/$exe" ]; then
        exec "$raiz/$exe"
    fi
done
"""
    alvo = Path(tempfile.mkdtemp(prefix="narrar-troca-")) / "trocar.sh"
    alvo.write_text(corpo, encoding="utf-8")
    alvo.chmod(alvo.stat().st_mode | stat.S_IXUSR)
    return alvo
