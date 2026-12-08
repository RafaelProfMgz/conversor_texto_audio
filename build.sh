#!/usr/bin/env bash
# Gera dist/narrar/ para ESTA plataforma. Precisa de cargo, cmake e um compilador C/C++.
# O primeiro build baixa o espeak-ng e o onnxruntime (ESPEAK_NG_SOURCE=<pasta> compila offline).
set -euo pipefail
cd "$(dirname "$0")"

cargo build --release --locked

rm -rf dist
mkdir -p dist/narrar/{entrada,texto,saida,vozes}
cp target/release/narrar target/release/narrar-ui dist/narrar/
cp -r config dist/narrar/
rm -f dist/narrar/config/config.json
cp vozes/*.onnx vozes/*.onnx.json dist/narrar/vozes/
cp README.md LICENSE VERSION dist/narrar/

if [[ "$(uname -s)" == Linux ]]; then
    ./scripts/empacotar-instalador.sh
fi

echo "pronto: dist/narrar/"
du -sh dist/narrar
