# Darstellungsprofile für P4KX

[ADR-0421](../adr/0421-desktop-profiles-and-shared-components.md) legt das Ziel fest.
Das ausgelieferte Fenster verwendet das dunkle Profil mit orangefarbenem Akzent.
Die [Desktop-Vorgaben](desktop-spec.md), die [Maße](p4kx-desktop-spec.json) und die
[Token-Fixture](../../crates/p4kx-gui/src/theme/fixtures/tokens.json) beschreiben dieses Profil.
Der isolierte Integrationstest prüft die vier Modi mit Flieder UI.

## Auswahl

Helligkeit und Kontrast bilden vier Modi. Die Einstellung „System“ übernimmt den gemeldeten
Modus. Ohne auswertbare Systemangabe gilt Dunkel. Eine feste Auswahl hat Vorrang. Bestehende
Einstellungen ohne Feld für die Darstellung behalten Dunkel und Orange. Die Anwendung speichert
die Auswahl und die Ausgangsfarbe, damit Änderungen der Systemdarstellung die eigene Farbwahl
erhalten.

| Modus | Arbeitsfläche | Text einschließlich Nebenbeschriftungen | Fokus und erforderliche Umrisse |
| --- | --- | --- | --- |
| Dunkel | dunkle, abgestufte Flächen | mindestens 4,5 ∶ 1 | mindestens 3 ∶ 1 |
| Hell | helle, abgestufte Flächen | mindestens 4,5 ∶ 1 | mindestens 3 ∶ 1 |
| Dunkel mit hohem Kontrast | Schwarz | mindestens 7 ∶ 1 | mindestens 3 ∶ 1 |
| Hell mit hohem Kontrast | Weiß | mindestens 7 ∶ 1 | mindestens 3 ∶ 1 |

**Akzent** ist eine unabhängige Auswahl. P4KX-Orange (`#E77E23`) und dunkles Violett
(`#58279C`) stehen zusammen mit Himmelblau und Petrol in allen vier Modi bereit.
Die Auswahl verwendet `Theme::BUILT_INS`. Eigene sRGB-Farben durchlaufen dieselbe
Kontrastprüfung. Gemessen wird mit den tatsächlich zusammengesetzten Flächen, ohne das
Ergebnis vor dem Vergleich zu runden. Schwarze Schrift auf der orangefarbenen Schaltfläche
erreicht 7,41 ∶ 1. Mit weißer Schrift wären es 2,84 ∶ 1. Die Rollen für
die Füllung (`accent_fill`) und den Text darauf (`on_accent`) werden deshalb gemeinsam
ermittelt. Die Bibliothek berechnet für Verweise, Umrisse und Fokus einen eigenen Farbwert
(`accent`). So kann eine Fläche tiefviolett bleiben, während ein Verweis auf dunklem Grund
heller erscheint.

## Vertrag zwischen Flieder UI und P4KX

**Jeder neue oder geänderte UI-Baustein entsteht zuerst in Flieder UI.** Das gilt auch
für ein eigenes Widget, das nur P4KX verwendet, für Varianten, Fehlerbehebungen,
Bedienabläufe und Hilfen für Themes, Fluent und Barrierefreiheit. Vor der Änderung
die vorhandene API, Beispiele und Tests prüfen. Fehlende Funktionen in Flieder UI
mit einer erweiterbaren Schnittstelle, Tests und Nutzungsbeispielen bereitstellen.

