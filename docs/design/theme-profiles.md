# Darstellungsprofile für P4KX

P4KX startet mit **Flieder** und folgt der **Systemvorgabe**. Ohne Signal gilt Dunkel.
[ADR-0424](../adr/0424-flieder-workspaces.md)
legt die Profile und den Vorrang der Systemeinstellungen fest.
[ADR-0425](../adr/0425-workspace-icons.md) beschreibt Symbole und Fokusrückgabe. Für die gemeinsame
Umsetzung gilt [ADR-0421](../adr/0421-desktop-profiles-and-shared-components.md).

## Auswahl

Unter **Hilfe → Darstellung** wechselt das laufende Fenster das Design. Beim Schließen
speichert P4KX die Auswahl. **Zurücksetzen** aktiviert Flieder mit Systemvorgabe und löscht
die eigene Farbe. Fehlt der Abschnitt zur Darstellung, gilt die neue Vorgabe.

- **Flieder** verwendet die vier Markenpaletten aus `Palette::brand`. Die Grundflächen
  und Textfarben stammen aus derselben Palette wie Fokus, Ränder und Statusmeldungen.
  Für die native Titelleiste unter Windows gelten Aubergine und Weiß, bei hohem Kontrast
  das Flächen- und Textpaar des aktiven Modus. Siehe [Dunkel](appearance-en-GB-Dark.png)
  und [Hell mit hohem Kontrast bei 150 %](appearance-de-DE-LightContrast.png).
- **[KRT](appearance-krt-en-GB.png)** zeigt die dunklen Flächen und orangefarbenen Aktionen
  der [Desktop-Vorgaben](desktop-spec.md). Die [Maße](p4kx-desktop-spec.json) und
  die [Tokens](../../crates/p4kx-gui/src/theme/fixtures/tokens.json) beschreiben die
  Produktgeometrie. Die gemeinsame Noto Sans bleibt auch in diesem Profil erhalten.
  Der beim Wechsel gewählte Modus bleibt für die anderen Profile gespeichert.
- **Eigene Farben** verbindet die vier Modi mit einem gewählten Akzent.

Die Option **Systemvorgabe** folgt dem Hell- oder Dunkelmodus des Desktops.
Fehlt diese Angabe, gilt Dunkel. Ein fest gewählter Modus bleibt beim Wechsel
der Systemhelligkeit aktiv. Unter Windows haben die Farben eines Kontrastdesigns
und abgeschaltete Animationen Vorrang, ohne die gespeicherte Wahl zu verändern.

| Modus | Arbeitsfläche | Text einschließlich Nebenbeschriftungen | Fokus und erforderliche Umrisse |
| --- | --- | --- | --- |
| Dunkel | dunkle, abgestufte Flächen | mindestens 4,5 ∶ 1 | mindestens 3 ∶ 1 |
| Hell | helle, abgestufte Flächen | mindestens 4,5 ∶ 1 | mindestens 3 ∶ 1 |
| Dunkel mit hohem Kontrast | Schwarz | mindestens 7 ∶ 1 | mindestens 3 ∶ 1 |
| Hell mit hohem Kontrast | Weiß | mindestens 7 ∶ 1 | mindestens 3 ∶ 1 |

Unter **Eigene Farben** lässt sich der **Akzent** unabhängig vom Modus wählen. P4KX-Orange (`#E77E23`) und dunkles Violett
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
| `p4kx-gui` | Profileinstellungen, Systemabfrage, Desktop-Dichte, eigene FTL-Dateien und Datenformate, Fensterrahmen und fachliche Zustände |

- **Schrift.** Alle Profile nutzen über `noto-sans` die eingebettete Noto Sans in Regular
  und SemiBold. Zeichenergänzungen und die Festbreitenschrift von egui bleiben verfügbar.
  Unter **Hilfe → Schriftlizenz** steht die Lizenz der eingebetteten Schrift.
- **Anzeigedichte.** Unter **Hilfe → Darstellung** gilt zunächst **Automatisch**.
  Die Einstellung bleibt bei einem Farbwechsel erhalten. Windows meldet Maus und
  Touchscreen getrennt. Bei präziser oder unbekannter Eingabe gilt automatisch
  **Komfortabel**. Erst bei bestätigtem Touch oder Hybridbetrieb gilt automatisch
  **Touchbedienung**. Ohne Touch-Nachweis bleibt die Option deaktiviert. Eine
  gespeicherte Touch-Wahl wird bei erneuter Verfügbarkeit wieder wirksam.
  Bei einer Maus am Touchscreen sind auch **Kompakt** und **Komfortabel** möglich.
  Windows prüft dazu beim Zeichnen höchstens einmal pro Sekunde, ob ein
  Mausgerät mit gültigem Handle in der Raw-Input-Liste steht. Fehlt es oder
  schlägt die Abfrage fehl, bleiben die Touchziele groß und die Wahl gespeichert.
  Ohne native Meldung dient die erkannte Touch-Eingabe des Fensters als Rückfall.
  Die automatische Beschriftung zeigt die aufgelöste Größe. Zurücksetzen stellt
  die automatische Wahl wieder her.
