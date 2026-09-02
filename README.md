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

Na janela você escolhe os arquivos na lista (dá para marcar vários), a voz, o formato, e
clica em **Narrar**. O painel de baixo mostra o que está acontecendo, e o botão **Tocar
último áudio** toca o que acabou de sair. **Ouvir amostra** gera e toca uma frase curta na
voz marcada, para você comparar antes de processar um capítulo inteiro.

O botão **Adicionar arquivo…** copia de qualquer lugar do disco para `entrada/`, então você
não precisa mexer em pasta na mão.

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

## As pastas

| Pasta | Responsabilidade |
|---|---|
| `entrada/` | onde você joga os `.pdf`, `.md` e `.txt`. É o único lugar que você mexe |
| `texto/` | o texto extraído e limpo, em `.md`. Serve para conferir antes de ouvir |
| `saida/` | os `.mp3` prontos |
| `vozes/` | os modelos do Piper, 61 MB cada |
| `config/` | `config.json` e `pronuncia.json` |
| `lib/` | o código, um módulo por responsabilidade |

O nome do arquivo de saída é o do arquivo de entrada — `capitulo.pdf` gera
`texto/capitulo.md` e `saida/capitulo.mp3`. Para outro nome, use `-o`.

## O código

Três módulos, cada um sem saber do outro além do necessário:

| Arquivo | O que faz | O que ele **não** sabe |
|---|---|---|
| `lib/caminhos.py` | onde as coisas moram, lê e grava a config | nada de PDF nem de áudio |
| `lib/extrair.py` | arquivo → texto limpo | nada de Piper nem de voz |
| `lib/falar.py` | texto → `.mp3`/`.wav` | de onde o texto veio |
| `lib/interface.py` | a janela: mostrar e receber clique | como extrair ou sintetizar |
| `narrar` | menu de terminal, argumentos, encadeamento | idem |
| `narrar-ui` | abre só a janela | idem |

Para plugar outro formato de entrada, o único arquivo a mexer é `extrair.py`. Para trocar
o motor de voz, só `falar.py`. A janela e o terminal são duas cascas sobre os mesmos três
módulos — nenhuma regra de negócio mora nelas, e é por isso que os dois modos nunca
divergem de comportamento.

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

Três vozes pt-BR de qualidade *medium*: `faber` (padrão, a mais rápida), `cadu` e `jeff`.
Rode `narrar --amostras` e ouça `saida/amostras/` para escolher; troque o padrão pela
opção 5 do menu.

Para instalar outra voz:

```bash
cd ~/Documentos/audio/vozes
~/.local/share/uv/tools/piper-tts/bin/python -m piper.download_voices pt_BR-edresson-low --data-dir .
```

## Dependências

| O que | Como instalar | Para que |
|---|---|---|
| `piper-tts` | `uv tool install piper-tts` | a síntese de voz |
| `ffmpeg` | gerenciador de pacotes | wav → mp3 |
| `pdftotext` | pacote `poppler-utils` | extração do PDF |
| `ffplay` | vem com o ffmpeg | tocar o áudio pela janela |
| `tkinter` | vem com o Python | a janela |

Tudo já está instalado. Python 3.13, e nenhuma dependência Python além da biblioteca
padrão — o `tkinter` da janela também é padrão.

O app não faz chamada de rede em nenhum ponto: sem chave de API, sem serviço, sem
internet. Desligue o wi-fi e ele funciona igual.

## Limitações

A voz é neutra e não interpreta: diálogo com travessão ou aspas sai no mesmo tom da
narração, então cena com muita fala trocada fica difícil de acompanhar. Velocidade é fixa
— para acelerar, use o próprio player. E é TTS neural, não voz humana: soa bem melhor que
o `espeak`, mas a prosódia às vezes escorrega em número e sigla.
# conversor_texto_audio
# conversor_texto_audio
# conversor_texto_audio
