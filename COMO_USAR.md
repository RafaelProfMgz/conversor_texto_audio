# Compilar e publicar

## Compilar

```bash
./build.sh                 # gera dist/narrar/
cargo run -p narrar-ui     # janela, direto do fonte
cargo run -p narrar -- capitulo.pdf
NARRAR_DEMO=1 cargo run -p narrar-ui   # janela com dados falsos
```

Precisa de Rust 1.92+, cmake e um compilador C/C++. O primeiro build usa a internet.

## Publicar

```bash
git tag v0.4.0
git push origin v0.4.0
```

O workflow `.github/workflows/release.yml` compila e publica `narrar-linux.tar.gz`.