- **Geometrie.** Die drei Dichten verwenden in der Reihenfolge Kompakt,
  Komfortabel und Touchbedienung 28, 36 und 48 logische Punkte für Zeilen
  und Segmentziele. Bei 150 % belegt eine einstellige Detailstufe damit
  42, 54 oder 72 Gerätepixel je Achse. Die sichtbare Fläche ist bei Komfortabel
  32 Punkte hoch. Suchfelder und reguläre Flieder-Aktionen benötigen 32, 36
  oder 48 Punkte. Die Abstände betragen 6, 8 oder 12 Punkte. Bei Komfortabel
  behalten die Aktionsknöpfe von KRT und eigenen Farben ihre Produktmaße.
  Die virtuellen Tabellen zeichnen
  ihre eigenen Trennlinien innerhalb der Zeilen. Für lange Exportformulare ordnet
  `responsive::panes` zwei Gruppen je nach Platz neben- oder untereinander an.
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
  Archivinhalt, Suchmuster und Dateipfade bleiben unverändert.
- **Marke.** Die [Logo-Kachel](logo.md) behält ihre festen Farben. Auf hellen Flächen wird
  die Kachel benutzt, da die weißen Klammern des freigestellten Zeichens dort verschwinden.
  Fachliche Kategorien und Fehlerzustände bleiben vom Akzent unabhängig.

## Abgleich mit der Gestaltung

Flieder UI 0.12.0 liefert über `Palette::brand` die Grundgestaltung.
`system::Settings` und `ViewTheme::apply` bestimmen den wirksamen Fensterstil.
Die [Übersicht der 52 Integrationspunkte](flieder-integration.md) ordnet
Bedienelemente, Produktzustand und Prüfungen einander zu.
Die Auswahl der Anzeigedichte nutzt `density_picker`, die Auflösung
`DensityPreference::resolve`. `segmented::show` gruppiert Detailstufen,
Materialien und Filter mit Zählern. Die Schnellfilter lassen sich mit
`Action::toggle` wieder abwählen. Suchfelder nutzen `ControlLayout` mit der
Rolle `Search` für die Schrift und die Höhe des Editors mit Platzhaltertext.
Das Fenster verwendet `Action` für Befehle und die Profilwahl, `Edit::masked_editor` für den
Archivschlüssel, `Edit` für die Ausgabeauswahl, `Notice` für Hinweise und `progress`
und `status` für den Arbeitsstand. `dialog::preview` zeigt die Schriftlizenz.
Spielinhalte, der Bildhintergrund einer Vorschau und das P4KX-Zeichen behalten ihre
eigenen Farben. Ein Wechsel des Profils erneuert die betroffenen Textlayouts.

Die Flieder-Grundfläche ist dunkel `#10181E` oder hell `#F4F6F7`. Das Panel trägt
`#202E39` oder Weiß. Im dunklen Modus trägt die primäre Aktion dunkle Schrift
auf Limette, im hellen weiße Schrift auf Violett. Der Kopf verwendet die
Kopfrolle der Arbeitsfläche. Beim Überfahren einer Zeile gilt die gemeinsame
Tabellenfarbe. Die aktive Zeile trägt eine vier Punkte breite Seitenmarkierung.
Die beiden Kontrastmodi verwenden Schwarz oder Weiß als Grundfläche.
In neutralem hellem Hochkontrast kennzeichnet Flieder Fehler in Statusfeldern
mit der hinterlegten Marke aus `Palette::error_marker`. Für laufenden Text gilt
`Palette::error`. Vorgegebene Systemfarben haben Vorrang.
Die Oberfläche nutzt Satzschreibung, durchgehende Fokusmarkierungen und
erkennbare Auswahlzustände. Schatten und Eckklammern gehören zum KRT-Stil.
Gemeinsame Schriftrollen sind 12 Punkte für kleine Beschriftungen, 14 für Text
und 20 für Überschriften. Das Fenster nutzt die für P4KX festgelegten deutschen
und britisch-englischen Beschriftungen.

## Arbeitsbereiche

