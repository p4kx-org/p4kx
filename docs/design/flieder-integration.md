# Flieder UI im P4KX-Fenster

P4KX bindet `flieder-egui =0.7.0` mit `fluent` und `noto-sans` ein.
Die Bibliothek stellt die Bedienelemente bereit. P4KX liefert Daten,
Befehle, Texte und die Anbindung an das Betriebssystem. Die Tabelle nennt
für jeden Prüfpunkt einen konkreten Einsatz im [Fenster](../../crates/p4kx-gui/src/).
Die Modulnamen beziehen sich auf dieses Verzeichnis.

## Bedienelemente

| Punkt | Flieder UI | Einsatz und Prüfmerkmal |
| --- | --- | --- |
| A1 | `Action::width`, `flat`, `quiet_destructive` | `widgets/button` misst und zeichnet mit derselben Variante, auch bei gesperrten Aktionen. |
| A2 | `Action::toggle`, `Choices::radio_wrapped` | Schnellfilter lassen sich abwählen. Die Sprachauswahl in `ui/sounds_toolbar` behält genau einen Schlüssel. |
| A3 | `symbol::Glyph` | Schließen und Aufklappen haben eigene zugängliche Namen. Das Produktzeichen bleibt bei P4KX. |
| A4 | `ViewTheme::focus_inside` | In zugeschnittenen Tabellenzeilen bleibt der Fokusring sichtbar und von der Auswahl unterscheidbar. |
| A5 | `Setting::check_response`, `Choices::radio` | `widgets/toggle` übergibt den gemischten Zustand einer Sammelauswahl und die verfügbaren Optionen. |
| A6 | `selection::Row` | `ui/entity_loadout` trennt Zweig, Auswahl und Aktionen. Eine eigene Checkbox steuert die Aufnahme in den Export. |
| A7 | `feedback::Badge` | `widgets/chip` begrenzt die Breite. Der fachliche Zustand bestimmt Text und Ton. |
| A8 | `Action::link`, `status::details` | `ui/model_info_sources` öffnet Details auf Anforderung. Die Navigation zu einem Record bleibt im Fenster. |
| A9 | `Bounded`, `Property::copy` | Pfade und Query-Diagnosen trennen kurze Anzeige, zugänglichen Text und freigegebenen Kopierwert. |

## Eingaben

| Punkt | Flieder UI | Einsatz und Prüfmerkmal |
| --- | --- | --- |
| B1 | `Field::search_response` | `ui/search` zeigt Treffer und Fehler. Leeren gibt den Fokus zurück. Die Ansicht entscheidet über die Ausführung. |
| B2 | `Edit` | `ui/output_target` und `widgets/field` trennen den Entwurf vom gültigen Wert. Escape verwirft Änderungen. |
| B3 | `Edit::masked` | `ui/archive_key` verwaltet Eingabelänge, Sichtbarkeit und Bestätigung des Archivschlüssels. |
| B4 | `Choice::heading`, `combo_with_action` | `ui/archive_picker` unterscheidet erkannte und zuletzt verwendete Archive vom Öffnen einer Datei. |
| B5 | `Number`, `Scale` | `widgets/number` verwendet dieselben Grenzen für Mip-Stufen und Schieberegler. Ungültige Entwürfe sperren den Start. |
| B6 | `Slider::show_phased`, `Change` | Zielrichtung und Gesichtsausdruck trennen Vorschau und Übernahme. Audio erlaubt direktes Springen. |
| B7 | `Suggestions` | `ui/query_editor` ordnet die aktive Option dem Editor zu. P4KX berechnet Vorschläge und Ersetzungsbereich. |
| B8 | `Channels` | `ui/appearance` führt drei sRGB-Werte und den Ausgangswert getrennt von der wirksamen Kontrastkorrektur. |

## Navigation und Fenster

