#!/usr/bin/env bash
# Gera o executável do narrar para ESTA plataforma (Linux ou macOS).
# O .exe do Windows tem de ser gerado no Windows, com build.bat — PyInstaller
# não faz cross-compile.
set -euo pipefail
cd "$(dirname "$0")"

PY=.venv/bin/python

echo "== preparando o ambiente"
if [ ! -x "$PY" ]; then
    if command -v uv >/dev/null; then
        uv venv --python 3.13 .venv
    else
        python3 -m venv .venv
    fi
fi
if command -v uv >/dev/null; then
    uv pip install -q --python "$PY" -r requirements-build.txt
else
    "$PY" -m pip install -q -r requirements-build.txt
fi

echo "== limpando build anterior"
rm -rf build dist

echo "== empacotando"
"$PY" -m PyInstaller --noconfirm --clean narrar.spec

echo "== montando as pastas de trabalho ao lado do executável"
mkdir -p dist/narrar/{entrada,texto,saida}
cp -r config dist/narrar/ 2>/dev/null || true
mkdir -p dist/narrar/vozes
for v in vozes/*.onnx vozes/*.onnx.json; do
    [ -e "$v" ] || continue
    case "$v" in *faber*) continue ;; esac   # faber já vai embutida
    [ -e "dist/narrar/vozes/$(basename "$v")" ] || cp "$v" dist/narrar/vozes/
done
cp README.md dist/narrar/ 2>/dev/null || true

echo
echo "pronto: dist/narrar/"
echo "  ./dist/narrar/narrar          terminal"
echo "  ./dist/narrar/narrar-ui       janela"
du -sh dist/narrar
