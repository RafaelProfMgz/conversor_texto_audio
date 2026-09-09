"""A janela do narrar.

Responsabilidade única: mostrar e receber cliques. Toda a lógica de extrair e
falar vem de `extrair` e `falar` — os mesmos módulos que o terminal usa.

A aparência mora toda aqui em cima, na paleta e em `_estilos`. O tema `clam` é
o único do Tk que aceita cor em tudo, então é nele que os estilos são montados;
os cartões são `tk.Frame` com borda de 1px, que é como se consegue um contorno
suave sem o baixo-relevo antigo do `LabelFrame`.
"""
import queue
import shutil
import threading
import tkinter as tk
from pathlib import Path
from tkinter import filedialog, font as tkfont, messagebox, simpledialog, ttk

from . import ambiente, atualizacao, caminhos, extrair, falar, plataforma, prosodia

FRASE_AMOSTRA = ("Esta é uma amostra da voz. O rato roeu a roupa do rei de Roma, "
                 "e a rainha, com raiva, resolveu remendar.")

# A entrada vira uma grade de cartões paginada: com centenas de capítulos, uma
# lista única é impossível de percorrer. Três colunas cabem na largura mínima da
# janela sem o nome do arquivo virar reticências; nove por página é o que a
# grade mostra com pouca rolagem na altura que sobra para ela.
COLUNAS = 3
ITENS_POR_PAGINA = 9

# O nome ocupa sempre estas duas linhas, caiba ou não: cartão de altura fixa é o
# que mantém a fileira inteira à vista em vez de meio cartão cortado embaixo.
LINHAS_DO_NOME = 2
LARGURA_DO_NOME = 210      # em pixels, o quanto o nome pode ocupar por linha

# ------------------------------------------------------------------- paleta

FUNDO = "#F3F4F7"        # a mesa, atrás dos cartões
CARTAO = "#FFFFFF"
BORDA = "#E5E8EF"
TINTA = "#1D2230"        # texto principal
SUAVE = "#8A93A8"        # texto secundário
TRILHO = "#ECEEF3"       # fundo de segmento e de barra de progresso

ACENTO = "#5B6CFF"
ACENTO_HOVER = "#4C5CF0"
ACENTO_PRESS = "#4150DC"
ACENTO_FRACO = "#EDEFFF"  # seleção e segmento ligado
ACENTO_MORTO = "#C3C9F5"  # botão principal desabilitado

SUCESSO = "#12A47A"
AVISO = "#B8770B"
AVISO_FUNDO = "#FFF8E8"
ERRO = "#D9534F"

CINZA_HOVER = "#F5F6FA"
CINZA_PRESS = "#EDEFF5"

# Famílias em ordem de preferência; a primeira instalada ganha. String vazia
# quer dizer "a fonte padrão do sistema", que o Tk resolve sozinho.
UI_PREFERIDAS = ("Inter", "Segoe UI", "SF Pro Text", "Ubuntu", "Cantarell",
                 "Noto Sans", "DejaVu Sans")
MONO_PREFERIDAS = ("JetBrains Mono", "Fira Code", "Cascadia Mono", "SF Mono",
                   "Ubuntu Mono", "DejaVu Sans Mono", "Consolas", "Menlo")


def _mostrar(caminho: Path) -> str:
    """Caminho curto para o log: relativo ao app quando está dentro dele.

    Desde que dá para escolher onde salvar, o destino pode estar em qualquer
    lugar do disco — mostrar só o nome esconderia onde o arquivo foi parar.
    """
    try:
        return str(caminho.relative_to(caminhos.RAIZ))
    except ValueError:
        return str(caminho)


def _tamanho_legivel(bytes_: int) -> str:
    if bytes_ < 1024:
        return f"{bytes_} B"
    if bytes_ < 1024 * 1024:
        return f"{bytes_ / 1024:.0f} KB"
    return f"{bytes_ / (1024 * 1024):.1f} MB"


def _mmss(segundos: float) -> str:
    return f"{int(segundos // 60)}:{int(segundos % 60):02d}"


# ------------------------------------------------- caixa de seleção desenhada

LADO_CAIXA = 18          # o quadrado
FOLGA_CAIXA = 9          # espaço até o texto, embutido na própria imagem


def _pontos_do_certo() -> set[tuple[int, int]]:
    """Os pixels do “certo”, traçado com 2px sobre a grade da caixa."""
    pontos: set[tuple[int, int]] = set()

    def traco(x0, y0, x1, y1):
        passos = max(abs(x1 - x0), abs(y1 - y0))
        for i in range(passos + 1):
            x = round(x0 + (x1 - x0) * i / passos)
            y = round(y0 + (y1 - y0) * i / passos)
            pontos.update({(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)})

    traco(4, 9, 7, 12)
    traco(7, 12, 13, 5)
    return {(x, y) for x, y in pontos if 1 <= x < LADO_CAIXA - 1
            and 1 <= y < LADO_CAIXA - 1}


def _imagem_caixa(marcada: bool, borda: str, fundo: str) -> tk.PhotoImage:
    """Desenha a caixa de seleção.

    O clam desenha um “X” no lugar do certo, o que se lê como erro em vez de
    escolha. Como o Tk não deixa trocar só esse desenho, a caixa vira imagem: um
    quadrado de cantos aparados, preenchido pelo acento quando marcada, com o
    certo em branco por cima. A folga da direita vai dentro da imagem, que é
    onde o Tk aceita espaço entre o indicador e o texto.

    O `fundo` tem de ser a cor de trás do widget: a imagem é retangular, e um
    fundo errado desenha um halo em volta da caixa.
    """
    largura = LADO_CAIXA + FOLGA_CAIXA
    dentro = ACENTO if marcada else fundo
    grade = [[fundo] * largura for _ in range(LADO_CAIXA)]

    for y in range(LADO_CAIXA):
        for x in range(LADO_CAIXA):
            na_borda = x in (0, LADO_CAIXA - 1) or y in (0, LADO_CAIXA - 1)
            grade[y][x] = borda if na_borda else dentro
    for y, x in ((0, 0), (0, LADO_CAIXA - 1),
                 (LADO_CAIXA - 1, 0), (LADO_CAIXA - 1, LADO_CAIXA - 1)):
        grade[y][x] = fundo                     # canto aparado, dá o arredondado
    if marcada:
        for x, y in _pontos_do_certo():
            grade[y][x] = "#FFFFFF"

    img = tk.PhotoImage(width=largura, height=LADO_CAIXA)
    img.put(" ".join("{" + " ".join(linha) + "}" for linha in grade))
    return img


