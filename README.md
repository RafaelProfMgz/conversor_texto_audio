# narrar

PDF, Markdown e texto em áudio, com voz pt-BR, **tudo offline**. Nada sai da máquina:
o Piper roda local e não existe chamada de API em nenhum ponto.

## Instalar no Linux

1. Baixe o arquivo `narrar-instalador-linux-x86_64.tar` na página de [releases](https://github.com/RafaelProfMgz/conversor_texto_audio/releases).
2. Extraia o arquivo e abra **Instalar-Narrar**. Se o gerenciador de arquivos não abrir o assistente, execute `./Instalar-Narrar` na pasta extraída.
3. Clique em **Avançar**, confirme a pasta e clique em **Instalar**. Com a opção de atalho marcada, o Narrar aparece no menu de aplicativos.

O assistente instala na sua conta e funciona sem internet. Para reutilizá-lo em outro projeto, consulte o [guia do instalador](crates/installer/README.md).

## Dois jeitos de usar

O mesmo app roda pela janela ou pelo terminal — os dois caminhos chamam exatamente o
mesmo código em `lib/`, então o resultado é idêntico.

### Pela janela

Procure **narrar** no menu de aplicativos, ou:

```bash
narrar-ui          # ou:  narrar --ui
```

Na janela você marca os arquivos nos cartões (dá para marcar vários), escolhe a voz e o
formato, e clica em **Narrar**. O painel de baixo mostra o que está acontecendo, e o botão
**Tocar último áudio** toca o que acabou de sair. **Ouvir amostra** gera e toca uma frase
curta na voz marcada, para você comparar antes de processar um capítulo inteiro.

A `entrada/` aparece como uma grade de cartões, não como uma lista sem fim:

- **pastas** para separar por obra — clique no cartão para entrar, e nas migalhas de pão
  (`entrada › tree-of-eaons`) para voltar. **+ Nova pasta** cria uma dentro da que está
  aberta; botão direito no cartão da pasta renomeia ou apaga
- **busca por nome**, que varre toda a `entrada/` e não só a pasta aberta
- **páginas** de nove cartões, com `‹` e `›`
- **Mover…** leva o que está marcado para outra pasta, e **Apagar origem** apaga do disco
  os arquivos de origem marcados (o áudio já gerado em `saida/` fica)

A marca acompanha você ao trocar de pasta, buscar ou virar de página, então dá para juntar
capítulos de lugares diferentes numa narração só. **Marcar a página** marca (ou desmarca)
tudo o que está à vista.

O botão **+ Adicionar** copia de qualquer lugar do disco para a pasta que está aberta,
então você não precisa mexer em pasta na mão.

A síntese roda em segundo plano: a janela continua respondendo enquanto trabalha.

### Pelo terminal


Sem argumento nenhum, abre um menu:

```bash
narrar
```

```
┌─ narrar ───────────────────────────────────────────
│  voz padrão: faber   ·   entrada/: 1 arquivo(s)
├────────────────────────────────────────────────────
│  1  narrar um arquivo
│  2  converter para texto, sem áudio
│  3  narrar a pasta entrada/ inteira
│  4  gerar amostra das vozes
│  5  configurar
│  6  abrir a interface gráfica
│  0  sair
└────────────────────────────────────────────────────
```

Também roda direto, sem menu. Os exemplos assumem que `narrar` está no `PATH`. Se você usou o assistente, entre na pasta escolhida e use `./narrar`:

```bash
narrar capitulo.pdf              # narra; procura em entrada/ se o nome for solto
narrar 1116                      # nome parcial serve, se casar com um só arquivo
narrar capitulo.pdf --md         # só o texto, em texto/, sem gerar áudio
narrar --tudo                    # tudo o que estiver em entrada/
narrar -v cadu capitulo.pdf      # outra voz
narrar -f wav capitulo.pdf       # wav em vez de mp3
narrar -o ~/podcast/cap1.mp3 capitulo.pdf
narrar --vozes                   # lista as vozes
narrar --amostras                # amostra curta de cada voz, para escolher
narrar --ui                      # abre a janela

echo "lembrar de entregar amanhã" | narrar -o nota.mp3
```

## Onde salvar

Antes de gerar qualquer coisa, o app pergunta onde gravar — na janela abre o seletor de
arquivo (ou de pasta, quando há vários selecionados), no terminal ele mostra o caminho
sugerido e o enter aceita.

Se já existir arquivo com aquele nome, aparecem três saídas:

| escolha | o que faz |
|---|---|
| **sobrescrever** | grava por cima |
| **salvar com índice** | vira `capitulo 1.mp3`, depois `capitulo 2.mp3`, e assim vai |
| **cancelar** | não grava nada |

Com vários arquivos de uma vez, a resposta pode valer para todos os próximos — um lote de
oito capítulos não vira dezesseis perguntas. Sem terminal (num pipe ou redirecionamento)
não há quem responda, então o app **indexa** e avisa: é a saída que não apaga arquivo.

Vale para o áudio e para o `.md` do texto. Passar `-o` já é dizer onde salvar, então nesse
caso ele não pergunta o caminho.

## As pastas

| Pasta | Responsabilidade |
|---|---|
| `entrada/` | onde você joga os `.pdf`, `.md` e `.txt`, em subpastas se quiser. É o único lugar que você mexe |
| `texto/` | o texto extraído e limpo, em `.md`. Serve para conferir antes de ouvir |
| `saida/` | os `.mp3` prontos |
| `vozes/` | os modelos do Piper, 61 MB cada |
| `config/` | `config.json` e `pronuncia.json` |
| `lib/` | o código, um módulo por responsabilidade |

O nome do arquivo de saída é o do arquivo de entrada — `capitulo.pdf` gera
`texto/capitulo.md` e `saida/capitulo.mp3`. Para outro nome, use `-o`.

## O código

Workspace Rust com quatro crates. A janela e o terminal são duas cascas sobre o mesmo
núcleo, então os dois modos nunca divergem.

| Crate | O que faz | O que ele **não** sabe |
|---|---|---|
| `crates/nucleo` | pastas, config, extração, pronúncia, prosódia | nada de voz nem de tela |
| `crates/voz` | Piper, Kokoro e Qwen3-TTS em ONNX, espeak-ng embutido, mp3 | de onde o texto veio |
| `crates/cli` | o binário `narrar`: menu e argumentos | como sintetizar |
| `crates/ui` | o binário `narrar-ui`, em egui, com leitor de tela | como extrair ou sintetizar |

A identidade visual (paleta "Abajur") está em `docs/identidade-visual.md`.

## O que a extração conserta

**PDF** não é texto corrido: a diagramação quebra a frase no meio da linha. Sem remontar,
o Piper faz uma pausa a cada oito palavras e a leitura fica picada. O `extrair.py`:

- remonta os parágrafos, usando linha em branco como fronteira de verdade
- junta palavra hifenizada que foi cortada no fim da linha
- descarta linha que é só URL (cabeçalho de site) e número de página solto

**Markdown** narrado cru fica ilegível — ele lê os `#`, despeja bloco de código e recita
sintaxe de link. Saem: frontmatter, bloco de código, tabela, marca de título, bullet,
ênfase e imagem. O texto dos links fica.

## Pronúncia

`config/pronuncia.json` é uma tabela de substituição aplicada antes de falar. A chave é
como está escrito, o valor é como deve soar:

```json
{
  "MCP": "eme cê pê",
  "Derrick": "Dérrik",
  "Joshua": "Djóshua"
}
```

Casa palavra inteira e ignora maiúscula. É para nome próprio e sigla que a voz pt-BR erra
— sem isso, *Derrick* sai "dérrique". O relatório de cada narração diz quantas trocas
fez, então dá para ver se a tabela está pegando.

## Vozes

São três motores. Escolha na janela, na opção 5 do menu, ou por flag.

### piper — o padrão

Três vozes pt-BR *medium*: `faber` (padrão), `cadu` e `jeff`. Roda a ~25x o tempo real,
já vem instalado e não baixa nada. Para instalar outra voz:

```bash
# baixe o .onnx e o .onnx.json de huggingface.co/rhasspy/piper-voices para vozes/
```

### voz de IA — kokoro

Soa mais natural e respeita a pontuação, ao preço de ~4x o tempo real (um capítulo de
25 min de áudio leva ~7 min). Três vozes: `alex` (padrão), `santa` e `dora`.

```bash
narrar capitulo.pdf --ia                    # voz de IA, ritmo padrão
narrar capitulo.pdf --ia -v dora --ritmo calmo
narrar capitulo.pdf --piper                 # força o piper, ignorando a config
```

O modelo tem 338 MB e **não vem no pacote**: é baixado na primeira vez que a voz de IA é
usada e fica em `vozes/kokoro/`. O app pergunta antes de baixar.

### voz expressiva — qwen3

Qwen3-TTS 0.6B (Alibaba, Apache 2.0), quantizado em INT4, no export ONNX da WaveKat
(Apache 2.0) fixado numa revisão do Hugging Face. Fala português, varia mais a entonação
que o Kokoro e é a mais lenta: **~0,7x o tempo real em CPU**, ou seja, uma hora de áudio
leva cerca de uma hora e meia. Cada execução sorteia a entonação, então a mesma frase
sai um pouco diferente a cada vez.

```bash
narrar capitulo.pdf --qwen3                 # voz expressiva, voz clara
narrar capitulo.pdf --qwen3 -v tomas --ritmo calmo
```

O modelo não traz vozes prontas em português: ele fala clonando uma voz de referência.
As duas vozes, `clara` (feminina, padrão) e `tomas` (masculina), vêm de trechos de
leitores do [CML-TTS](https://huggingface.co/datasets/ylacombe/cml-tts) (audiolivros do
LibriVox, licença CC BY 4.0, Oliveira et al., 2023). O app guarda só o vetor do locutor e
os códigos de áudio do trecho, em `crates/voz/src/qwen3_vozes/`, não o áudio.

O modelo tem **3150 MB** (3,15 GB) e **não vem no pacote**: é baixado na primeira vez
que a voz expressiva é usada, com barra de progresso, e fica em `vozes/qwen3/`. O app
pergunta antes de baixar e dá para cancelar. Em uso, ocupa cerca de 2,5 GB de RAM.
O ritmo muda só as pausas entre as frases; o Qwen3 não tem controle de velocidade.

**Requisito mínimo:** só CPU. Qualquer x86-64 com ~4 GB de RAM livres e 3,5 GB de disco
roda. O build padrão não depende de CUDA nem de driver de GPU.

**GPU, opcional.** Compile com uma das features e o talker e o preditor de códigos passam
a rodar na GPU (o vocoder fica na CPU, veja abaixo):

| Feature | Placa | Estado |
|---|---|---|
| `gpu-webgpu` | qualquer GPU com Vulkan (Linux) ou D3D12 (Windows): GTX 1060, RX 580 | caminho recomendado; testado só numa AMD Vega integrada (RADV) |
| `gpu-cuda` | NVIDIA RTX 20 em diante | compila; **não serve a GTX 1060** |
| `gpu-directml` | qualquer GPU DirectX 12 no Windows | compila só no Windows; não testado |

```bash
cargo build --release -p narrar --features narrar-voz/gpu-webgpu
```

O que há por trás disso:

- A GTX 1060 (Pascal) não roda o `gpu-cuda`: o `ort` baixa o onnxruntime já compilado
  para CUDA 13, e o CUDA 13 abandonou a Pascal. Para ela o caminho é o `gpu-webgpu`
  (Vulkan). Usar CUDA 12 pediria um onnxruntime próprio via `load-dynamic`, fora do build
  padrão.
- A RX 580 (Polaris) fica fora do ROCm e do MIGraphX, que o `ort` oferece só no Linux.
  Restam o `gpu-webgpu` (Vulkan com o Mesa RADV no Linux, D3D12 no Windows) e, no Windows,
  o `gpu-directml`.
- O `gpu-webgpu` precisa da `libwebgpu_dawn` (`.so` ou `.dll`) que o build baixa ao lado
  do executável.
- No teste, na AMD Vega integrada, o talker e o preditor saíram corretos, mas o vocoder
  devolveu ruído. Por isso o vocoder fica na CPU; `NARRAR_VOCODER_GPU=1` o manda para a
  GPU, por sua conta. A Vega integrada não ficou mais rápida que a CPU, então o ganho
  numa GTX 1060 ou RX 580 **não foi medido**.
- `NARRAR_SEM_GPU=1` força a CPU num build com GPU.

### Ritmo

Vale para a voz de IA e para a expressiva; na expressiva muda só as pausas. Narração profissional de audiolivro fica entre 150 e 160
palavras por minuto; medido num trecho de referência:

| ritmo | palavras/min | quando usar |
|---|---|---|
| `ok` | ~168 | corrido, para ouvir rápido |
| `pausado` | ~153 | **padrão** — o ritmo de audiolivro |
| `calmo` | ~145 | pausa maior e fala mais lenta |

A diferença é pausa de verdade entre as frases, proporcional ao sinal de pontuação:
parágrafo respira mais que ponto, ponto mais que vírgula. Nenhum motor de TTS faz isso
por conta própria — os dois leem a 190 palavras por minuto se ninguém mandar parar.

## Dependências

| O que | Para que |
|---|---|
| `ffmpeg` | wav → mp3 (sem ele sai wav) |
| `pdftotext` (`poppler-utils`) | extração do PDF; sem ele usa o leitor embutido |
| `ffplay` | tocar o áudio pela janela |

O espeak-ng e o onnxruntime vão dentro do binário. Para compilar: Rust 1.92+, cmake e
um compilador C/C++ (veja `COMO_USAR.md`).

**Rede.** A síntese é toda local: nenhuma chamada de API, nenhuma chave, nenhum áudio sai
da máquina. A internet só é usada para baixar o modelo da voz de IA e o da voz expressiva, na primeira vez que cada uma é usada.

## Limitações

A voz é neutra e não interpreta: diálogo com travessão ou aspas sai no mesmo tom da
narração, então cena com muita fala trocada fica difícil de acompanhar. O ritmo se ajusta
em três níveis na voz de IA, mas no piper a velocidade é fixa — para acelerar, use o
próprio player. E é TTS neural, não voz humana: soa bem melhor que o `espeak`, mas a
prosódia às vezes escorrega em número e sigla.

A voz de IA tem só três vozes pt-BR, e roda em CPU: ~4x o tempo real, contra ~25x do
piper. A voz expressiva é mais lenta que o áudio (~0,7x em CPU) e só tem duas vozes. Para
um livro inteiro, o piper ainda é o caminho mais rápido.

## Licença

MIT — veja [LICENSE](LICENSE). Use, modifique e redistribua à vontade, inclusive
em projeto comercial; só mantenha o aviso de copyright junto das cópias.
