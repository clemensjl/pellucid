<p align="center"><img src="assets/logo/pellucid-256.png" width="112" alt=""></p>
<h1 align="center">Pellucid</h1>
<p align="center">Ein kleiner quelloffener Browser für Windows mit eingebautem Werbeblocker. KI ist freiwillig und aus, solange du sie nicht wählst.</p>
<p align="center"><a href="README.md">English</a> · <a href="https://github.com/clemensjl/pellucid/releases/latest">Herunterladen</a> · <a href="docs/privacy.de.md">Daten und Verbindungen</a> · <a href="CHANGELOG.md">Neuerungen</a> (Englisch)</p>

![Startseite von Pellucid: der Name, ausgeschnitten vor einer Pixel-Landschaft, ein Suchfeld und ein Zähler für blockierte Werbung](docs/bilder/start-page.webp)

Pellucid ist für Leute, die Werbeblocker, Tab-Gruppen und PDF-Bearbeitung in einem Programm wollen, ohne Konto. Fenster, Oberfläche und Blocker sind selbst gebaut, in Rust, HTML und JavaScript. Die Seiten zeigt Microsofts WebView2 an. Die Engine ist also dieselbe wie in Microsoft Edge, und Windows hält sie aktuell.

> **Version 0.1, die erste Veröffentlichung.** Zum Ausprobieren gut, für Bankgeschäfte und als einziger Browser noch nicht reif genug. Es gibt keine Synchronisierung und keine Passwortverwaltung, und Chrome-Erweiterungen laufen nur zum Teil. [Alle Grenzen](#was-er-nicht-kann)

**[Pellucid für Windows x64 herunterladen](https://github.com/clemensjl/pellucid/releases/latest/download/pellucid.exe)** · [Prüfen und installieren](#installieren) · [Roadmap](ROADMAP.md) · [Mitmachen](CONTRIBUTING.md)

[Pellucid 0.1.1](https://github.com/clemensjl/pellucid/releases/tag/v0.1.1) ist für Windows x64 verfügbar. Wenn du 0.1.0 installiert hast, findest du den Update-Hinweis im Browsermenü. Die Neuerungen stehen im [Änderungsprotokoll](CHANGELOG.md).

## Was er kann

**Tab-Seitenleiste.** Schalte die Tab-Seitenleiste in den Einstellungen ein. Links erscheinen die Symbole deiner Tabs. Der Pfeil blendet die Titel ein, ein Rechtsklick öffnet das bekannte Tab-Menü.

**Videowiedergabe.** Unter **Hilfe und Diagnose** kannst du den Dynamikumfang der Anzeige und die Unterstützung für 10-Bit-Video prüfen. [Voraussetzungen für HDR](docs/hdr.md)

**Speicherverbrauch ansehen.** Mit **Umschalt+Esc** öffnest du den Taskmanager. Dort kannst du Hintergrundtabs anhalten und Ausnahmen für einzelne Websites eintragen. [So messen wir den Speicherverbrauch](docs/benchmarks.md)

![Taskmanager mit einem ruhenden Tab und zwei aktiven Seiten, Speicher pro Hauptprozess und einstellbarem Tab-Ziel](docs/bilder/task-manager.webp)

**Lesbarkeit anpassen.** Vergrößere die Bedienelemente unabhängig von Webseiten, schalte die Transparenz aus oder reduziere Bewegung. [Tastatur und Barrierefreiheit](docs/accessibility.md)

**Zwei Seiten nebeneinander, Tabs in Gruppen.** Zieh einen Tab an den Rand der Seite, und du siehst zwei Seiten zugleich. Gruppen lassen sich einklappen oder ganz weglegen und später zurückholen. Weggelegt brauchen sie keinen Arbeitsspeicher.

![Zwei Wikipedia-Artikel nebeneinander, beide in einer Tab-Gruppe namens Iceland trip](docs/bilder/split-view.webp)

**Arbeitsspeicher sparen.** Pellucid hält nach Möglichkeit fünf Seiten wach, bei wenig freiem Speicher zwei bis drei. Ältere Hintergrundtabs können schon vor der eingestellten Wartezeit einschlafen. Erkennt Pellucid keine Eingaben und hat der Tab keinen Seitenverlauf, kann er beim nächsten Öffnen neu laden. Mit „Nie“ in den Einstellungen für den Tab-Ruhezustand schaltest du diese Automatik aus.

**Schnellsuche.** Strg+K sucht in Tabs, Verlauf, Lesezeichen, Downloads, Einstellungen und Befehlen.

![Die Schnellsuche zeigt zu den Buchstaben sourd zwei offene Tabs, ein Lesezeichen und die Websuche](docs/bilder/quick-search.webp)

**PDF-Anzeige.** Lesen, durchsuchen, markieren, zeichnen, Notizen setzen, Formulare ausfüllen, unterschreiben und Seiten ordnen. Verarbeitet wird das PDF in einem abgeschotteten Prozess ohne Zugriff auf Netz und Dateien.

![Ein PDF mit Seitenvorschau links und einem gelb markierten Satz](docs/bilder/pdf-viewer.webp)

Außerdem dabei:

- Ein privates Fenster. Verlauf und Cookies daraus werden gelöscht, sobald du es schließt.
- Werbung und Tracker blockieren mit Braves Filter-Engine, EasyList, EasyPrivacy und den Listen von uBlock Origin. Je Website abschaltbar.
- Erweiterungen aus dem Chrome Web Store oder aus einem Ordner, [mit Lücken](docs/erweiterungen.md).
- Ein Mini-Player, in dem ein Video weiterläuft, wenn du seinen Tab verlässt.
- Lesezeichen und Verlauf aus Browsern der Chrome- und der Firefox-Familie übernehmen.
- Auf Wunsch: Lesemodus mit Vorlesen, und Turbo, der Tabs schlafen legt, während ein Spiel im Vollbild läuft.

Die Oberfläche gibt es auf Deutsch und Englisch. Die Bilder zeigen die englische.

### Die Variante KI

Beim Einrichten wählst du *Lite* oder *KI*, wechseln geht später in den Einstellungen. *Lite* zeigt keine KI und stellt keine KI-Anfragen. *KI* bringt einen Assistenten, der Fragen zu offenen Seiten beantwortet, markierten Text erklärt oder umformuliert und vor deinen Augen Aufgaben im Browser erledigt.

Wer antwortet, bestimmst du: Anthropic, OpenAI, OpenRouter oder ein eigener Server mit API-Schlüssel, dein ChatGPT-Abo, das auf dem PC installierte Claude Code oder ein lokales Modell über Ollama oder LM Studio. Was die Anbieter erlauben und welche Wege geprüft sind, steht in [docs/anbieter.md](docs/anbieter.md).

Text auf Websites kann Anweisungen enthalten, die einen Assistenten in die Irre führen sollen. Die Grenzen setzt deshalb der Code von Pellucid, außerhalb des Modells. Neue Websites und folgenreiche Schritte brauchen dein Ja. Will eine Seite nach einem Klick des Assistenten etwas abschicken, das du nicht bestätigt hast, hält Pellucid die Anfrage an und zeigt dir Ziel und Inhalt. Passwort- und Zahlungsfelder füllt der Assistent nie aus.

Dieser Schutz hat Lücken. Manche Websites ändern etwas schon beim Öffnen einer Adresse, und Verbindungen über WebSocket sind nicht erfasst. Lies die Rückfragen und gib ihm keine Aufgaben, die du nicht rückgängig machen könntest. Alle bekannten Lücken stehen in [docs/entwurf.md](docs/entwurf.md).

## Was er nicht kann

- **Plattformen:** nur Windows 10 und 11 auf x64.
- **Fehlt:** Synchronisierung, eine Liste gespeicherter Passwörter, Spracheingabe. Beim Umziehen kommen Passwörter, Cookies und Erweiterungen nicht mit.
- **Erweiterungen:** keine Seitenleisten, keine Tastenkürzel, keine Zahlen am Knopf, keine Bildschirmfotos, kein Manifest V2 und keine Rechte, die erst später verlangt werden. Ob deine läuft, zeigt der Versuch. Die Bedingungen des Chrome Web Store sehen andere Browser nicht ausdrücklich vor. Eine Erweiterung mit Zugriff auf alle Websites kann dort mitlesen, wie in jedem Browser.
- **PDF:** Die Unterschrift ist eine Zeichnung und keine geprüfte digitale Signatur. Änderungen an einem digital signierten PDF machen dessen Signatur ungültig. Erweiterungen kommen an geöffnete PDFs nicht heran. Nach einem Absturz bietet Pellucid an, ungespeicherte Änderungen wiederherzustellen, die letzten Sekunden können fehlen. Bei PDFs, die eine Website erst beim Öffnen erzeugt, geht das nicht.
- **Werbung in YouTube-Videos:** Dass sie blockiert wird, ist nicht zugesagt.
- **Mini-Player und Turbo:** Sie erkennen nicht jedes Video und nicht jedes Spiel.
- **Unabhängigkeit von Microsoft:** Mit WebView2 kommen Microsofts eigene Datenerhebung und SmartScreen mit. [Einzelheiten](docs/privacy.de.md#microsoft-webview2)
- **Signatur des Programms:** Es hat kein gekauftes Zertifikat, darum warnt Windows beim ersten Start.

## Installieren

Ab 0.1.1 bringt dich „Direkt loslegen“ in die Lite-Version. „Einrichtung mit Import“ übernimmt auf Wunsch Lesezeichen und Verlauf. Für ein eigenes Profil auf einem USB-Stick entpackst du das portable ZIP in einen beschreibbaren Ordner. [Installation und Hilfe](docs/installation.md)

Du brauchst Windows 10 oder 11 (64 Bit, x64) und die [WebView2-Laufzeit](https://developer.microsoft.com/microsoft-edge/webview2/). In Windows 11 ist sie enthalten, auf den meisten PCs mit Windows 10 ist sie schon da.

1. Lade `pellucid.exe` von der [Release-Seite](https://github.com/clemensjl/pellucid/releases/latest).
2. Prüfe die Datei. In der PowerShell, im Ordner mit dem Download:

   ```powershell
   (Get-FileHash .\pellucid.exe -Algorithm SHA256).Hash
   ```

   GitHub zeigt die SHA-256 auf der Release-Seite neben der Datei. Beide müssen gleich sein, Groß- und Kleinschreibung ist egal. Dann ist der Download vollständig und unverändert. Ob du dem Projekt vertraust, sagt dir das nicht.
3. Starte sie. Windows zeigt wahrscheinlich „Der Computer wurde durch Windows geschützt“, weil der Datei ein gekauftes Zertifikat fehlt. Stimmt die Prüfsumme, wähle **Weitere Informationen**, dann **Trotzdem ausführen**. Auf manchen Firmen- und Schul-PCs ist das gesperrt.
4. Pellucid bietet an, sich einzurichten, nur für dich und ohne Administratorkennwort. Entfernen geht unter „Installierte Apps“, auf Wunsch samt Daten.

Pellucid sucht bei GitHub nach Updates und setzt sie erst auf deinen Klick ein. Jedes Update ist mit einem Schlüssel unterschrieben, der nicht bei GitHub liegt. Startet die neue Version nicht, kommt die alte zurück. Die Suche schaltest du unter Einstellungen → Über ab.

## Deine Daten

Pellucid hat keine Telemetrie, kein Konto und keinen eigenen Server. Deine Daten liegen in `%LOCALAPPDATA%\Pellucid`, API-Schlüssel in der Windows-Anmeldeinformationsverwaltung. Diese Verbindungen gibt es neben den Websites, die du öffnest:

| Verbindung | Ab Werk | Abschalten |
|---|---|---|
| Suchvorschläge: Was du tippst, geht an deine Suchmaschine, ohne Änderung ist das Google | an | Einstellungen → Allgemein |
| Vorausladen: Seiten und Verbindungen, wenn du auf einen Link zeigst oder eine Adresse tippst | an | Einstellungen → Extras |
| Filterlisten von `easylist.to` und `ublockorigin.github.io`, täglich | an | nur zusammen mit dem Blocker |
| Updates von `github.com`, alle 6 Stunden | an | Einstellungen → Über |
| Neue Fassungen von Erweiterungen aus dem Store von Chrome oder Edge, täglich | nur mit Erweiterungen | Erweiterungen entfernen |
| Symbole der Websites für die Tab-Leiste | an | kein Schalter |
| Microsoft SmartScreen und Diagnose von WebView2 | an | Windows-Einstellungen |
| Dein KI-Anbieter | aus | Variante Lite |

WebView2 bietet außerdem an, Passwörter zu speichern. Das schaltest du in den Einstellungen ab, und unter „Browserdaten löschen“ entfernst du alle gespeicherten. Auflisten oder einzeln löschen kann Pellucid sie nicht.

Adressen, Zeitpunkt und Inhalt jeder Verbindung: [docs/privacy.de.md](docs/privacy.de.md).

## Selbst bauen

Du brauchst:

- Windows 10 oder 11, x64
- [Rust](https://rustup.rs) ab 1.91 mit dem Ziel `x86_64-pc-windows-msvc`, das rustup von selbst einrichtet
- die [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) mit „Desktopentwicklung mit C++“ samt Windows SDK
- Git, und zum Starten die WebView2-Laufzeit

```powershell
git clone https://github.com/clemensjl/pellucid.git
cd pellucid
.\setup.ps1
```

Das Skript prüft die Voraussetzungen und startet ein eigenes Entwicklungsprofil. Mit `.\setup.ps1 -InstallPrerequisites` kannst du fehlende Werkzeuge installieren. Mit `.\setup.ps1 -BuildOnly` entfällt der Start. [Details zum Setup](docs/installation.md) und [Prüfungen](CONTRIBUTING.md).

PDFium liegt als fertige DLL bei. Woher sie kommt und welcher Quelltext dazu gehört: [assets/pdfium/HERKUNFT.md](assets/pdfium/HERKUNFT.md) (Englisch).

## Dokumente

Den englischen Einstieg findest du in der [Architekturübersicht](docs/architecture.md) und der [Anleitung für Übersetzungen](docs/translations.md).

| Dokument | Inhalt |
|---|---|
| [privacy.de.md](docs/privacy.de.md) | Jede Verbindung und alles, was gespeichert wird |
| [entwurf.md](docs/entwurf.md) | Aufbau, Entscheidungen, Schutz vor Fehlern des Assistenten und dessen Lücken |
| [ipc.md](docs/ipc.md) | Befehle und Ereignisse zwischen Oberfläche und Rust |
| [erweiterungen.md](docs/erweiterungen.md) | Erweiterungen: was geht, was nicht und warum |
| [pdf.md](docs/pdf.md) | Die PDF-Anzeige und ihre Abschottung |
| [anbieter.md](docs/anbieter.md) | KI-Anbieter: Zugang, Bedingungen, Stand der Prüfung |
| [update.md](docs/update.md) | Updates, Einrichten und Veröffentlichen |

Mitbauen: [CONTRIBUTING.md](CONTRIBUTING.md). Sicherheitslücken: [SECURITY.md](SECURITY.md), bitte nicht als öffentliches Issue. Beides ist auf Englisch, Meldungen auf Deutsch sind willkommen.

## Lizenz

Der Code steht unter der [Mozilla Public License 2.0](LICENSE). Die fertige `pellucid.exe` enthält auch Filterlisten und Scriptlets unter der GPL-3.0 und wird als Ganzes unter der [GPL-3.0](assets/lists/LICENSE-GPL-3.0.txt) weitergegeben. [NOTICE](assets/lists/NOTICE) nennt alle Quellen. Die Lizenztexte zeigt Pellucid unter Einstellungen → Über → Lizenzen, hier stehen sie in [ui/licenses.txt](ui/licenses.txt).

Die Bilder zeigen Artikel der Wikipedia ([Strokkur](https://en.wikipedia.org/wiki/Strokkur), [Geyser](https://en.wikipedia.org/wiki/Geyser), CC BY-SA 4.0) mit einem [Foto von Christoph Strässler](https://commons.wikimedia.org/wiki/File:Strokkur_Geysir_(14135319580)_(cropped).jpg) (CC BY-SA 2.0). Die Bilder der geteilten Ansicht und der Schnellsuche stehen deshalb unter CC BY-SA 4.0. Pellucid gehört nicht zu Wikipedia, Microsoft, Google oder einem der KI-Anbieter.
