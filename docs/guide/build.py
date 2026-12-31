"""Build the bilingual P4KX guide from the two reflowable editions."""

import argparse
import re
from io import BytesIO
from pathlib import Path

from pypdf import PdfReader, PdfWriter
from pypdf.generic import (
    ArrayObject, BooleanObject, DictionaryObject, NameObject, NumberObject, TextStringObject,
)
from reportlab.graphics import renderPDF
from reportlab.lib.colors import HexColor
from reportlab.lib.pagesizes import A4
from reportlab.lib.units import mm
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen.canvas import Canvas
from svglib.svglib import svg2rlg

ROOT = Path(__file__).resolve().parent
DESIGN = ROOT.parent / "design"
WIDTH, HEIGHT = A4
MARGIN = 20 * mm
RIGHT = WIDTH - MARGIN
LANGUAGES = ("de-DE", "en-GB")
TITLE = "P4KX · Kurzanleitung / Quick guide"
BODY = "NotoSans"
STRONG = "NotoSans-SemiBold"
LEADING = 18
PARAGRAPH_GAP = 5
HEADER_BASELINE_TO_TITLE = 48
TITLE_SIZE = 29
TITLE_LEADING = 36
TITLE_AFTER = 14
SECTION_SIZE = 18
SECTION_LEADING = 24
SECTION_BEFORE = 20
SECTION_AFTER = 12


def artwork(canvas, name, x, y, width):
    drawing = svg2rlg(str(DESIGN / f"{name}.svg"))
    drawing.initialFontName = BODY
    scale = width / drawing.width
    canvas.saveState()
    canvas.translate(x, y)
    canvas.scale(scale, scale)
    renderPDF.draw(drawing, canvas, 0, 0)
    canvas.restoreState()


def lines(text, width):
    line = ""
    for word in text.split():
        trial = f"{line} {word}".strip()
        if pdfmetrics.stringWidth(trial, BODY, 12) > width:
            if not line:
                raise ValueError(word)
            yield line
            line = word
        else:
            line = trial
    yield line


class Page:
    """One language per page, with marked content in reading order."""

    def __init__(self, canvas, screen):
        self.canvas = canvas
        self.tags = []
        self.gap = 0
        self.y = HEIGHT - MARGIN
        self.paper, self.text, self.accent, self.muted, self.rule = (
            ("#10181E", "#F7F9FC", "#BD75FF", "#C0CDD8", "#B2EC5E")
            if screen else ("#FFFFFF", "#19222D", "#6720B0", "#4E5E6D", "#40216D")
        )
        self.variant = "dark" if screen else "light"

    def begin(self, role, alternative=None):
        self.canvas.addLiteral(f"/{role} <</MCID {len(self.tags)}>> BDC")
        self.tags.append((role, alternative))

    def label(self, text, x, size, colour, font=BODY, right=False, block=None):
        self.canvas.setFillColor(HexColor(colour))
        self.canvas.setFont(font, size)
        baseline = self.y
        if block is not None:
            ascent, descent = pdfmetrics.getAscentDescent(font, size)
            baseline -= (block + ascent + descent) / 2
        if right:
            self.canvas.drawRightString(x, baseline, text)
        else:
            self.canvas.drawString(x, baseline, text)

    def header(self, german):
        canvas = self.canvas
        canvas.addLiteral("/Artifact BMC")
        canvas.setFillColor(HexColor(self.paper))
        canvas.rect(0, 0, WIDTH, HEIGHT, fill=1, stroke=0)
        artwork(canvas, "p4kx-logo", MARGIN, self.y - 32, 32)
        canvas.setFillColor(HexColor(self.rule))
        canvas.rect(MARGIN, self.y - 53, 38, 2, fill=1, stroke=0)
        canvas.addLiteral("EMC")
        self.y -= 22
        self.begin("P")
        self.label("P4KX", MARGIN + 42, 17, self.text, STRONG)
        self.label("30. Dezember 2026" if german else "30 December 2026",
                   RIGHT, 12, self.muted, right=True)
        canvas.addLiteral("EMC")
        self.y -= HEADER_BASELINE_TO_TITLE

    def paragraph(self, text):
        if text.startswith("#"):
            main = text.startswith("# ")
            heading = text.split(" ", 1)[1]
            size = TITLE_SIZE if main else SECTION_SIZE
            if pdfmetrics.stringWidth(heading, STRONG, size) > RIGHT - MARGIN:
                raise ValueError(heading)
            self.begin("H1" if main else "H2")
            block = TITLE_LEADING if main else SECTION_LEADING
            self.y -= 0 if main else SECTION_BEFORE
            self.label(heading, MARGIN, size, self.accent, STRONG, block=block)
            self.y -= block
            self.gap = TITLE_AFTER if main else SECTION_AFTER
        else:
            self.begin("P")
            self.y -= self.gap
            number = re.match(r"\d+\.\s+", text)
            x = MARGIN
            if number:
                self.label(number[0].strip(), x, 12, self.accent, STRONG, block=LEADING)
                text = text[number.end():]
                x += 24
            for line in lines(text, RIGHT - x):
                self.label(line, x, 12, self.text, block=LEADING)
                self.y -= LEADING
            self.gap = PARAGRAPH_GAP
        self.canvas.addLiteral("EMC")

    def footer(self, german):
        if self.y < MARGIN + 40:
            raise ValueError(f"Text runs into the footer at {self.y}")
        self.y = MARGIN + 4
        self.begin("Figure", "LucWerk")
        artwork(self.canvas, f"lucwerk-{self.variant}", MARGIN, self.y - 4, 88)
        self.canvas.addLiteral("EMC")
        self.begin("P")
        guide = "Kurzanleitung" if german else "Quick guide"
        folio = "Seite 1 / 2" if german else "Page 2 / 2"
        self.label(f"P4KX · {guide} · Rev. 2", MARGIN + 116, 10, self.muted)
        self.label(folio, RIGHT, 10, self.muted, right=True)
        self.canvas.addLiteral("EMC")
        self.canvas.showPage()