class Janela:
    def __init__(self) -> None:
        caminhos.garantir_pastas()
        self.cfg = caminhos.config()
        self.fila: queue.Queue = queue.Queue()
        self.trabalhando = False
        self.ultimo_audio: Path | None = None

        # A visão da entrada: onde estamos, o que está à vista e o que está
        # marcado. A seleção guarda caminhos absolutos, não índices, para
        # sobreviver a trocar de pasta, buscar e virar de página.
        self.pasta_atual = Path(".")            # relativa a caminhos.ENTRADA
        self.pastas: list[Path] = []
        self.arquivos: list[Path] = []
        self.itens: list[tuple[str, Path]] = []
        self.selecionados: set[Path] = set()
        self.pagina = 0
        self._tarefa_busca: str | None = None

        self.raiz = tk.Tk()
        self.raiz.title("narrar — texto em áudio")
        self.raiz.configure(bg=FUNDO)
        self.raiz.minsize(860, 660)

        self._fontes()
        self._estilos()
        self._montar()
        self._centralizar(1040, 1000)
        self._listar()
        self._saudacao()
        self.raiz.after(120, self._drenar_fila)
        if self.cfg["verificar_atualizacao"]:
            # só depois de a janela estar na tela: procurar versão nova não
            # pode atrasar a abertura do app
            self.raiz.after(900, lambda: self._procurar_atualizacao(automatico=True))

    # -------------------------------------------------------------- aparência

    def _fontes(self) -> None:
        familias = set(tkfont.families(self.raiz))
        ui = next((f for f in UI_PREFERIDAS if f in familias), "")
        mono = next((f for f in MONO_PREFERIDAS if f in familias), "")
        self.f_titulo = (ui, 20, "bold")
        self.f_subtitulo = (ui, 10)
        self.f_secao = (ui, 9, "bold")
        self.f_corpo = (ui, 10)
        self.f_botao = (ui, 10, "bold")
        self.f_peq = (ui, 9)
        self.f_log = (mono, 9)
        self.f_log_forte = (mono, 9, "bold")
        # Mede texto em pixels para saber onde cortar o nome do arquivo.
        self._medidor = tkfont.Font(root=self.raiz, font=self.f_corpo)

    def _estilo_botao(self, nome: str, *, fundo: str, tinta: str, hover: str,
                      press: str, borda: str | None = None,
                      fundo_morto: str | None = None, tinta_morta: str = SUAVE,
                      pad: tuple[int, int] = (18, 10)) -> None:
        """Um botão chapado, sem o relevo que o Tk desenha por padrão.

        `borda=None` faz botão sólido (a borda acompanha o fundo); passar uma
        cor faz botão de contorno, com a borda fixa e só o fundo reagindo.
        """
        solido = borda is None
        cor_borda = fundo if solido else borda
        fundo_morto = fundo_morto or fundo
        e = self.estilo
        e.configure(nome, font=self.f_botao, padding=pad, relief="flat",
                    borderwidth=1, background=fundo, foreground=tinta,
                    bordercolor=cor_borda, lightcolor=fundo, darkcolor=fundo,
                    focusthickness=0, focuscolor=cor_borda)
        por_estado = [("disabled", fundo_morto), ("pressed", press), ("active", hover)]
        e.map(nome,
              background=por_estado, lightcolor=por_estado, darkcolor=por_estado,
              bordercolor=por_estado if solido else [("disabled", cor_borda)],
              foreground=[("disabled", tinta_morta)])

    def _estilos(self) -> None:
        e = ttk.Style(self.raiz)
        if "clam" in e.theme_names():
            e.theme_use("clam")
        self.estilo = e

        self._estilo_botao("Acento.TButton", fundo=ACENTO, tinta="#FFFFFF",
                           hover=ACENTO_HOVER, press=ACENTO_PRESS,
                           fundo_morto=ACENTO_MORTO, tinta_morta="#FFFFFF",
                           pad=(24, 11))
        self._estilo_botao("Claro.TButton", fundo=CARTAO, tinta=TINTA,
                           hover=CINZA_HOVER, press=CINZA_PRESS, borda=BORDA,
                           pad=(18, 10))
        self._estilo_botao("Miudo.TButton", fundo="#F6F7FA", tinta=TINTA,
                           hover=CINZA_PRESS, press="#E3E6EE", borda=BORDA,
                           pad=(13, 6))

        # Segmento: rádio desenhado como botão, para virar um seletor único.
        e.configure("Segmento.Toolbutton", font=self.f_corpo, padding=(18, 7),
                    background=TRILHO, foreground=SUAVE, relief="flat",
                    borderwidth=0, bordercolor=TRILHO, lightcolor=TRILHO,
                    darkcolor=TRILHO, focusthickness=0, focuscolor=TRILHO)
        ligado = [("selected", ACENTO_FRACO), ("active", "#E3E6EE")]
        e.map("Segmento.Toolbutton",
              background=ligado, lightcolor=ligado, darkcolor=ligado,
              bordercolor=ligado,
              foreground=[("selected", ACENTO), ("active", TINTA)])

        self.caixas: dict[str, tuple] = {}
        for nome, fundo, elemento in (("Cartao", CARTAO, "caixa.indicator"),
                                      ("Mesa", FUNDO, "caixaMesa.indicator")):
            e.configure(f"{nome}.TCheckbutton", background=fundo, foreground=TINTA,
                        font=self.f_corpo, focuscolor=fundo, padding=(0, 6))
            e.map(f"{nome}.TCheckbutton",
                  background=[("active", fundo)], foreground=[("active", TINTA)])
            self._indicador_desenhado(f"{nome}.TCheckbutton", elemento, fundo)
        # Na mesa a caixa é um ajuste secundário: texto menor e mais apagado.
        e.configure("Mesa.TCheckbutton", foreground=SUAVE, font=self.f_peq)
        e.map("Mesa.TCheckbutton", foreground=[("active", TINTA)])

        e.configure("Fina.Horizontal.TProgressbar", troughcolor=TRILHO,
                    background=ACENTO, lightcolor=ACENTO, darkcolor=ACENTO,
                    bordercolor=TRILHO, borderwidth=0, thickness=4)

        # Barra de rolagem só com o polegar, sem as setas das pontas.
        e.layout("Fina.Vertical.TScrollbar",
                 [("Vertical.Scrollbar.trough", {"sticky": "ns", "children": [
                     ("Vertical.Scrollbar.thumb", {"expand": "1", "sticky": "nswe"})]})])
        e.configure("Fina.Vertical.TScrollbar", background="#D3D8E3",
                    troughcolor=CARTAO, bordercolor=CARTAO, lightcolor="#D3D8E3",
                    darkcolor="#D3D8E3", borderwidth=0, relief="flat", width=8)
        e.map("Fina.Vertical.TScrollbar", background=[("active", "#BCC3D2")])

    def _indicador_desenhado(self, estilo: str, elemento: str, fundo: str) -> None:
        """Põe a caixa desenhada no lugar do indicador do tema.

        Um elemento por cor de fundo: a imagem leva o fundo pintado dentro,
        então a caixa do cartão branco não serve para a mesa cinza.

        As imagens ficam presas em `self` de propósito: o Tk só guarda uma
        referência fraca e, sem isso, o coletor as apaga e a caixa some.
        """
        self.caixas[elemento] = (
            _imagem_caixa(False, "#CFD5E2", fundo),
            _imagem_caixa(True, ACENTO, fundo),
            _imagem_caixa(False, "#AEB7CB", fundo),
        )
        desligada, ligada, sob_o_mouse = self.caixas[elemento]
        try:
            self.estilo.element_create(
                elemento, "image", desligada,
                ("selected", ligada),
                ("active", "!selected", sob_o_mouse),
                sticky="", border=0)
        except tk.TclError:
            return                              # já criado: mantém o que existe
        self.estilo.layout(estilo, [
            ("Checkbutton.padding", {"sticky": "nswe", "children": [
                (elemento, {"side": "left", "sticky": ""}),
                ("Checkbutton.focus", {"side": "left", "sticky": "w", "children": [
                    ("Checkbutton.label", {"sticky": "nswe"})]})]})])

    def _centralizar(self, largura: int, altura: int) -> None:
        tela_l = self.raiz.winfo_screenwidth()
        tela_a = self.raiz.winfo_screenheight()
        largura = min(largura, tela_l - 80)
        altura = min(altura, tela_a - 80)
        x = (tela_l - largura) // 2
        y = max(20, (tela_a - altura) // 2 - 20)
        self.raiz.geometry(f"{largura}x{altura}+{x}+{y}")

    # --------------------------------------------------------------- montagem

    def _cartao(self, pai, **empacotar) -> tk.Frame:
        c = tk.Frame(pai, bg=CARTAO, highlightbackground=BORDA,
                     highlightcolor=BORDA, highlightthickness=1, bd=0)
        c.pack(**empacotar)
        return c

    def _rotulo_secao(self, pai, texto: str) -> tk.Label:
        return tk.Label(pai, text=texto, bg=CARTAO, fg=SUAVE, font=self.f_secao)

    def _montar(self) -> None:
        margem = 20

        # ---- cabeçalho
        cabecalho = tk.Frame(self.raiz, bg=FUNDO)
        cabecalho.pack(fill="x", padx=margem, pady=(20, 16))
        titulos = tk.Frame(cabecalho, bg=FUNDO)
        titulos.pack(side="left")
        tk.Label(titulos, text="narrar", bg=FUNDO, fg=TINTA,
                 font=self.f_titulo).pack(anchor="w")
        tk.Label(titulos, text="PDF, Markdown e texto em áudio · tudo offline",
                 bg=FUNDO, fg=SUAVE, font=self.f_subtitulo).pack(anchor="w", pady=(2, 0))

        # O canto direito é da atualização. A voz padrão saiu daqui de
        # propósito: o seletor do cartão “como narrar” já mostra qual está ativa.
        canto = tk.Frame(cabecalho, bg=FUNDO)
        canto.pack(side="right")

        linha_versao = tk.Frame(canto, bg=FUNDO)
        linha_versao.pack(anchor="e")
        self.lbl_versao = tk.Label(linha_versao, text=f"v{atualizacao.versao_atual()}",
                                   bg=FUNDO, fg=SUAVE, font=self.f_peq)
        self.lbl_versao.pack(side="left", padx=(0, 10))
        self.bt_atualizar = ttk.Button(linha_versao, text="Procurar atualização",
                                       style="Miudo.TButton",
                                       command=self._procurar_atualizacao)
        self.bt_atualizar.pack(side="left")

        self.verificar_ao_abrir = tk.BooleanVar(value=self.cfg["verificar_atualizacao"])
        ttk.Checkbutton(canto, text="Verificar ao abrir o app",
                        variable=self.verificar_ao_abrir,
                        style="Mesa.TCheckbutton",
                        command=self._salvar_preferencia_atualizacao).pack(anchor="e",
                                                                          pady=(6, 0))

        # ---- aviso de dependência faltando (só quando roda do fonte)
        ausentes = ambiente.faltando() if not plataforma.congelado() else []
        if ausentes:
            aviso = tk.Frame(self.raiz, bg=AVISO_FUNDO,
                             highlightbackground="#F0DFB4", highlightthickness=1, bd=0)
            aviso.pack(fill="x", padx=margem, pady=(0, 14))
            tk.Label(aviso, text=f"Faltam dependências: {', '.join(ausentes)}",
                     bg=AVISO_FUNDO, fg=AVISO, font=self.f_botao,
                     anchor="w").pack(fill="x", padx=14, pady=(10, 0))
            tk.Label(aviso, text="Sem elas o áudio não é gerado. Instale com "
                                 "pip install -r requirements.txt",
                     bg=AVISO_FUNDO, fg=AVISO, font=self.f_peq,
                     anchor="w").pack(fill="x", padx=14, pady=(2, 10))

        # A partir daqui tudo é empacotado de baixo para cima, com
        # side="bottom": quando a janela encolhe, quem cede espaço é a lista de
        # arquivos — o rodapé, os botões e o registro continuam sempre à vista.
        self._montar_rodape(margem)
        self._montar_registro(margem)
        self._montar_acoes(margem)
        self._montar_opcoes(margem)

        # ---- arquivos (empacotado por último: fica com o espaço que sobrar)
        cartao_arq = self._cartao(self.raiz, fill="both", expand=True,
                                  padx=margem, pady=(0, 14))

        topo_arq = tk.Frame(cartao_arq, bg=CARTAO)
        topo_arq.pack(fill="x", padx=16, pady=(14, 10))
        self._rotulo_secao(topo_arq, "ARQUIVOS EM ENTRADA/").pack(side="left")
        self.lbl_contagem = tk.Label(topo_arq, text="", bg=CARTAO, fg=SUAVE,
                                     font=self.f_peq)
        self.lbl_contagem.pack(side="left", padx=(10, 0))
        ttk.Button(topo_arq, text="↻  Atualizar", style="Miudo.TButton",
                   command=self._listar).pack(side="right")
        ttk.Button(topo_arq, text="+  Adicionar", style="Miudo.TButton",
                   command=self._adicionar).pack(side="right", padx=(0, 8))
        ttk.Button(topo_arq, text="+  Nova pasta", style="Miudo.TButton",
                   command=self._criar_pasta).pack(side="right", padx=(0, 8))

        # ---- migalhas de pão e busca
        barra = tk.Frame(cartao_arq, bg=CARTAO)
        barra.pack(fill="x", padx=16, pady=(0, 10))
        self.trilha = tk.Frame(barra, bg=CARTAO)
        self.trilha.pack(side="left")

        caixa_busca = tk.Frame(barra, bg=CARTAO, highlightbackground=BORDA,
                               highlightcolor=BORDA, highlightthickness=1, bd=0)
        caixa_busca.pack(side="right")
        tk.Label(caixa_busca, text="buscar", bg=CARTAO, fg=SUAVE,
                 font=self.f_peq).pack(side="left", padx=(10, 0))
        self.busca = tk.StringVar()
        tk.Entry(caixa_busca, textvariable=self.busca, width=24, font=self.f_corpo,
                 bg=CARTAO, fg=TINTA, relief="flat", bd=0, highlightthickness=0,
                 insertbackground=TINTA).pack(side="left", padx=(8, 10), pady=7)
        self.busca.trace_add("write", lambda *_: self._busca_mudou())

        # ---- o que fazer com o que está marcado, e a paginação
        # Tudo numa linha só: cada linha de cabeçalho aqui é altura que sai da
        # grade de cartões, que é o que a pessoa realmente precisa ver.
        acoes_arq = tk.Frame(cartao_arq, bg=CARTAO)
        acoes_arq.pack(side="bottom", fill="x", padx=16, pady=(8, 14))
        self.bt_mover = ttk.Button(acoes_arq, text="Mover…",
                                   style="Miudo.TButton", state="disabled",
                                   command=self._mover_selecionados)
        self.bt_mover.pack(side="left")
        self.bt_apagar = ttk.Button(acoes_arq, text="Apagar origem",
                                    style="Miudo.TButton", state="disabled",
                                    command=self._apagar_selecionados)
        self.bt_apagar.pack(side="left", padx=(6, 0))
        self.bt_limpar = ttk.Button(acoes_arq, text="Limpar",
                                    style="Miudo.TButton", state="disabled",
                                    command=self._limpar_selecao)
        self.bt_limpar.pack(side="left", padx=(6, 0))
        self.lbl_selecao = tk.Label(acoes_arq, text="nada marcado", bg=CARTAO,
                                    fg=SUAVE, font=self.f_peq)
        self.lbl_selecao.pack(side="left", padx=(10, 0))

        self.bt_proxima = ttk.Button(acoes_arq, text="›", style="Miudo.TButton",
                                     width=2,
                                     command=lambda: self._virar_pagina(1))
        self.bt_proxima.pack(side="right")
        self.lbl_pagina = tk.Label(acoes_arq, text="", bg=CARTAO, fg=SUAVE,
                                   font=self.f_peq)
        self.lbl_pagina.pack(side="right", padx=6)
        self.bt_anterior = ttk.Button(acoes_arq, text="‹", style="Miudo.TButton",
                                      width=2,
                                      command=lambda: self._virar_pagina(-1))
        self.bt_anterior.pack(side="right")
        ttk.Button(acoes_arq, text="Marcar a página", style="Miudo.TButton",
                   command=self._marcar_pagina).pack(side="right", padx=(0, 12))

        # ---- a grade de cartões
        moldura = tk.Frame(cartao_arq, bg=CARTAO)
        moldura.pack(fill="both", expand=True, padx=16, pady=(0, 0))
        # Altura pedida baixa de propósito: a grade rola por dentro, então é ela
        # que cede espaço quando a janela encolhe — nada aqui fica cortado.
        self.tela = tk.Canvas(moldura, bg=CARTAO, highlightthickness=0, bd=0,
                              height=176)
        rolagem = ttk.Scrollbar(moldura, orient="vertical",
                                style="Fina.Vertical.TScrollbar",
                                command=self.tela.yview)
        self.tela.configure(yscrollcommand=rolagem.set)
        self.tela.pack(side="left", fill="both", expand=True)
        rolagem.pack(side="right", fill="y", padx=(4, 0))
        self.grade = tk.Frame(self.tela, bg=CARTAO)
        self._janela_grade = self.tela.create_window((0, 0), window=self.grade,
                                                     anchor="nw")
        self.grade.bind("<Configure>",
                        lambda _e: self.tela.configure(scrollregion=self.tela.bbox("all")))
        # A grade acompanha a largura do canvas: sem isto ela fica do tamanho do
        # conteúdo e as colunas não se distribuem.
        self.tela.bind("<Configure>",
                       lambda e: self.tela.itemconfigure(self._janela_grade, width=e.width))
        self._ligar_roda(self.tela)

    # ---- opções
    def _montar_opcoes(self, margem: int) -> None:
        cartao_op = self._cartao(self.raiz, side="bottom", fill="x",
                                 padx=margem, pady=(0, 14))
        self._rotulo_secao(cartao_op, "COMO NARRAR").pack(anchor="w", padx=16, pady=(14, 10))

        linha_motor = tk.Frame(cartao_op, bg=CARTAO)
        linha_motor.pack(fill="x", padx=16, pady=(0, 10))
        tk.Label(linha_motor, text="Motor", bg=CARTAO, fg=SUAVE, font=self.f_corpo,
                 width=8, anchor="w").pack(side="left")
        self.engine = tk.StringVar(value=self.cfg["engine"])
        grupo_motor = tk.Frame(linha_motor, bg=TRILHO)
        grupo_motor.pack(side="left")
        for valor, rotulo in ((falar.PIPER, "piper"), (falar.IA, "voz de IA")):
            ttk.Radiobutton(grupo_motor, text=rotulo, value=valor, variable=self.engine,
                            style="Segmento.Toolbutton",
                            command=self._trocar_motor).pack(side="left", padx=1, pady=1)
        self.lbl_motor = tk.Label(linha_motor, text="", bg=CARTAO, fg=SUAVE,
                                  font=self.f_peq)
        self.lbl_motor.pack(side="left", padx=(12, 0))

        # A voz muda com o motor: 'faber' não existe no kokoro nem 'alex' no
        # piper. Os botões desta linha são refeitos a cada troca.
        linha_voz = tk.Frame(cartao_op, bg=CARTAO)
        linha_voz.pack(fill="x", padx=16, pady=(0, 10))
        tk.Label(linha_voz, text="Voz", bg=CARTAO, fg=SUAVE, font=self.f_corpo,
                 width=8, anchor="w").pack(side="left")
        self.voz = tk.StringVar(value=self.cfg["voz"])
        self.voz_ia = tk.StringVar(value=self.cfg["voz_ia"])
        self.grupo_voz = tk.Frame(linha_voz, bg=TRILHO)
        self.grupo_voz.pack(side="left")
        self.bt_amostra = ttk.Button(linha_voz, text="▸  Ouvir amostra",
                                     style="Miudo.TButton", command=self._amostra)
        self.bt_amostra.pack(side="left", padx=(12, 0))

        self.linha_ritmo = tk.Frame(cartao_op, bg=CARTAO)
        tk.Label(self.linha_ritmo, text="Ritmo", bg=CARTAO, fg=SUAVE, font=self.f_corpo,
                 width=8, anchor="w").pack(side="left")
        self.ritmo = tk.StringVar(value=self.cfg["ritmo"])
        grupo_ritmo = tk.Frame(self.linha_ritmo, bg=TRILHO)
        grupo_ritmo.pack(side="left")
        for nome, palavras in (("ok", "168"), ("pausado", "153"), ("calmo", "145")):
            ttk.Radiobutton(grupo_ritmo, text=nome, value=nome, variable=self.ritmo,
                            style="Segmento.Toolbutton",
                            command=self._salvar_preferencia_voz).pack(side="left", padx=1, pady=1)
        tk.Label(self.linha_ritmo, text="pausado ≈ 153 palavras/min, o ritmo de audiolivro",
                 bg=CARTAO, fg=SUAVE, font=self.f_peq).pack(side="left", padx=(12, 0))

        linha_fmt = tk.Frame(cartao_op, bg=CARTAO)
        linha_fmt.pack(fill="x", padx=16, pady=(0, 12))
        tk.Label(linha_fmt, text="Formato", bg=CARTAO, fg=SUAVE, font=self.f_corpo,
                 width=8, anchor="w").pack(side="left")
        disponiveis = plataforma.formatos_de_audio()
        inicial = self.cfg["formato"] if self.cfg["formato"] in disponiveis else disponiveis[0]
        self.formato = tk.StringVar(value=inicial)
        grupo_fmt = tk.Frame(linha_fmt, bg=TRILHO)
        grupo_fmt.pack(side="left")
        for f in disponiveis:
            ttk.Radiobutton(grupo_fmt, text=f, value=f, variable=self.formato,
                            style="Segmento.Toolbutton").pack(side="left", padx=1, pady=1)
        if "mp3" not in disponiveis:
            tk.Label(linha_fmt, text="mp3 precisa do ffmpeg", bg=CARTAO, fg=AVISO,
                     font=self.f_peq).pack(side="left", padx=(12, 0))

        opcoes = tk.Frame(cartao_op, bg=CARTAO)
        opcoes.pack(fill="x", padx=16, pady=(0, 14))
        self.guardar_texto = tk.BooleanVar(value=True)
        self.usar_pronuncia = tk.BooleanVar(value=self.cfg["aplicar_pronuncia"])
        ttk.Checkbutton(opcoes, text="Salvar também o texto limpo em texto/",
                        variable=self.guardar_texto,
                        style="Cartao.TCheckbutton").pack(anchor="w")
        n = len(caminhos.pronuncia())
        ttk.Checkbutton(opcoes, text=f"Aplicar a tabela de pronúncia ({n} entradas)",
                        variable=self.usar_pronuncia,
                        style="Cartao.TCheckbutton").pack(anchor="w")

        self._cartao_opcoes = cartao_op
        self._linha_opcoes = opcoes
        self._trocar_motor()            # desenha voz e ritmo do motor ativo

    # ------------------------------------------------------- onde salvar

    def _perguntar_colisao(self, destino: Path, restantes: int) -> tuple[str, bool]:
        """Sobrescrever, indexar ou cancelar. Devolve (escolha, vale_para_todos).

        Caixa própria porque o messagebox só dá dois ou três botões fixos, e
        aqui são três ações mais a opção de repetir a resposta nos próximos.
        """
        janela = tk.Toplevel(self.raiz)
        janela.title("narrar")
        janela.configure(bg=CARTAO)
        janela.resizable(False, False)
        janela.transient(self.raiz)

        escolha = {"acao": "c", "todos": False}

        tk.Label(janela, text="Esse arquivo já existe", bg=CARTAO, fg=TINTA,
                 font=self.f_botao).pack(anchor="w", padx=20, pady=(18, 4))
        tk.Label(janela, text=destino.name, bg=CARTAO, fg=SUAVE, font=self.f_corpo,
                 wraplength=440, justify="left").pack(anchor="w", padx=20)
        tk.Label(janela, text=f"Com índice ele vira:  {caminhos.com_indice(destino).name}",
                 bg=CARTAO, fg=SUAVE, font=self.f_peq,
                 wraplength=440, justify="left").pack(anchor="w", padx=20, pady=(8, 0))

        para_todos = tk.BooleanVar(value=False)
        if restantes > 0:
            ttk.Checkbutton(janela,
                            text=f"Fazer o mesmo com os próximos {restantes}",
                            variable=para_todos,
                            style="Cartao.TCheckbutton").pack(anchor="w", padx=20,
                                                              pady=(12, 0))

        def responder(acao: str) -> None:
            escolha["acao"] = acao
            escolha["todos"] = para_todos.get()
            janela.destroy()

        linha = tk.Frame(janela, bg=CARTAO)
        linha.pack(fill="x", padx=20, pady=(16, 18))
        ttk.Button(linha, text="Cancelar", style="Miudo.TButton",
                   command=lambda: responder("c")).pack(side="left")
        ttk.Button(linha, text="Sobrescrever", style="Miudo.TButton",
                   command=lambda: responder("s")).pack(side="right")
        ttk.Button(linha, text="Salvar com índice", style="Miudo.TButton",
                   command=lambda: responder("i")).pack(side="right", padx=(0, 8))

        janela.bind("<Escape>", lambda _: responder("c"))
        janela.update_idletasks()
        x = self.raiz.winfo_rootx() + (self.raiz.winfo_width() - janela.winfo_width()) // 2
        y = self.raiz.winfo_rooty() + 140
        janela.geometry(f"+{max(x, 0)}+{max(y, 0)}")
        janela.grab_set()
        self.raiz.wait_window(janela)
        return escolha["acao"], escolha["todos"]

    def _definir_saida(self, sugerido: Path, memoria: dict,
                       restantes: int = 0) -> Path | None:
        """Resolve a colisão de um destino. None quando é para cancelar."""
        if not sugerido.exists():
            return sugerido
        acao = memoria.get("politica")
        if acao is None:
            acao, todos = self._perguntar_colisao(sugerido, restantes)
            if todos:
                memoria["politica"] = acao
        if acao == "c":
            return None
        if acao == "s":
            return sugerido
        return caminhos.com_indice(sugerido)

    def _escolher_onde_salvar(self, alvos: list, formato: str) -> list | None:
        """Pergunta onde gravar e devolve [(arquivo, áudio, texto)] já resolvido.

        Roda na thread da janela: caixa de diálogo aberta de dentro da thread
        de trabalho travaria o Tk. Por isso todo destino é decidido aqui,
        antes de a síntese começar — e não no meio dela.
        """
        caminhos.SAIDA.mkdir(parents=True, exist_ok=True)

        if len(alvos) == 1:
            escolhido = filedialog.asksaveasfilename(
                parent=self.raiz, title="Salvar o áudio como",
                initialdir=str(caminhos.SAIDA),
                initialfile=f"{alvos[0].stem}.{formato}",
                defaultextension=f".{formato}",
                confirmoverwrite=False)     # a pergunta de colisão é a nossa
            if not escolhido:
                return None
            destinos = [Path(escolhido)]
        else:
            pasta = filedialog.askdirectory(
                parent=self.raiz, initialdir=str(caminhos.SAIDA),
                title=f"Onde salvar os {len(alvos)} áudios")
            if not pasta:
                return None
            destinos = [Path(pasta) / f"{a.stem}.{formato}" for a in alvos]

        memoria: dict = {}
        plano = []
        for i, (arq, destino) in enumerate(zip(alvos, destinos)):
            restantes = len(alvos) - i - 1
            audio = self._definir_saida(destino, memoria, restantes)
            if audio is None:
                if memoria.get("politica") == "c":
                    return None             # cancelou para todos
                continue                    # cancelou só este
            texto = None
            if self.guardar_texto.get():
                texto = self._definir_saida(caminhos.TEXTO / f"{arq.stem}.md",
                                            memoria, restantes)
                if texto is None:
                    if memoria.get("politica") == "c":
                        return None
                    continue
            plano.append((arq, audio, texto))
        return plano or None

    def _escolher_onde_salvar_texto(self, alvos: list) -> list | None:
        """Onde gravar os .md do "Converter". Mesmo fluxo do áudio."""
        caminhos.TEXTO.mkdir(parents=True, exist_ok=True)

        if len(alvos) == 1:
            escolhido = filedialog.asksaveasfilename(
                parent=self.raiz, title="Salvar o texto como",
                initialdir=str(caminhos.TEXTO),
                initialfile=f"{alvos[0].stem}.md",
                defaultextension=".md", confirmoverwrite=False)
            if not escolhido:
                return None
            destinos = [Path(escolhido)]
        else:
            pasta = filedialog.askdirectory(
                parent=self.raiz, initialdir=str(caminhos.TEXTO),
                title=f"Onde salvar os {len(alvos)} textos")
            if not pasta:
                return None
            destinos = [Path(pasta) / f"{a.stem}.md" for a in alvos]

        memoria: dict = {}
        plano = []
        for i, (arq, destino) in enumerate(zip(alvos, destinos)):
            final = self._definir_saida(destino, memoria, len(alvos) - i - 1)
            if final is None:
                if memoria.get("politica") == "c":
                    return None
                continue
            plano.append((arq, final))
        return plano or None

    def _confirmar_modelo_ia(self) -> bool:
        """Pergunta sobre o download de 338 MB. Roda na thread da janela.

        Perguntar de dentro da thread de trabalho travaria o Tk: caixa modal
        só pode ser aberta por quem é dono do laço de eventos.
        """
        from . import vozes_ia

        if vozes_ia.instalado():
            return True
        mb = vozes_ia.falta_baixar() / 1e6
        return messagebox.askyesno(
            "narrar",
            f"A voz de IA precisa baixar o modelo dela ({mb:.0f} MB), "
            "uma única vez.\n\nBaixar agora?")

    def _garantir_modelo_ia(self) -> bool:
        """Baixa o modelo, já autorizado. Roda na thread de trabalho."""
        from . import vozes_ia

        if vozes_ia.instalado():
            return True
        self._estado("baixando o modelo da voz de IA…", ACENTO)
        try:
            vozes_ia.baixar(progresso=lambda lido, total:
                            self.fila.put(("progresso", (lido, total))))
        except vozes_ia.VozIAError as e:
            self.fila.put(("erro", f"Não consegui baixar o modelo da voz de IA:\n\n{e}"))
            return False
        self._diga("  modelo da voz de IA pronto", "ok")
        return True

    def _voz_atual(self) -> str:
        """A voz do motor ativo — cada um tem o seu conjunto de nomes."""
        return self.voz_ia.get() if self.engine.get() == falar.IA else self.voz.get()

    def _trocar_motor(self) -> None:
        """Redesenha a linha de voz e mostra o ritmo só quando é voz de IA."""
        from . import vozes_ia

        for filho in self.grupo_voz.winfo_children():
            filho.destroy()

        de_ia = self.engine.get() == falar.IA
        if de_ia:
            nomes, variavel = vozes_ia.vozes_disponiveis(), self.voz_ia
            if self.voz_ia.get() not in nomes:
                self.voz_ia.set(vozes_ia.VOZ_PADRAO)
            baixado = vozes_ia.instalado()
            self.lbl_motor.configure(
                text="mais natural, ~4x tempo real" if baixado else
                     f"baixa {vozes_ia.falta_baixar() / 1e6:.0f} MB no 1º uso")
        else:
            nomes, variavel = caminhos.vozes_instaladas(), self.voz
            if self.voz.get() not in nomes and nomes:
                self.voz.set(nomes[0])
            self.lbl_motor.configure(text="rápido, já instalado")

        for v in nomes:
            ttk.Radiobutton(self.grupo_voz, text=v, value=v, variable=variavel,
                            style="Segmento.Toolbutton",
                            command=self._salvar_preferencia_voz).pack(side="left",
                                                                       padx=1, pady=1)

        # A linha de ritmo só existe para a voz de IA; o piper não a usa.
        if de_ia:
            self.linha_ritmo.pack(fill="x", padx=16, pady=(0, 10),
                                  before=self._linha_opcoes)
        else:
            self.linha_ritmo.pack_forget()

        self._salvar_preferencia_voz()

    def _salvar_preferencia_voz(self) -> None:
        """Guarda motor, voz e ritmo, para a próxima abertura já vir assim."""
        self.cfg["engine"] = self.engine.get()
        self.cfg["voz"] = self.voz.get()
        self.cfg["voz_ia"] = self.voz_ia.get()
        self.cfg["ritmo"] = self.ritmo.get()
        caminhos.salvar_config(self.cfg)

    # ---- ações
    def _montar_acoes(self, margem: int) -> None:
        acoes = tk.Frame(self.raiz, bg=FUNDO)
        self.bt_narrar = ttk.Button(acoes, text="Narrar", style="Acento.TButton",
                                    command=self._narrar)
        self.bt_narrar.pack(side="left")
        self.bt_converter = ttk.Button(acoes, text="Só converter para texto",
                                       style="Claro.TButton", command=self._converter)
        self.bt_converter.pack(side="left", padx=(10, 0))
        ttk.Button(acoes, text="Abrir saída", style="Claro.TButton",
                   command=lambda: self._abrir(caminhos.SAIDA)).pack(side="right")
        self.bt_tocar = ttk.Button(acoes, text="▸  Tocar último", style="Claro.TButton",
                                   command=self._tocar, state="disabled")
        self.bt_tocar.pack(side="right", padx=(0, 10))

        # Altura fixa para a barra aparecer e sumir sem empurrar o resto.
        self.trilho_progresso = tk.Frame(self.raiz, bg=FUNDO, height=14)
        self.trilho_progresso.pack(side="bottom", fill="x", padx=margem)
        self.trilho_progresso.pack_propagate(False)
        self.barra_progresso = ttk.Progressbar(
            self.trilho_progresso, mode="indeterminate",
            style="Fina.Horizontal.TProgressbar")

        # Empacotado depois da barra, de propósito: com side="bottom", quem é
        # empacotado por último fica por cima — os botões acima do progresso.
        acoes.pack(side="bottom", fill="x", padx=margem, pady=(0, 4))

    # ---- registro
    def _montar_registro(self, margem: int) -> None:
        cartao_log = self._cartao(self.raiz, side="bottom", fill="x",
                                  padx=margem, pady=(0, 12))
        self._rotulo_secao(cartao_log, "ATIVIDADE").pack(anchor="w", padx=16, pady=(14, 8))
        moldura_log = tk.Frame(cartao_log, bg=CARTAO)
        moldura_log.pack(fill="both", expand=True, padx=16, pady=(0, 16))
        self.log = tk.Text(moldura_log, height=4, wrap="word", state="disabled",
                           font=self.f_log, background=CARTAO, foreground="#4A5163",
                           relief="flat", borderwidth=0, highlightthickness=0,
                           padx=2, pady=2, spacing1=1, spacing3=2, cursor="arrow")
        rol_log = ttk.Scrollbar(moldura_log, orient="vertical",
                                style="Fina.Vertical.TScrollbar", command=self.log.yview)
        self.log.configure(yscrollcommand=rol_log.set)
        self.log.pack(side="left", fill="both", expand=True)
        rol_log.pack(side="right", fill="y", padx=(4, 0))
        self.log.tag_configure("titulo", foreground=TINTA, font=self.f_log_forte,
                               spacing1=8)
        self.log.tag_configure("ok", foreground=SUCESSO)
        self.log.tag_configure("erro", foreground=ERRO)
        self.log.tag_configure("aviso", foreground=AVISO)
        self.log.tag_configure("suave", foreground=SUAVE)

    # ---- rodapé
    def _montar_rodape(self, margem: int) -> None:
        rodape = tk.Frame(self.raiz, bg=FUNDO)
        rodape.pack(side="bottom", fill="x", padx=margem, pady=(0, 16))
        self.ponto = tk.Label(rodape, text="●", bg=FUNDO, fg=SUCESSO, font=(self.f_peq[0], 8))
        self.ponto.pack(side="left")
        self.status = tk.Label(rodape, text="pronto", bg=FUNDO, fg=SUAVE,
                               font=self.f_peq, anchor="w")
        self.status.pack(side="left", padx=(6, 0))

    # --------------------------------------------------------------- auxiliar

    def _escrever(self, texto: str, tag: str | None = None) -> None:
        self.log.configure(state="normal")
        self.log.insert("end", texto + "\n", tag or ())
        self.log.see("end")
        self.log.configure(state="disabled")

    def _definir_status(self, texto: str, cor: str = SUAVE) -> None:
        self.status.configure(text=texto)
        self.ponto.configure(fg=cor)

    # ----------------------------------------------------- a visão da entrada

    def _aqui(self) -> Path:
        """A pasta que está aberta, em caminho absoluto."""
        return caminhos.ENTRADA / self.pasta_atual

    def _termo(self) -> str:
        return self.busca.get().strip().lower()

    def _busca_mudou(self) -> None:
        """Relista depois de uma pausa: buscar a cada tecla varreria o disco."""
        if self._tarefa_busca is not None:
            self.raiz.after_cancel(self._tarefa_busca)
        self._tarefa_busca = self.raiz.after(180, self._aplicar_busca)

    def _aplicar_busca(self) -> None:
        self._tarefa_busca = None
        self.pagina = 0
        self._listar()

    def _de_entrada(self, pasta: Path) -> list[Path]:
        return sorted((p for p in pasta.iterdir()
                       if p.is_file() and p.suffix.lower() in extrair.SUPORTADOS),
                      key=lambda p: p.name.lower())

    def _listar(self) -> None:
        """Recarrega o que está à vista: a pasta aberta ou o que a busca achou.

        Com busca, a varredura é de toda a entrada — quem digita um nome quer o
        arquivo, não importa em que pasta ele foi guardado.
        """
        termo = self._termo()
        if termo:
            self.pastas = []
            self.arquivos = sorted(
                (p for p in caminhos.ENTRADA.rglob("*")
                 if p.is_file() and p.suffix.lower() in extrair.SUPORTADOS
                 and termo in p.name.lower()),
                key=lambda p: str(p.relative_to(caminhos.ENTRADA)).lower())
        elif self._aqui().is_dir():
            self.pastas = sorted((p for p in self._aqui().iterdir() if p.is_dir()),
                                 key=lambda p: p.name.lower())
            self.arquivos = self._de_entrada(self._aqui())
        else:
            self.pasta_atual = Path(".")    # a pasta aberta sumiu por fora do app
            self.pastas = sorted((p for p in caminhos.ENTRADA.iterdir() if p.is_dir()),
                                 key=lambda p: p.name.lower())
            self.arquivos = self._de_entrada(caminhos.ENTRADA)

        self.selecionados = {p for p in self.selecionados if p.is_file()}
        self.itens = ([("pasta", p) for p in self.pastas]
                      + [("arquivo", p) for p in self.arquivos])
        self.pagina = max(0, min(self.pagina, self._total_paginas() - 1))

        partes = []
        if self.pastas:
            partes.append(f"{len(self.pastas)} pasta(s)")
        partes.append(f"{len(self.arquivos)} arquivo(s)" if self.arquivos
                      else "nenhum arquivo")
        self.lbl_contagem.configure(text=" · ".join(partes))

        self._desenhar_trilha()
        self._desenhar_cartoes()
        self._mostrar_selecao()

    def _total_paginas(self) -> int:
        return max(1, -(-len(self.itens) // ITENS_POR_PAGINA))

    def _pagina_atual(self) -> list[tuple[str, Path]]:
        inicio = self.pagina * ITENS_POR_PAGINA
        return self.itens[inicio:inicio + ITENS_POR_PAGINA]

    def _virar_pagina(self, passo: int) -> None:
        nova = self.pagina + passo
        if 0 <= nova < self._total_paginas():
            self.pagina = nova
            self._desenhar_cartoes()
            self.tela.yview_moveto(0)

    def _entrar(self, rel: Path) -> None:
        """Abre uma pasta da entrada. `rel` é relativo a caminhos.ENTRADA."""
        self.pasta_atual = rel
        self.pagina = 0
        if self._termo():
            self.busca.set("")              # o trace da busca relista
            return
        self._listar()
        self.tela.yview_moveto(0)

    def _desenhar_trilha(self) -> None:
        """As migalhas de pão: entrada › pasta › subpasta, clicáveis."""
        for filho in self.trilha.winfo_children():
            filho.destroy()

        if self._termo():
            tk.Label(self.trilha, text=f"resultados para “{self.busca.get().strip()}” "
                                       "em toda a entrada/",
                     bg=CARTAO, fg=SUAVE, font=self.f_peq).pack(side="left")
            return

        caminho = Path(".")
        degraus = [("entrada", caminho)]
        for parte in self.pasta_atual.parts:
            caminho = caminho / parte
            degraus.append((parte, caminho))
        for i, (rotulo, destino) in enumerate(degraus):
            if i:
                tk.Label(self.trilha, text="›", bg=CARTAO, fg=SUAVE,
                         font=self.f_peq).pack(side="left", padx=5)
            ultimo = i == len(degraus) - 1
            lbl = tk.Label(self.trilha, text=rotulo, bg=CARTAO,
                           fg=TINTA if ultimo else ACENTO,
                           font=self.f_secao if ultimo else self.f_peq,
                           cursor="" if ultimo else "hand2")
            lbl.pack(side="left")
            if not ultimo:
                lbl.bind("<Button-1>", lambda _e, d=destino: self._entrar(d))

    # ------------------------------------------------------------- os cartões

    def _ligar_roda(self, widget) -> None:
        """Roda do mouse rolando a grade, inclusive sobre os cartões.

        Sem isto o Tk entrega a roda ao widget sob o ponteiro, e passar o mouse
        por cima de um cartão trava a rolagem.
        """
        widget.bind("<MouseWheel>", self._rolar)
        widget.bind("<Button-4>", self._rolar)
        widget.bind("<Button-5>", self._rolar)

    def _rolar(self, evento) -> None:
        numero = getattr(evento, "num", 0)
        if numero in (4, 5):
            passo = -2 if numero == 4 else 2
        else:
            passo = -2 if getattr(evento, "delta", 0) > 0 else 2
        self.tela.yview_scroll(passo, "units")

    def _ligar_cartao(self, widget, clique) -> None:
        """Faz o cartão inteiro reagir: o clique cai no filho, não no pai.

        A caixa de seleção fica de fora — ela já trata o próprio clique, e
        ligá-la aqui marcaria e desmarcaria na mesma batida.
        """
        if isinstance(widget, ttk.Checkbutton):
            self._ligar_roda(widget)
            return
        widget.bind("<Button-1>", clique)
        self._ligar_roda(widget)
        for filho in widget.winfo_children():
            self._ligar_cartao(filho, clique)

    def _ligar_menu(self, widget, menu) -> None:
        """Botão direito no cartão inteiro, filhos incluídos."""
        widget.bind("<Button-3>", menu)
        for filho in widget.winfo_children():
            self._ligar_menu(filho, menu)

    def _desenhar_cartoes(self) -> None:
        for filho in self.grade.winfo_children():
            filho.destroy()
        for c in range(COLUNAS):
            self.grade.grid_columnconfigure(c, weight=1, uniform="cartoes")

        pagina = self._pagina_atual()
        if not pagina:
            tk.Label(self.grade, text=self._texto_de_vazio(), bg=CARTAO, fg=SUAVE,
                     font=self.f_corpo, justify="left").grid(
                         row=0, column=0, columnspan=COLUNAS, sticky="w",
                         padx=2, pady=24)
        for i, (tipo, caminho) in enumerate(pagina):
            cartao = (self._cartao_de_pasta(caminho) if tipo == "pasta"
                      else self._cartao_de_arquivo(caminho))
            cartao.grid(row=i // COLUNAS, column=i % COLUNAS, sticky="nsew",
                        padx=(0, 8), pady=(0, 6))

        # A região de rolagem tem de ser refeita aqui: o <Configure> da grade
        # avisa quando ela muda de tamanho, e trocar de página pode manter o
        # mesmo tamanho com conteúdo diferente.
        self.grade.update_idletasks()
        self.tela.configure(scrollregion=self.tela.bbox("all"))

        total = self._total_paginas()
        self.lbl_pagina.configure(
            text=f"página {self.pagina + 1} de {total} · {len(self.itens)} item(ns)")
        self.bt_anterior.configure(state="normal" if self.pagina else "disabled")
        self.bt_proxima.configure(
            state="normal" if self.pagina + 1 < total else "disabled")

    def _texto_de_vazio(self) -> str:
        if self._termo():
            return "Nenhum arquivo com esse nome."
        if self.pasta_atual == Path("."):
            return ("entrada/ está vazia — use “+ Adicionar” ou copie um "
                    ".pdf, .md ou .txt para cá.")
        return "Esta pasta está vazia."

    def _encurtar(self, texto: str, linhas: int = LINHAS_DO_NOME) -> str:
        """Corta o nome que não cabe nas linhas reservadas do cartão.

        Todo cartão tem a mesma altura para a fileira não estourar a grade; sem
        cortar, o nome comprido só desapareceria embaixo, sem aviso. A medida é
        aproximada de propósito — a quebra de linha desperdiça um pedaço da
        última, e o fator abaixo é a margem para isso.
        """
        cabe = LARGURA_DO_NOME * linhas * 0.9
        if self._medidor.measure(texto) <= cabe:
            return texto
        while texto and self._medidor.measure(texto + "…") > cabe:
            texto = texto[:-1]
        return texto.rstrip() + "…"

    def _corpo_do_cartao(self, c: tk.Frame, fundo: str, nome: str, legenda: str,
                         etiqueta: dict) -> tk.Frame:
        """O miolo comum aos dois cartões: etiqueta, nome e legenda.

        Devolve a coluna do texto para quem quiser pôr algo antes dela — a
        caixa de seleção do arquivo entra à esquerda, a pasta não tem.
        """
        linha = tk.Frame(c, bg=fundo)
        linha.pack(fill="x", padx=12, pady=(7, 9))
        tk.Label(linha, **etiqueta).pack(side="right", anchor="n")
        texto = tk.Frame(linha, bg=fundo)
        texto.pack(side="left", fill="x", expand=True)
        tk.Label(texto, text=self._encurtar(nome), bg=fundo, fg=TINTA,
                 font=self.f_corpo, wraplength=LARGURA_DO_NOME,
                 height=LINHAS_DO_NOME, justify="left", anchor="nw").pack(fill="x")
        tk.Label(texto, text=legenda, bg=fundo, fg=SUAVE, font=self.f_peq,
                 anchor="w").pack(fill="x")
        return texto

    def _cartao_de_pasta(self, caminho: Path) -> tk.Frame:
        dentro = sum(1 for p in caminho.rglob("*")
                     if p.is_file() and p.suffix.lower() in extrair.SUPORTADOS)
        c = tk.Frame(self.grade, bg=ACENTO_FRACO, highlightbackground="#D7DCFF",
                     highlightcolor="#D7DCFF", highlightthickness=1, bd=0,
                     cursor="hand2")
        self._corpo_do_cartao(c, ACENTO_FRACO, caminho.name,
                              f"{dentro} arquivo(s) · abrir",
                              {"text": "PASTA", "bg": ACENTO_FRACO, "fg": ACENTO,
                               "font": self.f_secao})

        rel = caminho.relative_to(caminhos.ENTRADA)
        self._ligar_cartao(c, lambda _e, d=rel: self._entrar(d))
        self._ligar_menu(c, lambda e, p=caminho: self._menu_da_pasta(e, p))
        return c

    def _cartao_de_arquivo(self, caminho: Path) -> tk.Frame:
        marcado = caminho in self.selecionados
        c = tk.Frame(self.grade, bg=CARTAO,
                     highlightbackground=ACENTO if marcado else BORDA,
                     highlightcolor=ACENTO if marcado else BORDA,
                     highlightthickness=1, bd=0, cursor="hand2")

        legenda = _tamanho_legivel(caminho.stat().st_size)
        pasta = caminho.parent.relative_to(caminhos.ENTRADA)
        if pasta != self.pasta_atual:       # veio da busca: diga de onde
            legenda += f" · {pasta}" if str(pasta) != "." else " · entrada/"
        texto = self._corpo_do_cartao(
            c, CARTAO, caminho.name, legenda,
            {"text": caminho.suffix.lstrip(".").upper(), "bg": TRILHO,
             "fg": SUAVE, "font": self.f_peq, "padx": 6})

        var = tk.BooleanVar(value=marcado)
        caixa = ttk.Checkbutton(texto.master, variable=var,
                                style="Cartao.TCheckbutton",
                                command=lambda: self._marcar(caminho, var.get(), c))
        caixa.pack(side="left", anchor="n", before=texto)
        caixa.var = var                     # o Tk só guarda referência fraca
        texto.pack_configure(padx=(8, 6))

        def clicar(_e, p=caminho, v=var, cartao=c):
            v.set(not v.get())
            self._marcar(p, v.get(), cartao)

        self._ligar_cartao(c, clicar)
        return c

    # ------------------------------------------------------------- a seleção

    def _marcar(self, caminho: Path, marcado: bool, cartao: tk.Frame) -> None:
        if marcado:
            self.selecionados.add(caminho)
        else:
            self.selecionados.discard(caminho)
        cor = ACENTO if marcado else BORDA
        cartao.configure(highlightbackground=cor, highlightcolor=cor)
        self._mostrar_selecao()

    def _marcar_pagina(self) -> None:
        """Marca os arquivos da página; se já estão todos, desmarca."""
        na_pagina = [c for tipo, c in self._pagina_atual() if tipo == "arquivo"]
        if not na_pagina:
            return
        if all(c in self.selecionados for c in na_pagina):
            self.selecionados.difference_update(na_pagina)
        else:
            self.selecionados.update(na_pagina)
        self._desenhar_cartoes()
        self._mostrar_selecao()

    def _limpar_selecao(self) -> None:
        self.selecionados.clear()
        self._desenhar_cartoes()
        self._mostrar_selecao()

    def _mostrar_selecao(self) -> None:
        sel = self._selecionados()
        estado = "normal" if sel else "disabled"
        for b in (self.bt_mover, self.bt_apagar, self.bt_limpar):
            b.configure(state=estado)
        if not sel:
            self.lbl_selecao.configure(text="nada marcado")
            self._definir_status("pronto")
            return
        total = sum(a.stat().st_size for a in sel)
        texto = f"{len(sel)} marcado(s) · {_tamanho_legivel(total)}"
        self.lbl_selecao.configure(text=texto)
        self._definir_status(texto, ACENTO)

    def _selecionados(self) -> list[Path]:
        """O que está marcado, em qualquer pasta — a marca sobrevive à navegação."""
        return sorted((p for p in self.selecionados if p.is_file()),
                      key=lambda p: str(p).lower())

    def _saudacao(self) -> None:
        """Primeira linha do registro, para o painel não abrir vazio."""
        if not self.itens:
            self._escrever("entrada/ está vazia — use “+ Adicionar” ou copie um "
                           f".pdf, .md ou .txt para {caminhos.ENTRADA}", "suave")
            return
        self._escrever("Marque um ou mais cartões e clique em Narrar. A marca "
                       "acompanha você ao trocar de pasta, buscar ou virar de "
                       "página.", "suave")

    # --------------------------------------------------- organizar a entrada

    def _adicionar(self) -> None:
        escolhidos = filedialog.askopenfilenames(
            title="Escolha os arquivos",
            filetypes=[("PDF, Markdown e texto", "*.pdf *.md *.txt *.markdown"),
                       ("Todos", "*.*")])
        onde = self._aqui()
        onde.mkdir(parents=True, exist_ok=True)
        for c in escolhidos:
            origem = Path(c)
            destino = onde / origem.name
            if destino.exists():
                self._escrever(f"já existe em {_mostrar(onde)}/: {origem.name}", "aviso")
                continue
            shutil.copy2(origem, destino)
            self._escrever(f"copiado para {_mostrar(onde)}/: {origem.name}", "ok")
        self._listar()

    def _criar_pasta(self) -> None:
        """Cria uma subpasta dentro da que está aberta."""
        nome = simpledialog.askstring(
            "narrar", f"Nome da nova pasta dentro de {_mostrar(self._aqui())}/:",
            parent=self.raiz)
        if not nome:
            return
        nome = nome.strip().strip("/\\")
        if not nome or nome in (".", "..") or "/" in nome or "\\" in nome:
            messagebox.showwarning("narrar", "Esse nome de pasta não serve.")
            return
        destino = self._aqui() / nome
        if destino.exists():
            messagebox.showwarning("narrar", f"Já existe “{nome}” aqui.")
            return
        destino.mkdir(parents=True)
        self._escrever(f"pasta criada: {_mostrar(destino)}/", "ok")
        self._listar()

    def _pastas_da_entrada(self) -> list[Path]:
        """A entrada e todas as suas subpastas, para escolher destino."""
        return [caminhos.ENTRADA] + sorted(
            (p for p in caminhos.ENTRADA.rglob("*") if p.is_dir()),
            key=lambda p: str(p).lower())

    def _escolher_pasta(self, quantos: int) -> Path | None:
        """Lista as pastas da entrada e devolve a escolhida. None é cancelar."""
        pastas = self._pastas_da_entrada()
        janela = tk.Toplevel(self.raiz)
        janela.title("narrar")
        janela.configure(bg=CARTAO)
        janela.transient(self.raiz)

        tk.Label(janela, text=f"Mover {quantos} arquivo(s) para qual pasta?",
                 bg=CARTAO, fg=TINTA, font=self.f_botao).pack(anchor="w", padx=20,
                                                              pady=(18, 10))
        moldura = tk.Frame(janela, bg=CARTAO)
        moldura.pack(fill="both", expand=True, padx=20)
        lista = tk.Listbox(moldura, height=min(12, max(4, len(pastas))), width=48,
                           font=self.f_corpo, bg=CARTAO, fg=TINTA, relief="flat",
                           highlightthickness=1, highlightbackground=BORDA,
                           selectbackground=ACENTO_FRACO, selectforeground=TINTA,
                           activestyle="none", bd=0)
        rol = ttk.Scrollbar(moldura, orient="vertical",
                            style="Fina.Vertical.TScrollbar", command=lista.yview)
        lista.configure(yscrollcommand=rol.set)
        lista.pack(side="left", fill="both", expand=True)
        rol.pack(side="right", fill="y", padx=(4, 0))
        for p in pastas:
            rotulo = ("entrada/  (raiz)" if p == caminhos.ENTRADA
                      else str(p.relative_to(caminhos.ENTRADA)))
            lista.insert("end", rotulo)
        lista.selection_set(0)
        lista.focus_set()

        escolha: dict[str, Path | None] = {"pasta": None}

        def confirmar(_e=None) -> None:
            sel = lista.curselection()
            if sel:
                escolha["pasta"] = pastas[sel[0]]
            janela.destroy()

        lista.bind("<Double-Button-1>", confirmar)
        lista.bind("<Return>", confirmar)
        linha = tk.Frame(janela, bg=CARTAO)
        linha.pack(fill="x", padx=20, pady=(14, 18))
        ttk.Button(linha, text="Cancelar", style="Miudo.TButton",
                   command=janela.destroy).pack(side="left")
        ttk.Button(linha, text="Mover", style="Miudo.TButton",
                   command=confirmar).pack(side="right")

        janela.bind("<Escape>", lambda _: janela.destroy())
        janela.update_idletasks()
        x = self.raiz.winfo_rootx() + (self.raiz.winfo_width() - janela.winfo_width()) // 2
        y = self.raiz.winfo_rooty() + 120
        janela.geometry(f"+{max(x, 0)}+{max(y, 0)}")
        janela.grab_set()
        self.raiz.wait_window(janela)
        return escolha["pasta"]

    def _mover_selecionados(self) -> None:
        alvos = self._selecionados()
        if not alvos:
            return
        destino = self._escolher_pasta(len(alvos))
        if destino is None:
            return
        movidos = 0
        for arq in alvos:
            if arq.parent == destino:
                continue
            alvo = destino / arq.name
            if alvo.exists():
                self._escrever(f"já existe em {_mostrar(destino)}/: {arq.name}", "aviso")
                continue
            try:
                shutil.move(str(arq), str(alvo))
            except OSError as e:
                self._escrever(f"não consegui mover {arq.name}: {e}", "erro")
                continue
            self.selecionados.discard(arq)
            self.selecionados.add(alvo)
            movidos += 1
        if movidos:
            self._escrever(f"{movidos} arquivo(s) movido(s) para "
                           f"{_mostrar(destino)}/", "ok")
        self._listar()

    def _apagar_selecionados(self) -> None:
        alvos = self._selecionados()
        if not alvos:
            return
        nomes = "\n".join(f"  {_mostrar(a)}" for a in alvos[:8])
        if len(alvos) > 8:
            nomes += f"\n  … e mais {len(alvos) - 8}"
        if not messagebox.askyesno(
                "narrar",
                f"Apagar {len(alvos)} arquivo(s) de origem do disco?\n"
                f"Isso não pode ser desfeito — o áudio já gerado em saida/ fica.\n\n{nomes}"):
            return
        apagados = 0
        for arq in alvos:
            try:
                arq.unlink()
            except OSError as e:
                self._escrever(f"não consegui apagar {arq.name}: {e}", "erro")
                continue
            self.selecionados.discard(arq)
            apagados += 1
        if apagados:
            self._escrever(f"{apagados} arquivo(s) de origem apagado(s)", "aviso")
        self._listar()

    def _menu_da_pasta(self, evento, caminho: Path) -> None:
        """Botão direito na pasta: abrir, renomear ou apagar."""
        menu = tk.Menu(self.raiz, tearoff=0, bg=CARTAO, fg=TINTA,
                       activebackground=ACENTO_FRACO, activeforeground=TINTA,
                       font=self.f_corpo, bd=0)
        rel = caminho.relative_to(caminhos.ENTRADA)
        menu.add_command(label="Abrir", command=lambda: self._entrar(rel))
        menu.add_command(label="Renomear…", command=lambda: self._renomear_pasta(caminho))
        menu.add_command(label="Apagar pasta…", command=lambda: self._apagar_pasta(caminho))
        menu.tk_popup(evento.x_root, evento.y_root)
        menu.grab_release()

    def _renomear_pasta(self, caminho: Path) -> None:
        nome = simpledialog.askstring("narrar", "Novo nome da pasta:",
                                      initialvalue=caminho.name, parent=self.raiz)
        if not nome:
            return
        nome = nome.strip().strip("/\\")
        if not nome or nome in (".", "..") or "/" in nome or "\\" in nome:
            messagebox.showwarning("narrar", "Esse nome de pasta não serve.")
            return
        destino = caminho.with_name(nome)
        if destino == caminho:
            return
        if destino.exists():
            messagebox.showwarning("narrar", f"Já existe “{nome}” aqui.")
            return
        try:
            caminho.rename(destino)
        except OSError as e:
            messagebox.showerror("narrar", f"Não consegui renomear:\n\n{e}")
            return
        # A marca aponta para o caminho antigo: refaz nos arquivos que mudaram.
        self.selecionados = {destino / p.relative_to(caminho)
                             if caminho in p.parents else p
                             for p in self.selecionados}
        self._escrever(f"pasta renomeada: {_mostrar(destino)}/", "ok")
        self._listar()

    def _apagar_pasta(self, caminho: Path) -> None:
        dentro = sum(1 for p in caminho.rglob("*") if p.is_file())
        recado = (f"Apagar a pasta “{caminho.name}” e os {dentro} arquivo(s) "
                  "dentro dela?" if dentro else
                  f"Apagar a pasta vazia “{caminho.name}”?")
        if not messagebox.askyesno("narrar", f"{recado}\nIsso não pode ser desfeito."):
            return
        try:
            shutil.rmtree(caminho)
        except OSError as e:
            messagebox.showerror("narrar", f"Não consegui apagar a pasta:\n\n{e}")
            return
        self.selecionados = {p for p in self.selecionados if caminho not in p.parents}
        self._escrever(f"pasta apagada: {_mostrar(caminho)}/", "aviso")
        self._listar()

    def _abrir(self, pasta: Path) -> None:
        if not plataforma.abrir_pasta(pasta):
            messagebox.showinfo("narrar", f"Não consegui abrir a pasta.\n{pasta}")

    def _tocar(self) -> None:
        if self.ultimo_audio and plataforma.tocar(self.ultimo_audio):
            self._definir_status(f"tocando {self.ultimo_audio.name}", ACENTO)

    def _travar(self, travado: bool, determinado: bool = False) -> None:
        """Tranca os botões enquanto trabalha.

        `determinado` troca a barra de vaivém por uma que enche de verdade —
        no download dá para saber quanto falta, na síntese não.
        """
        self.trabalhando = travado
        estado = "disabled" if travado else "normal"
        for b in (self.bt_narrar, self.bt_converter, self.bt_amostra,
                  self.bt_atualizar):
            b.configure(state=estado)
        if travado:
            self.barra_progresso.configure(
                mode="determinate" if determinado else "indeterminate",
                maximum=100, value=0)
            self.barra_progresso.pack(fill="x", pady=(5, 0))
            if not determinado:
                self.barra_progresso.start(12)
        else:
            self.barra_progresso.stop()
            self.barra_progresso.pack_forget()

    # ----------------------------------------------- trabalho em segundo plano

    def _rodar(self, alvo, *args) -> None:
        """Roda em thread para a janela não congelar durante a síntese."""
        if self.trabalhando:
            return
        self._travar(True)
        threading.Thread(target=alvo, args=args, daemon=True).start()

    def _drenar_fila(self) -> None:
        """Traz para a janela o que a thread produziu."""
        while True:
            try:
                tipo, valor = self.fila.get_nowait()
            except queue.Empty:
                break
            if tipo == "log":
                texto, tag = valor
                self._escrever(texto, tag)
            elif tipo == "status":
                texto, cor = valor
                self._definir_status(texto, cor)
            elif tipo == "audio":
                self.ultimo_audio = valor
                self.bt_tocar.configure(state="normal")
            elif tipo == "fim":
                self._travar(False)
            elif tipo == "erro":
                messagebox.showerror("narrar", valor)
            elif tipo == "progresso":
                self._mostrar_progresso(*valor)
            elif tipo == "fatia":
                self._mostrar_fatia(*valor)
            elif tipo == "atualizacao":
                # destrava antes de perguntar: a caixa de diálogo é modal e
                # segura esta fila até a pessoa responder
                self._travar(False)
                self._tratar_novidade(*valor)
            elif tipo == "reiniciar":
                self._travar(False)
                messagebox.showinfo(
                    "narrar",
                    f"A {valor} foi baixada.\n\nO narrar vai fechar agora e "
                    "abrir de novo já atualizado.")
                self.raiz.destroy()
                return                      # janela fechada: não reagenda
        self.raiz.after(120, self._drenar_fila)

    def _diga(self, texto: str, tag: str | None = None) -> None:
        self.fila.put(("log", (texto, tag)))

    def _estado(self, texto: str, cor: str = SUAVE) -> None:
        self.fila.put(("status", (texto, cor)))

    def _narrar(self) -> None:
        if self.trabalhando:
            return
        alvos = self._selecionados()
        if not alvos:
            messagebox.showinfo("narrar", "Marque ao menos um arquivo nos cartões.")
            return
        if self.engine.get() == falar.IA and not self._confirmar_modelo_ia():
            return
        plano = self._escolher_onde_salvar(alvos, self.formato.get())
        if not plano:
            return
        self._rodar(self._trabalho_narrar, plano, self._voz_atual(),
                    self.usar_pronuncia.get(), self.engine.get(), self.ritmo.get())

    def _converter(self) -> None:
        if self.trabalhando:
            return
        alvos = self._selecionados()
        if not alvos:
            messagebox.showinfo("narrar", "Marque ao menos um arquivo nos cartões.")
            return
        plano = self._escolher_onde_salvar_texto(alvos)
        if not plano:
            return
        self._rodar(self._trabalho_converter, plano)

    def _amostra(self) -> None:
        if self.engine.get() == falar.IA and not self._confirmar_modelo_ia():
            return
        self._rodar(self._trabalho_amostra, self._voz_atual(),
                    self.engine.get(), self.ritmo.get())

    # ------------------------------------------------------------ os trabalhos

    def _trabalho_narrar(self, plano, voz, pronunciar,
                         engine=falar.PIPER, ritmo=prosodia.RITMO_PADRAO) -> None:
        """Narra o que `_escolher_onde_salvar` já resolveu.

        Recebe os destinos decididos, não os calcula: perguntar onde salvar
        exige caixa de diálogo, e caixa de diálogo só na thread da janela.
        """
        cfg = caminhos.config()
        tabela = caminhos.pronuncia() if pronunciar else {}
        if engine == falar.IA and not self._garantir_modelo_ia():
            self._estado("pronto", SUCESSO)
            self.fila.put(("fim", None))
            return
        for arq, destino, destino_txt in plano:
            try:
                self._diga(arq.name, "titulo")
                self._estado(f"lendo {arq.name}…", ACENTO)
                texto = extrair.de_arquivo(arq)
                self._diga(f"  lido   {extrair.resumo(texto)}", "suave")

                if destino_txt is not None:
                    destino_txt.parent.mkdir(parents=True, exist_ok=True)
                    destino_txt.write_text(texto + "\n", encoding="utf-8")
                    self._diga(f"  texto  {_mostrar(destino_txt)}", "suave")

                como = (f"voz de IA '{voz}', ritmo {ritmo}" if engine == falar.IA
                        else f"voz '{voz}'")
                demora = ("pode levar alguns minutos" if engine == falar.IA
                          else "pode levar alguns segundos")
                self._estado(f"gerando áudio com {como}… {demora}", ACENTO)
                self._diga(f"  falando com {como}…", "suave")
                r = falar.sintetizar(
                    texto, destino, voz=voz,
                    qualidade_mp3=cfg["qualidade_mp3"], pronuncia=tabela,
                    engine=engine, ritmo=ritmo,
                    progresso=(lambda i, n: self.fila.put(("fatia", (i, n))))
                    if engine == falar.IA else None)
                if r.get("virou_wav"):
                    self._diga("  aviso  sem ffmpeg nesta máquina: gravei WAV em vez de MP3",
                               "aviso")
                extra = (f", {r['trocas_de_pronuncia']} trocas de pronúncia"
                         if r["trocas_de_pronuncia"] else "")
                if r.get("emendas_de_pontuacao"):
                    extra += f", {r['emendas_de_pontuacao']} pontuações desemendadas"
                real = r["arquivo"]
                self._diga(f"  áudio  {_mostrar(real)}  "
                           f"({_mmss(r['segundos'])}, {r['kb']} KB{extra})", "ok")
                self.fila.put(("audio", real))
            except (extrair.ExtracaoError, falar.FalaError) as e:
                self._diga(f"  erro   {e}", "erro")
        self._estado("pronto", SUCESSO)
        self.fila.put(("fim", None))

    def _trabalho_converter(self, plano) -> None:
        for arq, destino in plano:
            try:
                texto = extrair.de_arquivo(arq)
                destino.parent.mkdir(parents=True, exist_ok=True)
                destino.write_text(texto + "\n", encoding="utf-8")
                self._diga(arq.name, "titulo")
                self._diga(f"  texto  {_mostrar(destino)}  ({extrair.resumo(texto)})", "ok")
            except extrair.ExtracaoError as e:
                self._diga(f"  erro em {arq.name}: {e}", "erro")
        self._estado("pronto", SUCESSO)
        self.fila.put(("fim", None))

    def _trabalho_amostra(self, voz, engine=falar.PIPER,
                          ritmo=prosodia.RITMO_PADRAO) -> None:
        try:
            formato = plataforma.formatos_de_audio()[0]
            destino = caminhos.SAIDA / "amostras" / f"voz-{voz}.{formato}"
            self._estado(f"gerando amostra da voz '{voz}'…", ACENTO)
            if engine == falar.IA and not self._garantir_modelo_ia():
                self._estado("pronto", SUCESSO)
                self.fila.put(("fim", None))
                return
            r = falar.sintetizar(FRASE_AMOSTRA, destino, voz=voz,
                                 engine=engine, ritmo=ritmo)
            real = r["arquivo"]
            self._diga(f"amostra da voz '{voz}'", "titulo")
            self._diga(f"  áudio  saida/amostras/{real.name}  ({r['segundos']:.0f}s)", "ok")
            self.fila.put(("audio", real))
            plataforma.tocar(real)
            self._estado(f"tocando a amostra da voz '{voz}'", ACENTO)
        except falar.FalaError as e:
            self.fila.put(("erro", str(e)))
            self._estado("pronto", ERRO)
        self.fila.put(("fim", None))

    # ------------------------------------------------------------ atualização

    def _salvar_preferencia_atualizacao(self) -> None:
        self.cfg = caminhos.config()
        self.cfg["verificar_atualizacao"] = self.verificar_ao_abrir.get()
        caminhos.salvar_config(self.cfg)

    def _procurar_atualizacao(self, automatico: bool = False) -> None:
        """Pergunta ao GitHub se há versão nova, sem segurar a janela."""
        if self.trabalhando:
            return
        self._travar(True)
        self._definir_status("procurando uma versão nova…", ACENTO)
        threading.Thread(target=self._trabalho_verificar, args=(automatico,),
                         daemon=True).start()

    def _trabalho_verificar(self, automatico: bool) -> None:
        try:
            self.fila.put(("atualizacao", (atualizacao.verificar(), automatico, None)))
        except atualizacao.AtualizacaoError as e:
            self.fila.put(("atualizacao", (None, automatico, str(e))))

    def _tratar_novidade(self, nov, automatico: bool, erro: str | None) -> None:
        """Decide o que fazer com o resultado da consulta.

        Quando a verificação foi automática, falha e “está em dia” só viram
        linha no registro: quem abriu o app queria narrar, não ser interrompido.
        """
        atual = atualizacao.versao_atual()
        if erro:
            self._escrever(f"não deu para verificar atualização: {erro}", "aviso")
            self._definir_status("pronto", SUAVE)
            if not automatico:
                messagebox.showwarning("narrar", f"Não consegui verificar:\n\n{erro}")
            return

        if nov is None:
            self._escrever(f"você já está na versão mais nova (v{atual}).", "suave")
            self._definir_status("pronto", SUCESSO)
            if not automatico:
                messagebox.showinfo("narrar", f"Tudo em dia.\n\nVocê já está na v{atual}.")
            return

        self._escrever(f"versão nova disponível: {nov.tag}", "titulo")
        liberado, motivo = atualizacao.pode_instalar()
        if not liberado:
            self._escrever(f"  {motivo}", "aviso")
            self._definir_status("pronto", SUAVE)
            messagebox.showinfo(
                "narrar", f"A {nov.tag} está disponível (você está na v{atual}).\n\n{motivo}")
            return

        if messagebox.askyesno("narrar", self._texto_da_novidade(nov, atual)):
            self._travar(True, determinado=True)
            threading.Thread(target=self._trabalho_instalar, args=(nov,),
                             daemon=True).start()
        else:
            self._escrever("  atualização adiada", "suave")
            self._definir_status("pronto", SUAVE)

    def _texto_da_novidade(self, nov, atual: str) -> str:
        tamanho = (_tamanho_legivel(nov.tamanho) if nov.tamanho
                   else "tamanho não informado")
        corpo = [f"A versão {nov.tag} está disponível.",
                 f"Você está na v{atual}.",
                 "",
                 f"Download: {tamanho}"]
        if nov.notas:
            notas = nov.notas if len(nov.notas) <= 400 else nov.notas[:400].rstrip() + "…"
            corpo += ["", "O que mudou:", notas]
        corpo += ["", "Baixar e instalar agora?",
                  "O narrar vai fechar e abrir de novo já atualizado."]
        return "\n".join(corpo)

    def _mostrar_progresso(self, lido: int, total: int) -> None:
        self._barra_determinada()
        if total:
            self.barra_progresso.configure(value=lido * 100 / total)
            self._definir_status(
                f"baixando… {lido * 100 // total}%  "
                f"({_tamanho_legivel(lido)} de {_tamanho_legivel(total)})", ACENTO)
        else:
            self._definir_status(f"baixando… {_tamanho_legivel(lido)}", ACENTO)

    def _barra_determinada(self) -> None:
        """Passa a barra para o modo de porcentagem.

        `_rodar` a deixa indeterminada, porque a síntese do piper não tem como
        reportar. Quando há número — download ou fatia da voz de IA — o
        vaivém precisa parar, senão o valor que mandamos é ignorado.
        """
        if str(self.barra_progresso.cget("mode")) != "determinate":
            self.barra_progresso.stop()
            self.barra_progresso.configure(mode="determinate", maximum=100)

    def _mostrar_fatia(self, fatia: int, total: int) -> None:
        """Onde a voz de IA está no texto. Um capítulo passa de 500 fatias e
        leva minutos: sem isto a janela parece travada."""
        self._barra_determinada()
        self.barra_progresso.configure(value=fatia * 100 / total if total else 0)
        self._definir_status(f"narrando… frase {fatia} de {total} "
                             f"({fatia * 100 // total if total else 0}%)", ACENTO)

    def _trabalho_instalar(self, nov) -> None:
        try:
            self._diga(f"  baixando {nov.tag}…", "suave")
            pacote = atualizacao.baixar(
                nov, lambda lido, total: self.fila.put(("progresso", (lido, total))))
            self._diga(f"  baixado  {_tamanho_legivel(pacote.stat().st_size)}", "suave")
            self._estado("preparando a troca dos arquivos…", ACENTO)
            atualizacao.instalar(pacote)
            self._diga("  troca agendada — o app vai reabrir sozinho", "ok")
            self.fila.put(("reiniciar", nov.tag))
        except atualizacao.AtualizacaoError as e:
            self._diga(f"  erro   {e}", "erro")
            self._estado("pronto", ERRO)
            self.fila.put(("erro", f"A atualização falhou:\n\n{e}"))
            self.fila.put(("fim", None))

    def rodar(self) -> None:
        self.raiz.mainloop()


def abrir() -> int:
    try:
        Janela().rodar()
    except tk.TclError as e:
        import sys
        print(f"não foi possível abrir a janela: {e}", file=sys.stderr)
        print("sem ambiente gráfico? use o modo terminal: narrar --help", file=sys.stderr)
        return 1
    return 0
