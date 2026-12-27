# PDF-Anzeige

*English: How the built-in PDF viewer works: a sandboxed process running PDFium, the part that fetches and saves files, and the interface. Written in German, including the list of cases to test by hand.*

Eigene Anzeige statt des eingebauten Viewers von WebView2. Drei Teile:

| Teil | Wo | Aufgabe |
|---|---|---|
| PDF-Prozess | `crates/pdf` | PDFium in einem abgesicherten Prozess: zeichnen, Text, Suche, Ändern |
| Vermittlung | `crates/app/src/pdf/` | findet PDFs, holt die Datei, startet den Prozess, speichert |
| Oberfläche | `ui/pdf/` | Leiste, Seiten, Auswahl, Werkzeuge |

## Weg einer Datei

- **Von diesem PC** (`file:///….pdf`): Pellucid öffnet die Datei selbst, noch bevor der Tab lädt. Nur was in den ersten 1024 Bytes `%PDF-` enthält, kommt weiter. Dieselbe Regel gilt beim Speichern.
- **Aus dem Netz**: `net.rs` hält jede Antwort auf ein ganzes Dokument an, sobald ihr Kopf da ist (CDP `Fetch`). Ist es ein PDF zum Anzeigen, liest Pellucid den Inhalt genau dieser Antwort. Es fragt nicht noch einmal, darum gelten Anmeldung und POST. Alles andere läuft sofort weiter.
- **Lange Übertragungen**: Wechselt der Tab, bricht Chromium die Anfrage der alten Seite ab. Darum wartet Pellucid ihr Ende ab. Dauert sie länger als 0,7 s und bietet der Server Teilstücke an (`Accept-Ranges`, `ETag` oder `Last-Modified`), holt `resume` den Rest selbst, über WinHTTP: derselbe Proxy wie der Browser (auch PAC und WPAD), dieselben Cookies, keine Weiterleitungen, Schluss nach 20 s Stillstand. Er lässt es, wenn eine Erweiterung einen Proxy setzen darf oder die Cookies nicht sicher dieselben sind (strenge bei fremder Herkunft, geteilte). Das PDF steht dann schon beim Laden da, wenn es linearisiert ist. Lehnt der Server ab, bleibt es beim Warten.
- **`blob:`** läuft an `Fetch` vorbei. Pellucid hält den Wechsel an und holt die Bytes aus der Seite, solange sie noch lebt. In einem neuen Tab kommen sie von dort, weil die alte Seite noch offen ist.
- **PDFs in Rahmen** zeigt weiter der eingebaute Viewer.

Der Tab wechselt dann auf `pellucid-pdf://view/view?d=<Nummer>`. In Adresszeile, Verlauf und für die KI steht die echte Adresse, `pdf::navigated` übersetzt.

## Bild auf den Schirm

Die Oberfläche bestellt Kacheln (`want`), der Prozess zeichnet sie in gemeinsamen Speicher (WebView2 SharedBuffer, 64 MB), die Oberfläche kopiert sie auf ein Canvas. Gescrollt wird mit dem gewöhnlichen Scrollen von Chromium, deshalb läuft es auch weiter, wenn eine Kachel länger braucht. Eine native Fläche mit DirectComposition ist nicht gebaut: Es fallen schon so keine Bilder aus, und Auswahl, Bildschirmleser und Vollbild müssten daneben ein zweites Mal gebaut werden.

Ändert sich die Größe oft, etwa beim Ziehen eines Teilers, werden vorhandene Bilder nur skaliert. Scharf gezeichnet wird 90 ms nach der letzten Änderung.

Eine fertige Kachel zeichnet der Prozess nie ein zweites Mal in denselben Speicher, auch wenn sie noch auf der nächsten Wunschliste steht. Die Anzeige kopiert dort vielleicht gerade heraus und bekäme eine halb leere Seite.

## Bearbeiten

Jede Änderung ist ein Auftrag an den Prozess (`apply`, Liste in `engine::Op`) und steht in der Oberfläche im Verlauf. Rückgängig spielt alles bis auf den letzten Auftrag neu ein (`rebuild`), ebenso nach einem Absturz oder wenn der Tab geschlafen hat. Pellucid hält jeden Schritt mit (`steps`), damit er auch den Absturz der Anzeige selbst übersteht. Die Datei bleibt unberührt.

Gespeichert wird in eine Zwischendatei daneben. Der Prozess bekommt nur ein Schreibrecht darauf, das ihm Pellucid danach wieder nimmt. Dann muss sie sich allein öffnen lassen, wird geprüft und umbenannt. Bis dahin wartet jede weitere Änderung, und Beenden oder Herunterfahren wartet auch. Unterschriften liegen in `<Daten>/pdf.json`.

Danach gehört der Tab der gespeicherten Datei (`belongs`): Titel, Adresse, Verlauf und Sitzung. Der Prozess arbeitet mit dem Original und den Schritten weiter, darum geht Rückgängig auch noch nach dem Speichern. Eine unveränderte Kopie aus dem Netz ändert am Tab nichts. Fehlt die Datei später, sagt die Anzeige das und nennt den Ort (`lost`).

