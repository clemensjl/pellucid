# PDF-Anzeige

Eigene Anzeige statt des eingebauten Viewers von WebView2. Drei Teile:

| Teil | Wo | Aufgabe |
|---|---|---|
| PDF-Prozess | `crates/pdf` | PDFium in einem abgesicherten Prozess: zeichnen, Text, Suche, Ändern |
| Vermittlung | `crates/app/src/pdf/` | findet PDFs, holt die Datei, startet den Prozess, speichert |
| Oberfläche | `ui/pdf/` | Leiste, Seiten, Auswahl, Werkzeuge |

## Weg einer Datei

- **Von diesem PC** (`file:///….pdf`): Pellucid öffnet die Datei selbst, noch bevor der Tab lädt. Nur was mit `%PDF-` beginnt, kommt weiter.
- **Aus dem Netz**: `net.rs` hält jede Antwort auf ein ganzes Dokument an, sobald ihr Kopf da ist (CDP `Fetch`). Ist es ein PDF zum Anzeigen, übernimmt Pellucid den Inhalt dieser Antwort. Es fragt nicht noch einmal, darum gelten Anmeldung, POST und `blob:`. Alles andere läuft sofort weiter.
- **PDFs in Rahmen** zeigt weiter der eingebaute Viewer.

Der Tab wechselt dann auf `https://0.0.0.2/view?d=<Nummer>`. In Adresszeile, Verlauf und für die KI steht die echte Adresse, `pdf::navigated` übersetzt.

## Bild auf den Schirm

Die Oberfläche bestellt Kacheln (`want`), der Prozess zeichnet sie in gemeinsamen Speicher (WebView2 SharedBuffer, 64 MB), die Oberfläche kopiert sie auf ein Canvas. Gescrollt wird mit dem gewöhnlichen Scrollen von Chromium, deshalb läuft es auch weiter, wenn eine Kachel länger braucht. Eine native Fläche mit DirectComposition haben wir geprüft und gelassen: Es fallen schon so keine Bilder aus, und Auswahl, Bildschirmleser und Vollbild müssten daneben ein zweites Mal gebaut werden.

## Schutz

- App-Container ohne jede Freigabe: kein Netz, keine Dateien. Job: keine Kindprozesse, höchstens 3 GB, endet mit Pellucid. Eigener leerer Desktop, keine Umgebungsvariablen von Pellucid. Der Test `the_sandbox_holds` versucht all das von innen.
- PDFium ist ohne JavaScript gebaut.
- Die DLL liegt gepackt in der exe. Beim ersten PDF kommt sie nach `<Daten>/pdf/`, wird gegen ihre Prüfsumme geprüft und bleibt ab da gesperrt, solange Pellucid läuft.
- `https://0.0.0.2/` beantwortet Pellucid nur in Tabs, die gerade ein PDF zeigen. Befehle nimmt es nur von dort an, und nur die aus `receive`.
- Verweise führen nur zu `http`, `https` und `mailto`, und nur nach einem Klick.
- Die KI liest den Text (`pdf::read`), klicken und tippen darf sie in einem PDF nicht.

## Messen

`--set PELLUCID_PDF_PLAIN=1` (nur Debug-Bau) zeigt alles im eingebauten Viewer, zum Vergleichen. Die Anzeige setzt Marken: `pdf-boot`, `pdf-open`, `pdf-first` (`performance.getEntriesByType('mark')`).
