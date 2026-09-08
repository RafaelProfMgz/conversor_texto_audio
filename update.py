#!/usr/bin/env python3
"""Atualiza o narrar buscando releases novas no GitHub.

Casca fina em volta de `lib.atualizacao`, que é o mesmo código que a janela usa
— assim o botão “Procurar atualização” e o `./atualizar` nunca divergem.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from lib import atualizacao


def barra(lido: int, total: int) -> None:
    if not total:
        print(f"\r  baixado {lido // (1024 * 1024)} MB", end="", flush=True)
        return
    fatia = lido * 30 // total
    print(f"\r  [{'#' * fatia}{'.' * (30 - fatia)}] {lido * 100 // total}%",
          end="", flush=True)


def main() -> int:
    atual = atualizacao.versao_atual()
    print(f"repo: {atualizacao.repositorio()}")
    print(f"versão atual: v{atual}")

    try:
        nov = atualizacao.verificar()
    except atualizacao.AtualizacaoError as e:
        print(f"erro: {e}")
        return 1

    if nov is None:
        print("já está na versão mais nova.")
        return 0

    print(f"versão nova: {nov.tag}")
    liberado, motivo = atualizacao.pode_instalar()
    if not liberado:
        print(f"não dá para instalar por aqui: {motivo}")
        return 1

    if input("baixar e instalar agora? s/n: ").strip().lower() != "s":
        print("cancelado.")
        return 0

    try:
        pacote = atualizacao.baixar(nov, barra)
        print()
        atualizacao.instalar(pacote)
    except atualizacao.AtualizacaoError as e:
        print(f"\nerro: {e}")
        return 1

    print(f"{nov.tag} baixada. Feche o narrar: a troca acontece assim que ele "
          "sair, e o app reabre sozinho.")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        print("\ncancelado")
        sys.exit(130)
