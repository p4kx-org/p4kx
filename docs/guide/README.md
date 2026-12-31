# P4KX · Kurzanleitung / Quick guide · Rev. 2

[Deutsch](de-DE.md) · [British English](en-GB.md)

Beide Ausgaben enthalten Deutsch auf Seite 1 und Englisch auf Seite 2.
Die Textfassungen oben passen sich deiner Schriftgröße an.

Both editions include German on page 1 and English on page 2.
The text versions above adapt to your font size.

- [Bildschirm / Screen (PDF)](p4kx-screen.pdf)
- [Druck / Print (PDF)](p4kx-print.pdf)

## Rebuild revision 2

Use Python 3.13 with reportlab 5.2.0, svglib 2.6.1 and pypdf 7.4.2.
Run from the repository root with the published flieder-egui 0.11.0
package installed by Cargo. The two Noto Sans font files in that package
are covered by the [font licence](../../THIRD-PARTY-NOTICES.md).
Keep the [product and sender artwork](../design/logo.md) together with the sources.

```powershell
$fonts = Get-Item "$HOME/.cargo/registry/src/*/flieder-egui-0.11.0/assets/noto-sans"
python -B docs/guide/build.py --fonts $fonts[0].FullName
```

The document heading role uses `#BD75FF` on dark paper and `#6720B0` on white.
Measure the 14 pt gap after the title and the 20 pt and 12 pt gaps around
section headings between line boxes. The larger of adjacent gaps applies.

Update both Markdown sources together. Use a single paragraph per line.
Check the [extraction steps](../user-help.md#extracting) in both languages on
a synthetic Archive. Tick one Entry, check the count, refuse an invalid target
and retry in a writable folder. Compare the summary with the file on disk.
Repeat at 640 × 400 and check that returning from the preview preserves the search.
Verify the reading order, languages and page breaks in both PDFs after each edit.