def dictionary(**fields):
    return DictionaryObject({NameObject("/" + key): value for key, value in fields.items()})


def structure(writer, pages):
    """Associate each marked paragraph with its language and page."""
    sections = ArrayObject()
    parents = ArrayObject()
    root = writer._add_object(dictionary(
        Type=NameObject("/StructTreeRoot"), K=sections, ParentTree=dictionary(Nums=parents),
    ))
    writer.root_object.update(dictionary(
        Lang=TextStringObject(LANGUAGES[0]), StructTreeRoot=root,
        MarkInfo=dictionary(Marked=BooleanObject(True)),
        ViewerPreferences=dictionary(DisplayDocTitle=BooleanObject(True)),
    ))
    for index, (language, tags, title) in enumerate(pages):
        page = writer.pages[index]
        lang = TextStringObject(language)
        page.update(dictionary(StructParents=NumberObject(index), Lang=lang, Tabs=NameObject("/S")))
        writer.add_outline_item(title=title, page_number=index)
        children = ArrayObject()
        section = writer._add_object(dictionary(
            Type=NameObject("/StructElem"), S=NameObject("/Sect"), P=root, Lang=lang, K=children,
        ))
        sections.append(section)
        parents.extend((NumberObject(index), children))
        for mcid, (role, alt) in enumerate(tags):
            element = dictionary(
                Type=NameObject("/StructElem"), S=NameObject("/" + role), P=section,
                Pg=page.indirect_reference, K=NumberObject(mcid),
            )
            if alt:
                element.update(dictionary(Alt=TextStringObject(alt)))
            children.append(writer._add_object(element))


def build(edition):
    data = BytesIO()
    canvas = Canvas(data, pagesize=A4, invariant=1, pdfVersion=(1, 7), initialFontName=BODY)
    canvas.setTitle(TITLE)
    canvas.setAuthor("LucWerk")
    pages = []
    for language in LANGUAGES:
        source = (ROOT / f"{language}.md").read_text(encoding="utf-8").splitlines()
        page = Page(canvas, edition == "screen")
        page.header(language == "de-DE")
        for line in source:
            if line.strip():
                page.paragraph(line)
        page.footer(language == "de-DE")
        pages.append((language, page.tags, source[0].removeprefix("# ")))
    canvas.save()
    writer = PdfWriter(clone_from=PdfReader(data))
    structure(writer, pages)
    path = ROOT / f"p4kx-{edition}.pdf"
    writer.write(path)
    reader = PdfReader(path)
    for page, (lang, _, title) in zip(reader.pages, pages, strict=True):
        if page["/Lang"] != lang or title not in page.extract_text():
            raise ValueError(f"Missing language or title for {lang}")
    print(path.name, len(reader.pages), "pages")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fonts", required=True, type=Path)
    args = parser.parse_args()
    for family, weight in ((BODY, "Regular"), (STRONG, "SemiBold")):
        pdfmetrics.registerFont(TTFont(family, args.fonts / f"NotoSans-{weight}.ttf"))
    for name in ("screen", "print"):
        build(name)
