"""De arquivo para texto limpo, pronto para ser falado.

Responsabilidade única: entra um caminho (.pdf, .md, .txt), sai texto corrido.
Não sabe nada de áudio, de voz nem de sistema operacional.

PDF: usa o pypdf, que é Python puro e funciona igual no Windows e no Linux. Se
o `pdftotext` do poppler estiver instalado, prefere ele — o `-layout` respeita
melhor a diagramação de duas colunas.
"""
import re
import shutil
import subprocess
from pathlib import Path

SUPORTADOS = {".pdf", ".md", ".txt", ".markdown"}


class ExtracaoError(Exception):
    pass


# ------------------------------------------------------------------ markdown

def _limpar_markdown(t: str) -> str:
    """Tira a marcação e deixa só o que se lê em voz alta."""
    t = re.sub(r"^---\n.*?\n---\n", "", t, flags=re.S)      # frontmatter YAML
    t = re.sub(r"```.*?```", " ", t, flags=re.S)             # bloco de código
    t = re.sub(r"^ {4,}\S.*$", "", t, flags=re.M)            # código indentado
    t = re.sub(r"!\[[^\]]*\]\([^)]*\)", "", t)               # imagem
    t = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", t)           # link vira o texto
    t = re.sub(r"^\s*\|.*\|\s*$", "", t, flags=re.M)         # linha de tabela
    t = re.sub(r"^\s*#{1,6}\s*", "", t, flags=re.M)          # marca de título
    t = re.sub(r"^\s*>\s?\[!\w+\]\s*", "", t, flags=re.M)    # admonição do GitHub
    t = re.sub(r"^\s*>\s?", "", t, flags=re.M)               # citação
    t = re.sub(r"^\s*[-*+]\s+", "", t, flags=re.M)           # bullet
    t = re.sub(r"^\s*\d+\.\s+", "", t, flags=re.M)           # lista numerada
    t = re.sub(r"`([^`]*)`", r"\1", t)                       # código inline
    t = re.sub(r"\*\*([^*]*)\*\*|\*([^*]*)\*|__([^_]*)__",
               lambda m: next(g for g in m.groups() if g is not None), t)
    t = re.sub(r"^\s*[-=_*]{3,}\s*$", "", t, flags=re.M)     # régua horizontal
    return re.sub(r"\n{3,}", "\n\n", t).strip()


# ----------------------------------------------------------------------- pdf

def _remontar(bruto: str) -> str:
    """Junta as linhas que a diagramação do PDF quebrou no meio da frase.

    Sem isso, cada quebra de linha vira uma pausa e a leitura fica picada.
    Linha em branco é a única fronteira de parágrafo que vale.
    """
    linhas = []
    for ln in bruto.replace("\f", "\n\n").splitlines():
        s = ln.strip()
        if re.fullmatch(r"https?://\S+", s):            # URL de cabeçalho de site
            continue
        if re.fullmatch(r"[-—–\s]*\d+[-—–\s]*", s):     # número de página solto
            continue
        linhas.append(s)

    paragrafos, atual = [], []
    for s in linhas:
        if s:
            atual.append(s)
        elif atual:
            paragrafos.append(" ".join(atual))
            atual = []
    if atual:
        paragrafos.append(" ".join(atual))

    texto = "\n\n".join(paragrafos)
    texto = re.sub(r"(\w)-\s+(\w)", r"\1\2", texto)     # hifenização de fim de linha
    return re.sub(r"[ \t]{2,}", " ", texto).strip()


def _pdf_com_poppler(caminho: Path) -> str:
    bruto = subprocess.run(["pdftotext", "-layout", str(caminho), "-"],
                           capture_output=True, text=True, check=True).stdout
    return _remontar(bruto)


def _pdf_com_pypdf(caminho: Path) -> str:
    try:
        from pypdf import PdfReader
    except ImportError as e:
        raise ExtracaoError(
            "não consigo ler PDF: instale o pypdf (uv pip install pypdf) "
            "ou o poppler-utils, que traz o pdftotext"
        ) from e

    leitor = PdfReader(str(caminho))
    if leitor.is_encrypted:
        try:
            leitor.decrypt("")                          # senha vazia é comum
        except Exception as e:
            raise ExtracaoError("PDF protegido por senha") from e

    partes = []
    for pagina in leitor.pages:
        try:
            partes.append(pagina.extract_text(extraction_mode="layout") or "")
        except Exception:
            partes.append(pagina.extract_text() or "")   # PDF torto: modo simples
    bruto = "\n\n".join(partes)

    if not bruto.strip():
        raise ExtracaoError("o PDF não tem texto extraível — provavelmente é "
                            "digitalizado (imagem), e aí precisaria de OCR")
    return _remontar(bruto)


def _extrair_pdf(caminho: Path) -> str:
    if shutil.which("pdftotext"):
        try:
            texto = _pdf_com_poppler(caminho)
            if texto:
                return texto
        except (subprocess.CalledProcessError, OSError):
            pass                                        # cai no pypdf
    return _pdf_com_pypdf(caminho)


# ------------------------------------------------------------------- fachada

def de_arquivo(caminho: Path, limpar: bool = True) -> str:
    """Texto limpo de um .pdf, .md ou .txt."""
    caminho = Path(caminho)
    if not caminho.exists():
        raise ExtracaoError(f"não existe: {caminho}")

    sufixo = caminho.suffix.lower()
    if sufixo == ".pdf":
        return _extrair_pdf(caminho)
    if sufixo not in SUPORTADOS:
        raise ExtracaoError(f"formato não suportado: {sufixo} "
                            f"(aceito: {', '.join(sorted(SUPORTADOS))})")

    for codificacao in ("utf-8", "utf-8-sig", "latin-1"):
        try:
            texto = caminho.read_text(encoding=codificacao)
            break
        except UnicodeDecodeError:
            continue
    else:
        raise ExtracaoError(f"não consegui decodificar o texto de {caminho.name}")

    return _limpar_markdown(texto) if limpar else texto.strip()


def de_texto(texto: str, limpar: bool = True) -> str:
    """Mesma limpeza, para texto que veio da entrada padrão."""
    return _limpar_markdown(texto) if limpar else texto.strip()


def resumo(texto: str) -> str:
    """Uma linha dizendo o tamanho do que vai ser falado."""
    palavras = len(texto.split())
    paragrafos = texto.count("\n\n") + 1
    return f"{palavras} palavras, {paragrafos} parágrafos, ~{palavras / 185:.0f} min de áudio"