**Entwürfe** (`drafts.rs`): Spätestens zwei Sekunden nach einer Änderung stehen die Schritte, die der gespeicherten Fassung fehlen, in `<data>/pdf/draft-<Prüfsumme des Pfads>.json`, egal wie er geschrieben ist (`file://`, `%20`, Groß und Klein). Endet Pellucid hart, fragt die Anzeige beim nächsten Öffnen einmal, ob sie sie wiederherstellen soll. Der Entwurf gilt nur für genau dieselbe Datei: Prüfsumme über den ganzen Inhalt, wie er beim Öffnen oder nach dem eigenen Speichern war (`crates/pdf/src/base.rs`), nie über das, was beim Schreiben des Entwurfs auf der Platte liegt. Gerechnet wird sie erst, wenn ein Entwurf sie braucht, die erste Seite wartet nie darauf. Fehlt ein angehängtes PDF oder sieht es anders aus, nennt die Anzeige es und behält den Entwurf. Angeboten wird dann nur, was vor dem Anhängen kam. Mit „Später“ wartet er als `draft-….wait.json` und kommt beim nächsten Öffnen wieder dran, neue Änderungen bekommen ihren eigenen. Er verschwindet nach Speichern, Verwerfen, Zurücknehmen, mit dem Verlauf und nach 30 Tagen. Er enthält, was jemand eingetippt hat, unverschlüsselt, aber weder Adresse noch Passwort. Keinen gibt es für PDFs aus einem Formular oder aus `blob:` und für einen Stand, der hinter die gespeicherte Fassung zurückgenommen wurde. Private Fenster schalten ihn an einer Stelle ab: `drafts::allowed`.

**Fremde Änderungen:** Andere Programme dürfen eine offene Datei ändern und ersetzen. Schreibt eines hinein, passen die Schritte nicht mehr dazu: Die Anzeige sagt es, Speichern und Neustart des Prozesses gehen dann nicht mehr. Ersetzt es sie am selben Ort, arbeitet der Tab mit der alten Fassung weiter. Wer beim Speichern dieses Ziel wählt, wird vorher gefragt. Ändert sich ein Ziel, während Pellucid schreibt, bleibt es, wie es ist.

**Anfassen** (`pick.js`): Eine gewählte Anmerkung trägt einen Rahmen, der auf der Seite liegt und mit ihr scrollt. Ziehen, Pfeiltasten und Plus/Minus ergeben den Auftrag `shift {page, index, at, by, k}`. Der Index bleibt dabei gleich. Eine Unterschrift ist eine Zeichnung mit dem Betreff `Signature`. Getippte Namen und Bilder werden zu waagrechten Linien, darum gilt für alle derselbe Weg.

## Schutz

- Jeder Prozess hat seinen eigenen App-Container (`Pellucid.Pdf.<0 bis 63>`, die Namen wiederholen sich) ohne jede Freigabe: kein Netz, keine Dateien. Job: keine Kindprozesse, höchstens 3 GB, endet mit Pellucid. Eigener leerer Desktop, keine Umgebungsvariablen von Pellucid. Der Test `the_sandbox_holds` versucht all das von innen.
- PDFium ist ohne JavaScript gebaut.
- Die DLL liegt gepackt in der exe. Beim ersten PDF kommt sie nach `<Daten>/pdf/`, wird gegen ihre Prüfsumme geprüft und bleibt ab da gesperrt, solange Pellucid läuft.
- Die Anzeige läuft unter einem eigenen Schema, `pellucid-pdf:`. Chromium lässt Erweiterungen dort nicht hin, auch nicht mit `<all_urls>`, `scripting`, `debugger` oder Bildschirmfoto. Unter `https://` konnten sie das PDF lesen.
- Pellucid beantwortet das Schema nur in Tabs, die gerade ein PDF zeigen. Befehle nimmt es nur von dort an, und nur die aus `receive`. Es schickt nur etwas, solange der Tab wirklich dieses Dokument zeigt. `Cross-Origin-Opener-Policy` trennt ihn von Websites, die ihn geöffnet haben oder die er geöffnet hat. Andere Tabs bekommen den Kopf nicht, er kostet rund 35 ms.
- Unterschriften bekommt die Anzeige erst, wenn jemand das Menü dafür öffnet.
- Verweise führen nur zu `http`, `https` und `mailto`, und nur nach einem Klick.
- Die KI liest den Text (`pdf::read`), klicken und tippen darf sie in einem PDF nicht.

## Messen

`--set PELLUCID_PDF_PLAIN=1` (nur Debug-Bau) zeigt alles im eingebauten Viewer, zum Vergleichen. Die Anzeige setzt Marken: `pdf-boot`, `pdf-open`, `pdf-first` (`performance.getEntriesByType('mark')`).