P4KX setzt die Bausteine zusammen und liefert Fachdaten, Befehle, Produkttexte,
Profilwerte und Systemadapter. Bei einer Änderung an einem lokalen Widget zuerst das
betroffene Verhalten in Flieder UI überführen. Lokale Kopien, eigene Ersatzvarianten
und nachträgliche Überschreibungen zur Umgehung der API sind ausgeschlossen.
Bis eine zulässige Paketversion vorliegt, die neue Funktion im isolierten Prüfprojekt
vorbereiten. Die [Prüfung der Integration](../development.md#window-review) lässt die
bisherigen Freigaben, Sicherheitsvorgaben und Release-Regeln unberührt.

| Teil | Zuständigkeit |
| --- | --- |
| `flieder-design` | Theme-Auswahl, Modus, Akzent, Farbrollen, Kontrastberechnung und gemeinsame Text-IDs ohne Abhängigkeit von egui |
| `flieder-i18n` über das Feature `fluent` | Fluent-Katalog, Verarbeitung der FTL-Dateien, gemeinsame Beschriftungen, Variablen und Pluralformen |
| `flieder-egui` | Getrennte Auswahl für Theme und Modus, Stilzuordnung für egui 0.38.1, sichtbarer Tastaturfokus, Bedienung und zugängliche Meldungen |
| `p4kx-gui` | Profileinstellungen, Systemabfrage, Lato, Desktop-Dichte, eigene FTL-Dateien und Datenformate, Fensterrahmen und fachliche Zustände |

- **Schrift.** Das vorhandene P4KX-Profil behält Lato Light, Regular und Bold. Wer ein
  gemeinsames Profil neu auswählt, erhält über das optionale Feature `noto-sans` Noto Sans
  Regular für Texte und SemiBold für Hervorhebungen. Ein Wechsel des Modus oder Akzents
  allein ändert die Schrift nicht. Schriftlizenzen gehören zum jeweiligen Paket.
- **Geometrie.** Datenzeilen bleiben 36 Punkte hoch, reguläre Schaltflächen 44 Punkte.
  Für kurze Schaltflächen und kompakte Segmente gelten die vorhandenen Ausnahmen mit 32
  und 34 Punkten. Die Radien für Panel, Kachel, Bedienelement und Einsatz bleiben 10, 8, 6 und
  4 Punkte. Für Lato gelten weiterhin die Schriftgrößen und Gewichte der Desktop-Vorgaben.
- **Flächen.** Die Arbeitsfläche nutzt `canvas`, der Inhalt `panel`, Eingabefelder `control`.
  Die P4KX-Zuordnung ergänzt Balken, Kachel, Vertiefung und Tabellenstreifen. Die Bibliothek
  liefert `selection` für die Auswahl. Eine aktive Zeile trägt zusätzlich einen Seitenbalken.
  Hover, Auswahl und Tastaturfokus müssen gleichzeitig erkennbar sein.
- **Fokus.** Der durchgehende Ring ist mindestens zwei Punkte stark und auf beiden Seiten
  sichtbar. Für Auswahlfelder und Optionsfelder ersetzt er den alleinigen Leuchteffekt.
  Im hohen Kontrast entfallen dekorative Leuchteffekte. Eine Auswahl hat einen Haken oder
  eine Markierung und einen programmatisch lesbaren Zustand.
- **Meldungen.** Ein Hinweis auf ein geändertes Archiv wird als `Status` mit `Polite` angekündigt.
  Ein fehlgeschlagener Export erhält `Alert` mit `Assertive`. Beide bleiben unabhängig sichtbar.
  Die Identität hängt am Vorgang. Ein Sprachwechsel behält sie bei.
- **Sprachen.** Die Oberflächensprache folgt dem gespeicherten Tag, sonst bei deutschem
  System der deutschen Übersetzung, sonst britischem Englisch. `Catalogue` lädt die
  gemeinsamen Texte und die lokale FTL-Datei für `de-DE` oder `en-GB`. Die Anwendung
  liefert weiterhin die Zählwerte und vorformatierten Zahlen. Für die bestehenden
  P4KX-Texte bleibt `Options::isolate` deaktiviert, wie im
  [lokalen Formatierer](../../crates/p4kx-gui/src/texts/bundle_format.rs).
  Archivinhalt, Suchmuster und Dateipfade bleiben unverändert. Im ausgelieferten
  Fenster steht der Wechsel von der direkten Fluent-Anbindung zur Bibliothek noch aus.
- **Marke.** Die [Logo-Kachel](logo.md) behält ihre festen Farben. Auf hellen Flächen wird
  die Kachel benutzt, da die weißen Klammern des freigestellten Zeichens dort verschwinden.
  Fachliche Kategorien und Fehlerzustände bleiben vom Akzent unabhängig.

## Lokale Prüfung

Vorausgesetzt sind PowerShell 7, die in P4KX festgelegte Rust-Version, ein gefüllter
Cargo-Cache und ein geprüfter lokaler Workspace von Flieder UI. `-Flieder` erwartet den
Stammordner des Checkouts von `flieder` mit der virtuellen `Cargo.toml` und den Unterordnern
`crates/flieder-design`, `crates/flieder-i18n` und `crates/flieder-egui` angeben.
Die folgenden Befehle im P4KX-Stammverzeichnis ausführen.

```powershell
$flieder = Read-Host 'Lokaler Workspace von Flieder UI'
$scratch = New-Item -ItemType Directory -Path "D:\Coding\Agents\Temp\codex\p4kx-profile-$([guid]::NewGuid())"
pwsh -NoProfile -File ./docs/design/profile-check/verify.ps1 -Flieder $flieder -Scratch $scratch.FullName
```

[Das Skript](profile-check/verify.ps1) erstellt unter dem angegebenen Arbeitsordner ein
eigenständiges Cargo-Projekt und übernimmt die P4KX-Theme-Module, Lato, Sprachwahl und die
Sperrdatei. Cargo ergänzt die lokalen Pakete offline ausschließlich in dieser Kopie.
Das Prüfprojekt bindet `flieder-egui` mit `fluent` ein und verwendet dessen Module
`flieder_egui::design` und `flieder_egui::i18n`. [Der Adapter](profile-check/adapter.rs)
übernimmt die Geometrie für Meldungen und löst fehlende Profileinstellungen zu Dunkel
und Orange auf. Der gemeinsame Katalog lädt die lokalen
FTL-Dateien. Die Prüfung umfasst die Beschriftungen beider Auswahlfelder sowie Einzahl
und Mehrzahl der Archiveinträge mit den von P4KX formatierten Zahlen.

[Die Tests](profile-check/profiles.rs) prüfen 32 Kombinationen aus vier Modi, vier Themes
und beiden Sprachen. Tab erreicht jede Akzent- und Moduswahl. Eingabe und Leertaste
lösen die Auswahl aus. Die Prüfung kontrolliert auch die Tausendertrennzeichen in
beiden Sprachen. Bei 150 % Skalierung prüfen sie Umbruch und AccessKit-Rollen zweier
Fluent-Meldungen sowie Zeilenhöhe, Lato-Textstile und Arbeitsfläche. Der Arbeitsordner kann
nach der Prüfung entfernt werden. Die P4KX-Pakete und Einstellungen bleiben unverändert.

## Abnahme im Fenster

1. Die Zuordnung für selbst gezeichnete Steuerelemente, Tabellen, Dialoge und den nativen
   Windows-Rahmen in allen Modi kontrollieren. Die Anzeige bei einem Wechsel neu aufbauen,
   während Tastaturfokus, Auswahl und Eingaben erhalten bleiben.
2. Mit Lato und Noto Sans die Glyphen, Spaltenbreiten und Umbrüche in beiden Sprachen prüfen.
   Die Ansichten bei 640 × 400 und 1280 × 800 Punkten rendern, einschließlich
   150 % Skalierung. Gegen die [Renderprüfungen](../../crates/p4kx-gui/tests/it/theme_render.rs)
   und die bisherigen Maße vergleichen. Für jede Kombination auch die Kontraste auf
   zusammengesetzten Flächen messen.
3. Per Tastatur Tabellenzeile, Kontrollkästchen und Aufklappschalter getrennt erreichen.
   Tab und Umschalt+Tab bewegen den Fokus im Dialog. Escape schließt den Dialog und gibt
   den Fokus zurück. Bei reduzierter Bewegung bleiben Fortschritt und Status lesbar.
4. Den Wechsel zwischen System und festem Modus, das Wiederherstellen der Einstellungen
   und bestehende Profile nach einem Upgrade prüfen. Die Ansagen mit einem nativen
   Screenreader kontrollieren und Plattform, Version, Skalierung und Befund festhalten.
   Ein erfolgreicher Test des AccessKit-Baums belegt die native Sprachausgabe noch nicht.
