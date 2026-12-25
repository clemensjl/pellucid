# Logo

**Idee „Durchblick":** Eine Sonne aus groben Pixeln schiebt sich hinter eine Glasscheibe und wird dort rund und klar. Scheibe und Sonne bilden zusammen ein P. Das Pixelbild der Startseite steckt damit auch im Zeichen.

## Farben
| Name | Hex | Wofür |
|---|---|---|
| Glas | `#0B8781` | Scheibe |
| Koralle | `#FF6552` | Pixelhälfte, i-Punkt |
| Licht | `#FFE98A` | klare Hälfte |
| Tinte / Hell | `#1B2026` / `#EEF1F4` | Schrift auf hellem / dunklem Grund |

Dieselben Farben gelten auf hellem und dunklem Grund. Einfarbig wird die klare Hälfte zum echten Loch.

## Dateien
- `zeichen-*.svg`: Zeichen in Farbe, Schwarz, Weiß
- `klein-*.svg`: Kleinfassung auf 16 × 16 Pixeln mit gröberen Stufen, für alles unter 24 px
- `wortbild-*.svg`: Zeichen mit Schriftzug; `hell` und `dunkel` meinen den Untergrund
- `pellucid.ico`: Programmsymbol; jede Größe bis 64 px ist eigens auf ganze Pixel gezeichnet
- `pellucid-256.png`, `pellucid-512.png`: App-Symbol mit durchsichtigem Grund
- `entwuerfe.png`, `entwuerfe/`: Übersicht aller drei Entwürfe, dazu B und C als SVG
- `../../ui/logo.svg`: Zeichen für Setup und Info-Seite

Alles außer `entwuerfe.png` zeichnet `python assets/logo/bauen.py` neu. Farben und Maße nur dort ändern.

## Benutzen
- **Aufbau:** Raster aus 20 Einheiten. Scheibe 5 × 12, Sonne mit Radius 4, 1 Einheit Glas um die Sonne.
- **Schutzraum:** ringsum die halbe Breite der Glasscheibe (ein Fünftel der Zeichenhöhe).
- **Mindestgröße:** Zeichen 16 px, Wortbild 24 px hoch.
- **Nicht:** Stufen glätten, Farben tauschen, spiegeln, Verlauf oder Schatten ergänzen, auf Koralle, Türkis oder Hellgelb stellen (dort einfarbig verwenden).
