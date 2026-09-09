# narrar

PDF, Markdown e texto em áudio, com voz pt-BR, **tudo offline**. Nada sai da máquina:
o Piper roda local e não existe chamada de API em nenhum ponto.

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

Também roda direto, sem menu. Está ligado no `PATH`, então funciona de qualquer pasta:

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

Cada módulo sem saber do outro além do necessário:

| Arquivo | O que faz | O que ele **não** sabe |
|---|---|---|
| `lib/caminhos.py` | onde as coisas moram, config, nome livre | nada de PDF nem de áudio |
| `lib/extrair.py` | arquivo → texto limpo | nada de Piper nem de voz |
| `lib/prosodia.py` | conserta pontuação, corta em frases com pausa | nada de voz nem de arquivo |
| `lib/falar.py` | escolhe o motor e grava `.mp3`/`.wav` | de onde o texto veio |
| `lib/vozes_ia.py` | a voz de IA: baixa o modelo, fonetiza, sintetiza | onde o áudio vai ser gravado |
| `lib/interface.py` | a janela: mostrar e receber clique | como extrair ou sintetizar |
| `narrar` | menu de terminal, argumentos, encadeamento | idem |
| `narrar-ui` | abre só a janela | idem |

Para plugar outro formato de entrada, o único arquivo a mexer é `extrair.py`. Para somar
um motor de voz, é um módulo novo ao lado de `vozes_ia.py` mais um ramo em `falar.py` — o
resto do app não muda. A janela e o terminal são duas cascas sobre os mesmos módulos:
nenhuma regra de negócio mora nelas, e é por isso que os dois modos nunca divergem.

O `prosodia.py` fica fora do caminho do piper de propósito, para o comportamento de hoje
não mudar sozinho: quem usa a normalização e as pausas é a voz de IA.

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

São dois motores. Escolha na janela, na opção 5 do menu, ou por flag.

### piper — o padrão

Três vozes pt-BR *medium*: `faber` (padrão), `cadu` e `jeff`. Roda a ~25x o tempo real,
já vem instalado e não baixa nada. Para instalar outra voz:

```bash
cd ~/Documentos/audio/vozes
~/.local/share/uv/tools/piper-tts/bin/python -m piper.download_voices pt_BR-edresson-low --data-dir .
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

### Ritmo

Só vale para a voz de IA. Narração profissional de audiolivro fica entre 150 e 160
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

| O que | Como instalar | Para que |
|---|---|---|
| `piper-tts` | `uv pip install -r requirements.txt` | a síntese de voz e a fonetização |
| `kokoro-onnx` | `uv pip install -r requirements.txt` | a voz de IA |
| `pypdf` | `uv pip install -r requirements.txt` | extração do PDF sem poppler |
| `ffmpeg` | gerenciador de pacotes | wav → mp3 |
| `pdftotext` | pacote `poppler-utils` | extração do PDF |
| `ffplay` | vem com o ffmpeg | tocar o áudio pela janela |
| `tkinter` | vem com o Python | a janela |

Python 3.13. As dependências ficam no `.venv` do projeto e o `./narrar` o encontra
sozinho — não precisa ativar nada. O `tkinter` da janela vem com o Python.

**Rede.** A síntese é toda local: nenhuma chamada de API, nenhuma chave, nenhum áudio sai
da máquina. A internet é usada em exatamente dois momentos, os dois avulsos e opcionais:
procurar versão nova (pode desligar nos ajustes) e baixar o modelo da voz de IA na
primeira vez. Fora isso, funciona com o wi-fi desligado.

## Limitações

A voz é neutra e não interpreta: diálogo com travessão ou aspas sai no mesmo tom da
narração, então cena com muita fala trocada fica difícil de acompanhar. O ritmo se ajusta
em três níveis na voz de IA, mas no piper a velocidade é fixa — para acelerar, use o
próprio player. E é TTS neural, não voz humana: soa bem melhor que o `espeak`, mas a
prosódia às vezes escorrega em número e sigla.

A voz de IA tem só três vozes pt-BR, e não roda em GPU aqui: em CPU são ~4x o tempo real,
contra ~25x do piper. Para um livro inteiro, o piper ainda é o caminho mais rápido.

## Licença

MIT — veja [LICENSE](LICENSE). Use, modifique e redistribua à vontade, inclusive
em projeto comercial; só mantenha o aviso de copyright junto das cópias.
