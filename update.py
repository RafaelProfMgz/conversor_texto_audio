#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Atualiza o narrar buscando releases novas no GitHub."""
import os
import sys
import tarfile
import urllib.request
import urllib.error
import json
import platform
from pathlib import Path

# Configure aqui ou deixe automático pelo git remote
REPO = None  # ex: "RafaelProfMgz/conversor_texto_audio"
ASSET_NAME = "narrar-linux.tar.gz"
VERSION_FILE = Path(__file__).with_name("VERSION")


def repo_do_remote():
    try:
        import subprocess
        out = subprocess.run(
            ["git", "remote", "get-url", "origin"],
            capture_output=True, text=True, check=False
        )
        url = out.stdout.strip()
        # git@github.com:usuario/repo.git  -> usuario/repo
        # https://github.com/usuario/repo.git -> usuario/repo
        url = url.replace("https://github.com/", "").replace("git@github.com:", "")
        url = url.replace(".git", "")
        return url
    except Exception:
        return None


def ler_versao():
    if VERSION_FILE.exists():
        return VERSION_FILE.read_text().strip()
    return "0.0.0"


def buscar_ultima_release(repo):
    api = f"https://api.github.com/repos/{repo}/releases/latest"
    req = urllib.request.Request(api, headers={"User-Agent": "narrar-update"})
    with urllib.request.urlopen(req, timeout=15) as resp:
        data = json.load(resp)
    return data.get("tag_name"), data.get("assets", [])


def baixar_asset(url, destino):
    print(f"Baixando {url} ...")
    urllib.request.urlretrieve(url, destino)


def atualizar():
    repo = REPO or repo_do_remote()
    if not repo:
        print("Não encontrei repo no git remote. Defina REPO no script.")
        sys.exit(1)

    print(f"Repo: {repo}")
    try:
        tag, assets = buscar_ultima_release(repo)
    except urllib.error.HTTPError as e:
        if e.code == 404:
            print("Nenhuma release publicada ainda neste repo.")
            sys.exit(0)
        print(f"Erro ao buscar release: {e}")
        sys.exit(1)
    except Exception as e:
        print(f"Erro ao buscar release: {e}")
        sys.exit(1)

    atual = ler_versao()
    print(f"Versão atual: {atual}  |  Release mais recente: {tag}")

    # Se não mudou a tag, não faz nada (simples)
    if tag == atual or tag.replace("v", "") == atual.replace("v", ""):
        print("Já está atualizado.")
        sys.exit(0)

    # Escolhe asset
    asset_url = None
    for a in assets:
        nome = a.get("name", "")
        if nome == ASSET_NAME or nome.startswith("narrar"):
            asset_url = a.get("browser_download_url")
            break

    if not asset_url:
        print("Nenhum asset encontrado para esta plataforma.")
        sys.exit(1)

    tmp = Path("/tmp/narrar_update.tar.gz")
    baixar_asset(asset_url, tmp)

    # Extrai na pasta do app (mesma pasta deste arquivo, sobe um nível se necessário)
    app_dir = Path(__file__).resolve().parent
    # Se for executado de dentro de dist/narrar/, usa esse dir
    extrair_para = app_dir
    print(f"Extraindo para {extrair_para} ...")
    with tarfile.open(tmp, "r:gz") as tar:
        tar.extractall(path=extrair_para)
    # Ajusta: o tar pode criar uma subpasta narrar; move conteúdo se necessário
    sub = extrair_para / "narrar"
    if sub.exists() and sub.is_dir() and (sub / "narrar").exists():
        # Move conteúdo de sub/ para extrair_para/
        for item in sub.iterdir():
            destino = extrair_para / item.name
            if destino.exists():
                if destino.is_dir():
                    # merge simples
                    import shutil
                    shutil.rmtree(destino)
                else:
                    destino.unlink()
            item.rename(destino)
        sub.rmdir()

    # Atualiza VERSION
    novo = tag.replace("v", "")
    VERSION_FILE.write_text(novo + "\n")
    print(f"Atualizado para {novo}.")
    tmp.unlink(missing_ok=True)


if __name__ == "__main__":
    atualizar()
