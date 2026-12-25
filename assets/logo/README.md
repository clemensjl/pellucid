# Logo

**Idee „Ausblick":** Das P aus dem Schriftzug der Startseite, wie dort in Stab und Rundung geteilt. Dahinter Abendhimmel, Berg und See aus groben Pixeln, alles auf einer ruhigen Sandkachel.

## Farben
| Name | Hex | Wofür |
|---|---|---|
| Sand | `#FBF3E2` | Kachel |
| Sandrand | `#CDBB98` | Rand der Kachel ab 128 px |
| Sandrand, klein | `#9C8455` | Rand bis 64 px, damit die Kachel auch auf Weiß eine Kante hat |
| Nacht, Koralle, Bernstein | `#1C55A6`, `#EE6547`, `#F7A233` | Himmel, i-Punkt (Koralle), Lichter im Wasser (Bernstein) |
| Schnee, Berg, See | `#FFF3DC`, `#24355F`, `#2F86DC` | Landschaft |
| Tinte / Hell | `#1B2026` / `#EEF1F4` | Schrift auf hellem / dunklem Grund |

Dieselben Farben gelten auf hellem und dunklem Grund. Einfarbig fällt die Kachel weg, Schnee und Lichter werden zu echten Löchern.

## Dateien
- `zeichen-*.svg`: Zeichen in Farbe, Schwarz, Weiß
- `klein-*.svg`: Kleinfassung auf 16 × 16 Pixeln mit gröberem Bild
- `wortbild-*.svg`: Zeichen mit Schriftzug; `hell` und `dunkel` meinen den Untergrund
- `pellucid.ico`: Programmsymbol in 16, 20, 24, 32, 40, 48, 64 und 256 px. Bis 48 px ist jede Größe eigens auf ganze Pixel gezeichnet, 64 ist das große Zeichen mit dem kräftigeren Rand
- `pellucid-256.png`, `pellucid-512.png`: App-Symbol mit durchsichtigem Grund
- `../../ui/logo.svg`: das Zeichen für die Oberfläche, derzeit nirgends eingebunden

Alles zeichnet `python assets/logo/bauen.py` neu. Farben und Maße nur dort ändern.

## Benutzen
- **Aufbau:** Raster aus 7 Einheiten auf 256. Stab 10, Steg 2, Rundung mit Radius 11,5, Höhe 29.
- **Schutzraum:** ringsum ein Achtel der Kachelbreite.
- **Mindestgröße:** Zeichen 16 px, Wortbild 24 px hoch.
- **Nicht:** Stufen glätten, Farben tauschen, spiegeln, Verlauf oder Schatten ergänzen, das farbige P ohne Kachel verwenden.
