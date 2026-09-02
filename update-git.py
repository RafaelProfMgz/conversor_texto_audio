#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Busca novas tags de release no remoto e atualiza o app via git."""
import subprocess, sys
from pathlib import Path

VERSION_FILE = Path("VERSION")


def run(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, text=True, **kw)


def main():
    # Busca tags remotas
    r = run(["git", "fetch", "origin", "--tags"])
    if r.returncode != 0:
        print("Erro no fetch:", r.stderr)
        sys.exit(1)

    # Lista tags locais e remotas
    locais = run(["git", "tag", "--list"]).stdout.strip().splitlines()
    remotas = run(["git", "ls-remote", "--tags", "origin"]).stdout
    # Pega apenas tags de release: refs/tags/v*
    tags_remotas = []
    for line in remotas.splitlines():
        if "refs/tags/v" in line:
            tag = line.split("refs/tags/")[-1]
            # Ignora tags anotadas (v1.0.0^{})
            tag = tag.replace("^{}", "")
            tags_remotas.append(tag)

    if not tags_remotas:
        print("Nenhuma tag de release encontrada no remoto.")
        return

    mais_nova = sorted(tags_remotas)[-1]

    atual = VERSION_FILE.read_text().strip() if VERSION_FILE.exists() else "0.0.0"
    # Normaliza
    atual_n = atual.replace("v", "")
    nova_n = mais_nova.replace("v", "")

    print(f"Atual: {atual}  |  Mais nova no remoto: {mais_nova}")

    if atual_n == nova_n:
        print("Já está atualizado.")
        return

    # Faz checkout da tag (instalação via git)
    print(f"Atualizando para {mais_nova} ...")
    r = run(["git", "checkout", mais_nova], check=False)
    if r.returncode != 0:
        print("Erro no checkout:", r.stderr)
        sys.exit(1)

    # Atualiza VERSION
    VERSION_FILE.write_text(nova_n + "\n")
    print("Atualizado.")


if __name__ == "__main__":
    main()