Im Flieder-Profil stehen die Produktmarke und das Menü auf der Kopffläche.
Die Build-Angabe wechselt bei Platzmangel in die Statusleiste. Die Reiter stehen
in allen drei Dichten im Kopf, wenn ihre gemessene Breite hineinpasst.
Zwischen dem 32 Punkte breiten Zeichen und der Wortmarke liegen acht
Punkte. Bei Platzmangel erhalten die Reiter eine eigene Zeile. Dort bleibt
der aktive Reiter beim Wechsel sichtbar. Jeder Arbeitsbereich hat ein
eigenes Tabler-Symbol und einen übersetzten Namen. Bei einer einzelnen
DataForge-Datei behalten die verfügbaren Reiter ihre Zuordnung.
Die [Zuordnung der Symbole](flieder-integration.md#arbeitsbereiche)
gilt für alle Profile.

Bei ausreichend Platz zentriert Flieder die Arbeitsfläche bis 1.800 Punkte
und setzt die aktuelle Aufgabe unter die Kontextzeile. Die Überschrift weicht
zuerst, wenn die Bedienelemente ihre Mindesthöhe brauchen. Die lokale Vorschau
und der Vergleich verwenden die lokale Reiterrolle. Der Sound-Inspektor hat
20 Punkte Abstand zur Liste, 24 Punkte Innenabstand und eine drei Punkte
starke Oberkante. Breite Vorschauen für Modelle und Dateien behalten ihre
verstellbare Trennung.

Bei wenig Platz wechselt die Auswahl in Durchsuchen, Vergleich, Entities,
Sounds und UI zur Detailansicht. **Zurück zur Liste** und **Details anzeigen**
wechseln nur die Ansicht. Suchtext, Auswahl und offene Eingaben bleiben im
Produktmodell. Ohne Auswahl ist **Details anzeigen** deaktiviert.
In der schmalen Entity-Vorschau rückt die Zurück-Schaltfläche beim Öffnen
an den oberen Rand des Arbeitsbereichs. Danach lässt sich die Ansicht frei scrollen.
Die Rückkehr setzt den Fokus auf den Auslöser, sofern er noch verfügbar ist.
Unter 840 verfügbaren Punkten verwendet Flieder einen Bereich.
Die Mindestgröße des Fensters bleibt 640 × 400.

## Lokale Prüfung

Die Tests verwenden den gesperrten Paketstand der Anwendung. Aus dem Stammverzeichnis
mit den [lokalen Prüfeinstellungen](../development.md#local-checks) ausführen.

```powershell
cargo test --locked -p p4kx-gui --lib -- theme:: ui::appearance::
cargo test --locked -p p4kx-gui --lib the_window_restores_the_original_accent
cargo test --locked -p p4kx-gui --test it -- theme_render:: min_window::
```

[Die Profiltests](../../crates/p4kx-gui/src/theme/profile_tests.rs) prüfen 32 Kombinationen
aus vier Modi, vier Akzenten und zwei Sprachen. Sie prüfen Tastaturbedienung, Zahlen,
Pluralformen, Schrift, Kontrast und die Rollen der Meldungen bei 150 % Skalierung.
Der Rendertest schaltet das laufende Fenster über das Hilfemenü um.
Mit `P4KX_RENDER_DIR` lassen sich die Aufnahmen im Prüfverzeichnis speichern.

Die Einstellung **Systemvorgabe** folgt dem von egui gemeldeten Hell- oder Dunkelmodus.
Für hohen Kontrast gibt es zwei feste Modi. Der Bereich `appearance` in `settings.toml`
hält Anzeigedichte, Modus, Akzentauswahl, eigene RGB-Farbe und Bewegung getrennt von den Einstellungen
für die Vorschau der Spieloberfläche. Eine eigene Farbe bleibt beim Wechsel zu einer
Vorgabe erhalten. Die Kontrastanpassung verändert den gespeicherten Wert nicht.

## Abnahme im Fenster

1. Die Zuordnung für selbst gezeichnete Steuerelemente, Tabellen, Dialoge und den nativen
   Windows-Rahmen in allen Modi kontrollieren. Die Anzeige bei einem Wechsel neu aufbauen,
   während Tastaturfokus, Auswahl und Eingaben erhalten bleiben.
2. Mit Noto Sans die Glyphen, Spaltenbreiten und Umbrüche in beiden Sprachen prüfen.
   Die Ansichten bei 640 × 400 und 1280 × 800 Punkten rendern, einschließlich
   150 % Skalierung. Gegen die [Renderprüfungen](../../crates/p4kx-gui/tests/it/theme_render.rs)
   und die bisherigen Maße vergleichen. Für jede Kombination auch die Kontraste auf
   zusammengesetzten Flächen messen.
3. Per Tastatur Tabellenzeile, Kontrollkästchen und Aufklappschalter getrennt erreichen.
   Tab und Umschalt+Tab bewegen den Fokus im Dialog. Escape schließt den Dialog und gibt
   den Fokus zurück. Bei reduzierter Bewegung bleiben Fortschritt und Status lesbar.
4. Den Wechsel zwischen System und festem Modus, das Wiederherstellen der Einstellungen
   und bestehende Profile nach einem Upgrade prüfen. Unter Windows ein Kontrastdesign
   ein- und ausschalten, dann den gespeicherten Modus prüfen. Touch-Ziele auf einem
   Gerät mit Touchscreen betätigen. Die Ansagen mit einem nativen
   Screenreader kontrollieren und Plattform, Version, Skalierung und Befund festhalten.
   Ein erfolgreicher Test des AccessKit-Baums belegt die native Sprachausgabe noch nicht.
