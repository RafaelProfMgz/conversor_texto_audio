# Atualizar narrar

## Via release do GitHub (executável já compilado)
```bash
./atualizar
```
Busca a última tag `v*` no repo e baixa o asset `narrar-linux.tar.gz`.

## Via git (código fonte / repo)
```bash
./atualizar-git
```
Faz `git fetch --tags` e faz checkout da tag mais nova.

## Gerar release manualmente
```bash
git tag v0.2.0
git push origin v0.2.0
```
O GitHub Action `.github/workflows/release.yml` monta o binário e publica a release.
