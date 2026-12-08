# Instalador gráfico para projetos Rust

O `rust-installer` empacota o executável final de um programa e seus arquivos em um único assistente para Linux. A pessoa escolhe a pasta de instalação, pode criar um atalho no menu e pode abrir o aplicativo ao concluir. O assistente funciona offline, na conta do usuário, com a pasta padrão em `$XDG_DATA_HOME/<id>` ou `~/.local/share/<id>`.

## Usar em outro projeto

Compile o instalador no Linux. Você pode copiar a pasta `crates/installer` inteira para outro repositório ou usar o binário de empacotamento a partir daqui.

```bash
cargo build --release --locked -p rust-installer
```

Em uma cópia independente, use `cargo build --release --manifest-path caminho/installer/Cargo.toml` e mantenha o `Cargo.lock` gerado para os próximos builds.

Compile seu próprio aplicativo para o Linux e reúna o conteúdo que será instalado. A pasta pode conter binários, imagens, modelos e arquivos de configuração. Dê ao executável principal permissão de execução.

```text
distribuicao/
├── meu-app
└── logo.png
```

Crie `instalador.json` ao lado dessa pasta.

```json
{
  "id": "com.exemplo.meu-app",
  "name": "Meu Aplicativo",
  "version": "1.0.0",
  "executable": "meu-app",
  "icon": "logo.png"
}
```

Use um identificador estável para a pasta automática e para o nome do atalho. `executable` e `icon` são caminhos relativos dentro da distribuição. O campo `icon` é opcional. O menu abre o programa como aplicativo gráfico, com a pasta de instalação como diretório de trabalho.

```bash
target/release/rust-installer pack instalador.json distribuicao Instalar-Meu-App
tar -cf meu-app-instalador-linux.tar Instalar-Meu-App
```

Distribua o `.tar` para manter a permissão de execução. A pessoa só precisa extrair e abrir `Instalar-Meu-App`. Gere e teste um pacote por arquitetura e use uma base de Linux compatível com as versões que você pretende atender. O ambiente de destino precisa de um desktop gráfico com OpenGL ou EGL e das bibliotecas que o próprio aplicativo exigir. O seletor de pastas usa o ambiente gráfico disponível e o caminho também pode ser digitado.

O assistente exige uma pasta de destino nova. Para remover uma instalação, salve seus dados, remova a pasta escolhida e, se criado, o arquivo `applications/<id>.desktop` no diretório de dados da sua conta. A plataforma implementada nesta versão é Linux.

## Exemplo integrado

Na raiz deste repositório, `./build.sh` prepara o Narrar e produz `dist/narrar-instalador-linux-<arquitetura>.tar`. Para gerar o instalador a partir de uma pasta `dist/narrar` já pronta, execute `./scripts/empacotar-instalador.sh` após compilar o `rust-installer`.
