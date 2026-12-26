# PDF-Anzeige

Eigene Anzeige statt des eingebauten Viewers von WebView2. Drei Teile:

| Teil | Wo | Aufgabe |
|---|---|---|
| PDF-Prozess | `crates/pdf` | PDFium in einem abgesicherten Prozess: zeichnen, Text, Suche, Ändern |
| Vermittlung | `crates/app/src/pdf/` | findet PDFs, holt die Datei, startet den Prozess, speichert |
| Oberfläche | `ui/pdf/` | Leiste, Seiten, Auswahl, Werkzeuge |

## Weg einer Datei

- **Von diesem PC** (`file:///….pdf`): Pellucid öffnet die Datei selbst, noch bevor der Tab lädt. Nur was mit `%PDF-` beginnt, kommt weiter.
- **Aus dem Netz**: `net.rs` hält jede Antwort auf ein ganzes Dokument an, sobald ihr Kopf da ist (CDP `Fetch`). Ist es ein PDF zum Anzeigen, liest Pellucid den Inhalt genau dieser Antwort. Es fragt nicht noch einmal, darum gelten Anmeldung und POST. Alles andere läuft sofort weiter.
- **Lange Übertragungen**: Wechselt der Tab, bricht Chromium die Anfrage der alten Seite ab. Darum wartet Pellucid ihr Ende ab. Dauert sie länger als 0,7 s und bietet der Server Teilstücke an (`Accept-Ranges`, `ETag` oder `Last-Modified`), holt `resume` den Rest selbst, mit den Cookies des Browsers für genau diese Adresse und ohne Weiterleitungen. Das PDF steht dann schon beim Laden da, wenn es linearisiert ist. Lehnt der Server ab, bleibt es beim Warten.
- **`blob:`** läuft an `Fetch` vorbei. Pellucid hält den Wechsel an und holt die Bytes aus der Seite, solange sie noch lebt. In einem neuen Tab kommen sie von dort, weil die alte Seite noch offen ist.
- **PDFs in Rahmen** zeigt weiter der eingebaute Viewer.

Der Tab wechselt dann auf `https://0.0.0.2/view?d=<Nummer>`. In Adresszeile, Verlauf und für die KI steht die echte Adresse, `pdf::navigated` übersetzt.

## Bild auf den Schirm

Die Oberfläche bestellt Kacheln (`want`), der Prozess zeichnet sie in gemeinsamen Speicher (WebView2 SharedBuffer, 64 MB), die Oberfläche kopiert sie auf ein Canvas. Gescrollt wird mit dem gewöhnlichen Scrollen von Chromium, deshalb läuft es auch weiter, wenn eine Kachel länger braucht. Eine native Fläche mit DirectComposition ist nicht gebaut: Es fallen schon so keine Bilder aus, und Auswahl, Bildschirmleser und Vollbild müssten daneben ein zweites Mal gebaut werden.

Ändert sich die Größe oft, etwa beim Ziehen eines Teilers, werden vorhandene Bilder nur skaliert. Scharf gezeichnet wird 90 ms nach der letzten Änderung.

## Bearbeiten

Jede Änderung ist ein Auftrag an den Prozess (`apply`, Liste in `engine::Op`) und steht in der Oberfläche im Verlauf. Rückgängig spielt alles bis auf den letzten Auftrag neu ein (`rebuild`), ebenso nach einem Absturz oder wenn der Tab geschlafen hat. Die Datei selbst bleibt unberührt. Gespeichert wird in eine Zwischendatei daneben, die erst am Ende umbenannt wird. Unterschriften liegen in `<Daten>/pdf.json`.

## Schutz

- App-Container ohne jede Freigabe: kein Netz, keine Dateien. Job: keine Kindprozesse, höchstens 3 GB, endet mit Pellucid. Eigener leerer Desktop, keine Umgebungsvariablen von Pellucid. Der Test `the_sandbox_holds` versucht all das von innen.
- PDFium ist ohne JavaScript gebaut.
- Die DLL liegt gepackt in der exe. Beim ersten PDF kommt sie nach `<Daten>/pdf/`, wird gegen ihre Prüfsumme geprüft und bleibt ab da gesperrt, solange Pellucid läuft.
- `https://0.0.0.2/` beantwortet Pellucid nur in Tabs, die gerade ein PDF zeigen. Befehle nimmt es nur von dort an, und nur die aus `receive`.
- Verweise führen nur zu `http`, `https` und `mailto`, und nur nach einem Klick.
- Die KI liest den Text (`pdf::read`), klicken und tippen darf sie in einem PDF nicht.

## Messen

`--set PELLUCID_PDF_PLAIN=1` (nur Debug-Bau) zeigt alles im eingebauten Viewer, zum Vergleichen. Die Anzeige setzt Marken: `pdf-boot`, `pdf-open`, `pdf-first` (`performance.getEntriesByType('mark')`).
