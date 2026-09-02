"""A janela do narrar.

Responsabilidade única: mostrar e receber cliques. Toda a lógica de extrair e
falar vem de `extrair` e `falar` — os mesmos módulos que o terminal usa.
"""
import queue
import shutil
import threading
import tkinter as tk
from pathlib import Path
from tkinter import filedialog, messagebox, ttk

from . import caminhos, extrair, falar, plataforma

FRASE_AMOSTRA = ("Esta é uma amostra da voz. O rato roeu a roupa do rei de Roma, "
                 "e a rainha, com raiva, resolveu remendar.")


class Janela:
    def __init__(self) -> None:
        caminhos.garantir_pastas()
        self.cfg = caminhos.config()
        self.fila: queue.Queue = queue.Queue()
        self.trabalhando = False
        self.ultimo_audio: Path | None = None

        self.raiz = tk.Tk()
        self.raiz.title("narrar — texto em áudio")
        self.raiz.minsize(660, 620)
        self._montar()
        self._listar()
        self.raiz.after(120, self._drenar_fila)

    # ------------------------------------------------------------- montagem

    def _montar(self) -> None:
        pad = {"padx": 12, "pady": 6}
        topo = ttk.Frame(self.raiz)
        topo.pack(fill="x", **pad)
        ttk.Label(topo, text="narrar", font=("", 16, "bold")).pack(side="left")
        ttk.Label(topo, text="PDF, Markdown e texto em áudio · offline",
                  foreground="#666").pack(side="left", padx=(10, 0))

        # ---- arquivos
        caixa = ttk.LabelFrame(self.raiz, text=" Arquivos em entrada/ ")
        caixa.pack(fill="both", expand=True, **pad)

        barra = ttk.Frame(caixa)
        barra.pack(fill="x", padx=8, pady=(8, 4))
        ttk.Button(barra, text="Adicionar arquivo…", command=self._adicionar).pack(side="left")
        ttk.Button(barra, text="Atualizar", command=self._listar).pack(side="left", padx=6)
        self.lbl_contagem = ttk.Label(barra, text="", foreground="#666")
        self.lbl_contagem.pack(side="right")

        moldura = ttk.Frame(caixa)
        moldura.pack(fill="both", expand=True, padx=8, pady=(0, 8))
        self.lista = tk.Listbox(moldura, selectmode="extended", height=8,
                                activestyle="none", exportselection=False)
        rolagem = ttk.Scrollbar(moldura, orient="vertical", command=self.lista.yview)
        self.lista.configure(yscrollcommand=rolagem.set)
        self.lista.pack(side="left", fill="both", expand=True)
        rolagem.pack(side="right", fill="y")
        self.lista.bind("<<ListboxSelect>>", lambda _e: self._mostrar_tamanho())

        # ---- opções
        op = ttk.LabelFrame(self.raiz, text=" Opções ")
        op.pack(fill="x", **pad)

        linha_voz = ttk.Frame(op)
        linha_voz.pack(fill="x", padx=8, pady=(8, 4))
        ttk.Label(linha_voz, text="Voz:").pack(side="left")
        self.voz = tk.StringVar(value=self.cfg["voz"])
        for v in caminhos.vozes_instaladas():
            ttk.Radiobutton(linha_voz, text=v, value=v, variable=self.voz).pack(side="left", padx=(8, 0))
        ttk.Button(linha_voz, text="Ouvir amostra", command=self._amostra).pack(side="left", padx=(16, 0))

        linha_fmt = ttk.Frame(op)
        linha_fmt.pack(fill="x", padx=8, pady=4)
        ttk.Label(linha_fmt, text="Formato:").pack(side="left")
        disponiveis = plataforma.formatos_de_audio()
        inicial = self.cfg["formato"] if self.cfg["formato"] in disponiveis else disponiveis[0]
        self.formato = tk.StringVar(value=inicial)
        for f in disponiveis:
            ttk.Radiobutton(linha_fmt, text=f, value=f, variable=self.formato).pack(side="left", padx=(8, 0))
        if "mp3" not in disponiveis:
            ttk.Label(linha_fmt, text="(mp3 precisa do ffmpeg)",
                      foreground="#a60").pack(side="left", padx=(10, 0))

        self.guardar_texto = tk.BooleanVar(value=True)
        self.usar_pronuncia = tk.BooleanVar(value=self.cfg["aplicar_pronuncia"])
        ttk.Checkbutton(op, text="Salvar também o texto limpo em texto/",
                        variable=self.guardar_texto).pack(anchor="w", padx=8)
        n = len(caminhos.pronuncia())
        ttk.Checkbutton(op, text=f"Aplicar a tabela de pronúncia ({n} entradas)",
                        variable=self.usar_pronuncia).pack(anchor="w", padx=8, pady=(0, 8))

        # ---- ações
        acoes = ttk.Frame(self.raiz)
        acoes.pack(fill="x", **pad)
        self.bt_narrar = ttk.Button(acoes, text="Narrar", command=self._narrar)
        self.bt_narrar.pack(side="left")
        self.bt_converter = ttk.Button(acoes, text="Só converter para texto",
                                       command=self._converter)
        self.bt_converter.pack(side="left", padx=6)
        self.bt_tocar = ttk.Button(acoes, text="Tocar último áudio",
                                   command=self._tocar, state="disabled")
        self.bt_tocar.pack(side="right")
        ttk.Button(acoes, text="Abrir saida/",
                   command=lambda: self._abrir(caminhos.SAIDA)).pack(side="right", padx=6)

        self.barra_progresso = ttk.Progressbar(self.raiz, mode="indeterminate")
        self.barra_progresso.pack(fill="x", padx=12)

        # ---- log
        reg = ttk.LabelFrame(self.raiz, text=" O que está acontecendo ")
        reg.pack(fill="both", expand=True, **pad)
        moldura2 = ttk.Frame(reg)
        moldura2.pack(fill="both", expand=True, padx=8, pady=8)
        self.log = tk.Text(moldura2, height=9, wrap="word", state="disabled",
                           font=("monospace", 9), background="#f7f7f7", relief="flat")
        rol2 = ttk.Scrollbar(moldura2, orient="vertical", command=self.log.yview)
        self.log.configure(yscrollcommand=rol2.set)
        self.log.pack(side="left", fill="both", expand=True)
        rol2.pack(side="right", fill="y")

        self.status = ttk.Label(self.raiz, text="pronto", foreground="#666", anchor="w")
        self.status.pack(fill="x", padx=12, pady=(0, 10))

    # -------------------------------------------------------------- auxiliar

    def _escrever(self, texto: str) -> None:
        self.log.configure(state="normal")
        self.log.insert("end", texto + "\n")
        self.log.see("end")
        self.log.configure(state="disabled")

    def _listar(self) -> None:
        self.arquivos = sorted(
            p for p in caminhos.ENTRADA.iterdir()
            if p.is_file() and p.suffix.lower() in extrair.SUPORTADOS
        )
        self.lista.delete(0, "end")
        for a in self.arquivos:
            self.lista.insert("end", f"  {a.name}")
        self.lbl_contagem.configure(text=f"{len(self.arquivos)} arquivo(s)")
        if not self.arquivos:
            self._escrever(f"entrada/ está vazia. Use 'Adicionar arquivo…' ou copie um "
                           f".pdf, .md ou .txt para {caminhos.ENTRADA}")

    def _mostrar_tamanho(self) -> None:
        sel = self.lista.curselection()
        if not sel:
            return
        total = sum(self.arquivos[i].stat().st_size for i in sel)
        self.status.configure(text=f"{len(sel)} selecionado(s), {total // 1024} KB")

    def _selecionados(self) -> list[Path]:
        return [self.arquivos[i] for i in self.lista.curselection()]

    def _adicionar(self) -> None:
        escolhidos = filedialog.askopenfilenames(
            title="Escolha os arquivos",
            filetypes=[("PDF, Markdown e texto", "*.pdf *.md *.txt *.markdown"),
                       ("Todos", "*.*")])
        for c in escolhidos:
            origem = Path(c)
            destino = caminhos.ENTRADA / origem.name
            if destino.exists():
                self._escrever(f"já existe em entrada/: {origem.name}")
                continue
            shutil.copy2(origem, destino)
            self._escrever(f"copiado para entrada/: {origem.name}")
        self._listar()

    def _abrir(self, pasta: Path) -> None:
        if not plataforma.abrir_pasta(pasta):
            messagebox.showinfo("narrar", f"Não consegui abrir a pasta.\n{pasta}")

    def _tocar(self) -> None:
        if self.ultimo_audio and plataforma.tocar(self.ultimo_audio):
            self.status.configure(text=f"tocando {self.ultimo_audio.name}")

    def _travar(self, travado: bool) -> None:
        self.trabalhando = travado
        estado = "disabled" if travado else "normal"
        for b in (self.bt_narrar, self.bt_converter):
            b.configure(state=estado)
        if travado:
            self.barra_progresso.start(12)
        else:
            self.barra_progresso.stop()

    # ------------------------------------------------- trabalho em segundo plano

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
                self._escrever(valor)
            elif tipo == "status":
                self.status.configure(text=valor)
            elif tipo == "audio":
                self.ultimo_audio = valor
                self.bt_tocar.configure(state="normal")
            elif tipo == "fim":
                self._travar(False)
            elif tipo == "erro":
                messagebox.showerror("narrar", valor)
        self.raiz.after(120, self._drenar_fila)

    def _narrar(self) -> None:
        alvos = self._selecionados()
        if not alvos:
            messagebox.showinfo("narrar", "Escolha ao menos um arquivo na lista.")
            return
        self._rodar(self._trabalho_narrar, alvos, self.voz.get(), self.formato.get(),
                    self.guardar_texto.get(), self.usar_pronuncia.get())

    def _converter(self) -> None:
        alvos = self._selecionados()
        if not alvos:
            messagebox.showinfo("narrar", "Escolha ao menos um arquivo na lista.")
            return
        self._rodar(self._trabalho_converter, alvos)

    def _amostra(self) -> None:
        self._rodar(self._trabalho_amostra, self.voz.get())

    # ------------------------------------------------------------- os trabalhos

    def _trabalho_narrar(self, alvos, voz, formato, guardar, pronunciar) -> None:
        cfg = caminhos.config()
        tabela = caminhos.pronuncia() if pronunciar else {}
        for arq in alvos:
            try:
                self.fila.put(("log", f"\n{arq.name}"))
                self.fila.put(("status", f"lendo {arq.name}…"))
                texto = extrair.de_arquivo(arq)
                self.fila.put(("log", f"  lido   {extrair.resumo(texto)}"))

                if guardar:
                    destino_txt = caminhos.TEXTO / f"{arq.stem}.md"
                    destino_txt.write_text(texto + "\n", encoding="utf-8")
                    self.fila.put(("log", f"  texto  texto/{destino_txt.name}"))

                destino = caminhos.SAIDA / f"{arq.stem}.{formato}"
                self.fila.put(("status", f"gerando áudio com a voz '{voz}'… pode levar alguns segundos"))
                self.fila.put(("log", f"  falando com a voz '{voz}'…"))
                r = falar.sintetizar(texto, destino, voz=voz,
                                     qualidade_mp3=cfg["qualidade_mp3"], pronuncia=tabela)
                extra = f", {r['trocas_de_pronuncia']} trocas de pronúncia" if r["trocas_de_pronuncia"] else ""
                if r.get("virou_wav"):
                    self.fila.put(("log", "  aviso  sem ffmpeg nesta máquina: gravei WAV em vez de MP3"))
                minutos = f"{int(r['segundos'] // 60)}:{int(r['segundos'] % 60):02d}"
                real = r["arquivo"]
                self.fila.put(("log", f"  áudio  saida/{real.name}  ({minutos}, {r['kb']} KB{extra})"))
                self.fila.put(("audio", real))
            except (extrair.ExtracaoError, falar.FalaError) as e:
                self.fila.put(("log", f"  ERRO: {e}"))
        self.fila.put(("status", "pronto"))
        self.fila.put(("fim", None))

    def _trabalho_converter(self, alvos) -> None:
        for arq in alvos:
            try:
                texto = extrair.de_arquivo(arq)
                destino = caminhos.TEXTO / f"{arq.stem}.md"
                destino.write_text(texto + "\n", encoding="utf-8")
                self.fila.put(("log", f"\n{arq.name}\n  texto  texto/{destino.name}  "
                                      f"({extrair.resumo(texto)})"))
            except extrair.ExtracaoError as e:
                self.fila.put(("log", f"  ERRO em {arq.name}: {e}"))
        self.fila.put(("status", "pronto"))
        self.fila.put(("fim", None))

    def _trabalho_amostra(self, voz) -> None:
        try:
            destino = caminhos.SAIDA / "amostras" / f"voz-{voz}.mp3"
            self.fila.put(("status", f"gerando amostra da voz '{voz}'…"))
            r = falar.sintetizar(FRASE_AMOSTRA, destino, voz=voz)
            self.fila.put(("log", f"\namostra da voz '{voz}': saida/amostras/{destino.name} "
                                  f"({r['segundos']:.0f}s)"))
            self.fila.put(("audio", destino))
            plataforma.tocar(destino)
            self.fila.put(("status", f"tocando a amostra da voz '{voz}'"))
        except falar.FalaError as e:
            self.fila.put(("erro", str(e)))
            self.fila.put(("status", "pronto"))
        self.fila.put(("fim", None))

    def rodar(self) -> None:
        self.raiz.mainloop()


def abrir() -> int:
    try:
        Janela().rodar()
    except tk.TclError as e:
        print(f"não foi possível abrir a janela: {e}", file=__import__("sys").stderr)
        print("sem ambiente gráfico? use o modo terminal: narrar --help", file=__import__("sys").stderr)
        return 1
    return 0