| Punkt | Flieder UI | Einsatz und Prüfmerkmal |
| --- | --- | --- |
| C1 | `Bar::responsive_menu_bar` | `ui/menu` liefert Menüs, Kürzel, Optionszustände und Erklärungen für gesperrte Aktionen. |
| C2 | `Bar::context_menu_for`, `context_menu` | Entity, gespeicherte Query und XML-Zeile bestimmen das Ziel des Kontextmenüs. |
| C3 | `Bar::tabs`, `panel_tabs_with`, `tab_panel` | `ui/preview_bar` reserviert Platz für Befehle. `ui/work_tabs` richtet Leiste und Auswahlmenü an der Arbeitsfläche aus und behält den aktiven Tab beim Sprachwechsel. |
| C4 | `responsive::Toolbar` | `ui/panes` reserviert die gemessene Höhe umgebrochener Gruppen etwa für Charaktere und Extraktion. |
| C5 | `Split` | Browser und Entities haben eigene Zieh- und Tastaturziele für die Teiler innerhalb eines gemeinsamen Rahmens. |
| C6 | `scroll_space`, `panes` | `ui/work_scroll` berücksichtigt beide Scrollbalken. `ui/export_layout` verteilt Bereiche. Die Seitenleiste gehört zum Fenster. |
| C7 | `Choice::cancel`, `destructive`, `dialog::preview` | Beim Löschen einer Query erhält Abbrechen den Fokus. Lizenz und Feldquellen lassen sich mit Escape schließen. |
| C8 | `dialog::form_at` | `ui/query/saved_dialog` verwendet ein stabiles Rücksprungziel und eine getrennte Aktionszeile. Nach dem letzten Eintrag erhält der Editor den Fokus. |
| C9 | `ViewTheme::focus_rect` | `widgets/scroll_region` bringt den Fokus in den zuständigen Ausschnitt. Die Ansicht entscheidet über lokale Tastenbefehle. |
| C10 | `navigation::Pagination` | Die Query-Ergebnisse melden die aktuelle Seite und sperren Befehle an den Grenzen. |

## Datenansichten

| Punkt | Flieder UI | Einsatz und Prüfmerkmal |
| --- | --- | --- |
| D1 | `State::set_indexed` | `ui/indexed` ordnet Schemaschlüssel direkt oder über eine sortierte Folge mit Rückwärtsindex zu. |
| D2 | `Collection::decorate`, `Cell` | `ui/comparison_schema` ergänzt Änderungstexte um Symbole und Marken. |
| D3 | `State::set_loaded_tree` | `ui/entity_list` liefert sichtbare Knoten und trennt das Aufklappen einer Basis von der Auswahl einer Variante. |
| D4 | `Collection::table`, `Request::Remove` | `ui/query/saved_list` hält Auswahl und Kontextziel über den Namen fest. Erst die Bestätigung löscht. |
| D5 | `reading::Report` | `ui/report` formatiert sichtbare Meldungen einer Extraktion oder eines Record-Exports nach Bedarf. |
| D6 | `striped`, `Column`, `Strip` | Das Vergleichsschema sortiert Gruppen mit ihren Mitgliedern. Die Entity-Liste zählt auch eingeklappte Varianten im Fuß. |
| D7 | `LayoutKey`, `measure` | Der Meldungsindex berücksichtigt den Lauf, das Textlayout und die verfügbare Breite. Gemessene Zeilen ersetzen Höhenschätzungen. |

## Rückmeldungen

| Punkt | Flieder UI | Einsatz und Prüfmerkmal |
| --- | --- | --- |
| E1 | `Count::percent` | `ui/task` liefert denselben ganzzahligen Fortschritt für den sichtbaren Text und AccessKit. |
| E2 | `Task` | Warten, Ausführung, Abbruch und Fehler behalten einen Auftragsnamen. P4KX führt den Abbruch aus. |
| E3 | `Notice`, `Banner` | `ui/archive_change` bietet das Neuladen an. `ui/ui_tab_toolbar` meldet das Ergebnis einer Aktion. |
| E4 | `Strip`, `Queue` | `ui/status` priorisiert Problem und Auswahl. Die Kopierbestätigung bleibt vier Sekunden sichtbar und enthält keine kopierten Daten. |
| E5 | `Surface` | `ui/empty` und `ui/entry_status` unterscheiden leere, wartende, bereite, ladende und fehlgeschlagene Ansichten. |
| E6 | `Summary`, `ResultState` | `ui/extraction_outcome` zeigt das Ergebnis mit Zählern und getrennten Details. |
| E7 | `Fact::group`, `Property` | `ui/ui_tab_detail` ordnet beschriftete Werte nach dem verfügbaren Platz an. `widgets/summary` öffnet abgeschnittene Werte und Feldquellen in einem Dialog. |
| E8 | `Property` | Ausgabepfad, Entity und Modellfelder bieten je nach Inhalt Kopieren, Verweis oder Herkunft an. |

