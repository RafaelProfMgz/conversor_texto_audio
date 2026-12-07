# Identidade visual do narrar

Tema: ler à noite, ouvir um livro. Tons quentes de papel e tinta, com um único acento
âmbar (a luz de um abajur). Sem azul: cansa a vista à noite. Minimalista: uma cor de
destaque, muito espaço, texto grande.

## Paleta "Abajur"

| Papel do token | Escuro (padrão) | Claro |
|---|---|---|
| `fundo` | `#16130F` | `#FAF6EF` |
| `superficie` | `#201C17` | `#FFFFFF` |
| `superficie_2` (hover, campo) | `#2A251E` | `#F2ECE2` |
| `linha` | `#3A332A` | `#E3D9CA` |
| `texto` | `#F2EADF` | `#2A231B` |
| `texto_suave` | `#B8AC9C` | `#5E5246` |
| `texto_fraco` | `#8F8373` | `#75685A` |
| `acento` (botão principal, foco, onda) | `#E0A458` | `#9A5A16` |
| `sobre_acento` | `#1A140C` | `#FFFFFF` |
| `sucesso` | `#8FBF7A` | `#3F6B2E` |
| `erro` | `#E8836A` | `#A63F27` |

Todo par texto/fundo passa WCAG AA (4,5:1). `texto_fraco` só para legenda, nunca para
ação. O foco do teclado é um contorno de 2 px em `acento`, sempre visível.

## Marca

Três barras verticais de onda sonora, alturas 1:2:3, cantos arredondados, em `acento`,
seguidas de **narrar** em minúsculas. É o ícone do app e o canto do topo.

## Tipo e espaço

- Corpo 16 px, títulos 22 px, legenda 13 px. Escala ajustável em Ajustes (0,9 a 1,6).
- Grade de 8 px. Cantos 10 px em cartões, 8 px em botões. Alvo de clique mínimo 40 px.
- Uma ação principal por tela, em `acento`. O resto é botão discreto (contorno `linha`).

## Distribuição da janela

```
┌ topo: marca · busca ───────────────────────── tema · ajustes ┐
│ Biblioteca (entrada/)                  │ Narração            │
│ migalhas: entrada › obra               │ motor: Rápida | Natural | Expressiva
│ lista/grade de pastas e arquivos       │ voz (cartões)       │
│ marcar, mover, apagar, + adicionar     │ ritmo (só IA)       │
│                                        │ formato             │
│                                        │ [ Narrar 3 arquivos ]│
│                                        │ Ouvir amostra       │
├────────────────────────────────────────┴─────────────────────┤
│ barra de progresso · arquivo atual · tempo restante · Cancelar │
│ último áudio: ▶ tocar · abrir pasta                           │
└──────────────────────────────────────────────────────────────┘
```

Motores com nome de gente: **Rápida** (piper, ~25x tempo real), **Natural** (voz de IA,
~4x, baixa 338 MB na primeira vez, com aviso antes) e **Expressiva** (Qwen3-TTS, ~0,7x,
baixa 3150 MB na primeira vez, com aviso antes). A legenda de cada motor diz a velocidade
medida e, quando falta, o tamanho do download.

## Movimento

Só onde informa: progresso, barra de onda animada enquanto narra, troca de tema suave.
Respeita "reduzir movimento" (ajuste próprio).
