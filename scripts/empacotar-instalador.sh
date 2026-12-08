#!/usr/bin/env bash
# Gera o assistente gráfico a partir da distribuição pronta em dist/narrar.
set -euo pipefail
cd "$(dirname "$0")/.."

version="$(tr -d '[:space:]' < VERSION)"
if [[ ! "$version" =~ ^[0-9][0-9A-Za-z.+-]*$ ]]; then
    echo "Versão inválida em VERSION." >&2
    exit 1
fi

manifest="$(mktemp)"
trap 'rm -f "$manifest"' EXIT
cat > "$manifest" <<JSON
{
    "id": "narrar",
    "name": "Narrar",
    "version": "$version",
    "executable": "narrar-ui",
    "icon": "narrar.svg"
}
JSON

cp crates/ui/assets/narrar.svg dist/narrar/
"${1:-target/release/rust-installer}" pack "$manifest" dist/narrar dist/Instalar-Narrar
archive="narrar-instalador-linux-$(uname -m).tar"
tar -cf "dist/$archive" -C dist Instalar-Narrar
echo "Instalador: dist/$archive"