## Vorschau

| Punkt | Flieder UI | Einsatz und Prüfmerkmal |
| --- | --- | --- |
| F1 | `Lines::show_with` | `ui/reading` liefert sichtbare Text-, Hex- und XML-Zeilen und ordnet Quellaktionen der richtigen Zeile zu. |
| F2 | `Lines::paired` | Der Vergleich scrollt beide Seiten vertikal gemeinsam. P4KX ordnet die Zeilen zu und kennzeichnet Lücken. |
| F3 | `Playback`, `Timeline`, `clock` | `ui/model_playback` bietet Wiedergabe, Schleife und Position. Audio verwendet die Uhr und eigene Werte für Position und Lautstärke. |
| F4 | `Viewport` | `ui/model_view` trennt die Werkzeugzeile von der Kamerasteuerung. Zurücksetzen kann keine Drehung auslösen. |
| F5 | `segmented::show` | `ui/segments` übergibt Detailstufen, Materialwahl und Filter mit getrennten Namen und Zählertexten. |

## Profile und Prüfung

| Punkt | Flieder UI | Einsatz und Prüfmerkmal |
| --- | --- | --- |
| G1 | `ViewTheme` | `theme` setzt den Stil je Fenster. `theme/ink` begrenzt die Farbrollen eigener Zeichenflächen auf den aktuellen Aufruf. |
| G2 | `ControlLayout`, `ControlRole` | Größen für Suche, Zeilen und Wiedergabe folgen dem Profil. P4KX legt die verfügbare Fläche fest. |
| G3 | `system::Settings` | `theme/platform` berücksichtigt Eingabegeräte, Systemkontrast und reduzierte Bewegung ohne gespeicherte Farben zu verändern. |
| G4 | Fluent-Katalog | `texts` löst gemeinsame Bezeichnungen und P4KX-Texte für Deutsch und britisches Englisch auf. |
| G5 | `Action` im Profiltest | `widgets/button_tests` prüft Messung, Sperre, Maus, Tastatur und AccessKit in vier Modi, drei Dichten und drei Fenster-Skalierungs-Paaren. |

## Grenzen der Version 0.7.0

- **C9, F1 und F2** — Die Tastatur steuert den gemeinsamen vertikalen
  Ausschnitt. Für breite Zeilen hat jede Spalte eine eigene horizontale
  Scrollleiste. Die Bibliothek stellt keinen horizontalen Tastatursprung
  für eine einzelne Spalte bereit.
- **B6 und F3** — Die Pfeil- und Seitentasten verwenden die P4KX-Schritte.
  AccessKit meldet für die kontinuierlichen Wiedergaberegler die feine
  Einrastung des Zeigers. Flieder koppelt diese Werte. Der Host erkennt
  den Fokus innerhalb der Reglerfläche für die Wiedergabebefehle.
- **B7** — Die Vorschläge zeigen den Namen und den Typ in einer Zeile.
  Fehler stehen mit Zeile und Spalte unter dem Editor. Farbige Markierungen
  im Eingabetext, ein hervorgehobenes Präfix und eine getrennt ausgerichtete
  Typspalte sind mit dieser Version nicht verfügbar.
- **B2, B3, B5 und B7** — P4KX verwirft zu lange Änderungen vollständig.
  Fokus und Auswahl hängen von den internen Editor-IDs ab. Beim Klick in
  das Vorschlagsfenster behält der Editor den Fokus bis zur Übernahme.
  Tests sichern diese Bindungen beim Paketwechsel ab.

## Prüfung

Die [Profilprüfung](theme-profiles.md#lokale-prüfung) ergänzt die automatischen
Tests. `ui::indexed` zählt Zell- und Schlüsselzugriffe bei einer Million Zeilen.
Für die sortierte Folge belegen Hin- und Rückweg zusammen zwei `usize` pro Zeile.
`ui::report` prüft das Ende von 10.000 Meldungen bei zwei Breiten.
AccessKit-Tests prüfen die ausgegebenen Rollen und Aktionen. Die Bedienung mit
einem nativen Screenreader oder einem echten Touchgerät erfordert eine eigene Prüfung.
