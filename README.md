<p align="center"><img src="assets/logo/pellucid-256.png" width="112" alt="Pellucid"></p>
<h1 align="center">Pellucid</h1>

Ein schlanker Browser für Windows. Er blockiert Werbung und Tracker, startet schnell und sieht aus wie ein Browser. KI gibt es nur, wenn du sie im Setup wählst.

*English version below.*

> Version 0.3, noch jung. Zum Ausprobieren gut, für Bankgeschäfte und als einziger Browser noch nicht reif genug.

![Vorschläge beim Tippen](docs/bilder/vorschlaege.png)

## Was er kann

- **Surfen:** Tabs oben, Adresse und Suche in einem Feld, Vorschläge aus Verlauf, Lesezeichen und Suchmaschine. Neue Fenster gehen immer als Tab auf. Tabs im Hintergrund schlafen ein und geben Arbeitsspeicher frei.
- **Ordnung:** Tabs in Gruppen sammeln, einklappen oder weglegen und später zurückholen. Zwei Seiten nebeneinander zeigen, dafür einen Tab an den Rand ziehen.
- **Schnellsuche:** Strg+K sucht in Tabs, Verlauf, Lesezeichen, Downloads, Einstellungen und Befehlen.
- **PDF:** lesen, durchsuchen, markieren, zeichnen, Formulare ausfüllen und unterschreiben. Gezeichnet wird das PDF in einem abgeschotteten Prozess ohne Zugriff auf Netz und Dateien.
- **Extras:** Links laden vor, während du auf sie zeigst. Lesemodus mit Vorlesen und Turbo beim Spielen schaltest du bei Bedarf ein.
- **Werbung und Tracker:** Braves Filter-Engine mit EasyList, EasyPrivacy und den uBlock-Listen. Je Website abschaltbar.
- **Erweiterungen:** aus dem Chrome Web Store oder aus einem Ordner. Nicht jede läuft vollständig, siehe unten.
- **Mini-Player:** Verlässt du einen Tab mit laufendem Video, läuft es in einem kleinen Fenster weiter. Abschaltbar.
- **Umziehen:** Lesezeichen und Verlauf aus Browsern der Chrome- und der Firefox-Familie übernehmen, Lesezeichen auch aus einer Datei.
- **Zwei Varianten:** *Lite* enthält in der Oberfläche keinerlei KI und stellt keine KI-Anfragen. *KI* ergänzt den Assistenten. Wechseln geht jederzeit in den Einstellungen.

### Der Assistent (Variante KI)

- Beantwortet Fragen zur offenen Seite oder zu mehreren Tabs und springt bei Zitaten zur Textstelle.
- Erklärt, übersetzt und formuliert markierten Text um.
- Führt Aufgaben im Browser aus, Schritt für Schritt sichtbar und jederzeit zu stoppen.
- Eigene Kurzbefehle mit `/`.

**Den Anbieter wählst du:** API-Schlüssel (Anthropic, OpenAI, OpenRouter oder eigener Server), dein ChatGPT-Abo, das auf dem PC installierte Claude Code, lokale Modelle über Ollama oder LM Studio. Welche Wege mit echtem Zugang geprüft sind und was die Anbieter erlauben, steht in [docs/anbieter.md](docs/anbieter.md).

**Schutz:** Text auf Webseiten ist für den Assistenten Inhalt und kein Befehl. Die Grenzen setzt Rust-Code, nicht das Modell: Neue Websites und folgenreiche Schritte brauchen dein Ja. Will eine Seite nach einem Klick des Assistenten etwas abschicken, das du nicht bestätigt hast, hält Pellucid es an und zeigt dir Ziel und Inhalt. In Postfach, Bank, Kasse und Kontoeinstellungen liest er nur, außer dein Auftrag nennt sie. Passwort- und Zahlungsfelder füllt er nie aus.

Vollkommen ist das nicht: Manche Websites ändern etwas schon beim Öffnen einer Adresse, und Verbindungen über WebSocket sieht der Schutz nicht. Lies darum die Rückfragen, und lass den Assistenten nichts erledigen, was du nicht rückgängig machen kannst. Die ganze Liste steht in [docs/entwurf.md](docs/entwurf.md).

## Was er nicht kann

- Erweiterungen laufen mit Lücken: keine Seitenleisten, keine eigenen Tastenkürzel, keine Zahlen am Knopf, keine Bildschirmfotos, kein Manifest V2. Rechte, die eine Erweiterung erst im Betrieb verlangt, bekommt sie nicht. Ob deine läuft, zeigt nur der Versuch. Die Bedingungen des Chrome Web Store sehen andere Browser nicht ausdrücklich vor. Einzelheiten in [docs/erweiterungen.md](docs/erweiterungen.md).
- Eine Erweiterung mit Zugriff auf alle Websites liest dort mit, wie in jedem Browser, auch auf Anmeldeseiten. Die Oberfläche von Pellucid und den Assistenten erreicht sie nicht.
- Die Unterschrift in einem PDF ist eine Zeichnung und keine geprüfte digitale Signatur. War das PDF schon digital signiert, wird die Signatur durch Änderungen ungültig. Erweiterungen kommen an geöffnete PDFs nicht heran, auch Übersetzer und Passwortmanager nicht. Änderungen speicherst du selbst: Stürzt die ganze Browser-Laufzeit ab, sind die ungespeicherten weg.
- Links laden nur vor, wenn sie harmlos aussehen und auf derselben verschlüsselten Website liegen. Zu anderen Websites baut Pellucid nur die Verbindung auf.
- Der Turbo erkennt Spiele am Vollbild und an der Last der Grafikkarte. Nicht jedes Spiel fällt darunter.
- Der Mini-Player findet nicht jedes Video. Während der Assistent in einem Tab arbeitet, bleibt er dort zu.
- Beim Umziehen kommen keine Passwörter, Cookies und Erweiterungen mit.
- Keine Synchronisierung, kein Sprachmodus, nur Windows 10 und 11.
- Bei Werbung in YouTube-Videos gibt es keine Zusage.
- Die Programmdatei ist nicht mit einem gekauften Zertifikat signiert, darum warnt Windows beim ersten Start (siehe unten).

## Installieren

1. `pellucid.exe` von der [Release-Seite](https://github.com/clemensjl/pellucid/releases/latest) laden und starten.
2. Windows zeigt wahrscheinlich „Der Computer wurde durch Windows geschützt“, weil die Datei nicht mit einem gekauften Zertifikat signiert ist. Wenn du sie von der Release-Seite oben hast: **Weitere Informationen**, dann **Trotzdem ausführen**. Auf manchen Firmen- und Schul-PCs ist das gesperrt.
3. Pellucid bietet an, sich einzurichten: nur für dich, ohne Administratorkennwort. Entfernen geht unter „Installierte Apps“, auf Wunsch samt Daten.

**Updates** sucht Pellucid selbst und lädt sie im Hintergrund, eingesetzt werden sie erst auf deinen Klick. Abschalten geht in den Einstellungen unter „Über“. Jedes Update ist mit einem eigenen Schlüssel unterschrieben, startet die neue Version nicht, kommt die alte zurück. Wie das geht: [docs/update.md](docs/update.md). Was neu ist: [CHANGELOG.md](CHANGELOG.md).

## Bauen

Voraussetzungen: Windows, [Rust](https://rustup.rs) mit den Visual-Studio-Build-Tools (C++) und die WebView2-Laufzeit, die auf Windows 11 schon da ist.

```
cargo build --release
target\release\pellucid.exe
```

Einrichten mit Eintrag im Startmenü, später genauso aktualisieren: `powershell -ExecutionPolicy Bypass -File tools\installieren.ps1`.

Zum Ausprobieren ohne Spuren: `pellucid.exe --data-dir C:\pfad\testprofil`. Die Oberfläche ist HTML, CSS und JavaScript ohne Build-Schritt und liegt in `ui/`.

Aufbau und Entscheidungen: [docs/entwurf.md](docs/entwurf.md). Mitbauen: [docs/arbeitsregeln.md](docs/arbeitsregeln.md).

## Daten

Alles liegt unter `%LOCALAPPDATA%\Pellucid`, Schlüssel und Anmeldungen in der Windows-Anmeldeinformationsverwaltung. Pellucid selbst sendet nichts an uns. Netzverkehr entsteht durch deine Websites, Suchvorschläge (abschaltbar), die Suche nach Updates bei GitHub (abschaltbar), die Filterlisten, deine Erweiterungen und die tägliche Suche nach neuen Fassungen von ihnen in ihrem Store, Microsofts WebView2 und, wenn du fragst, deinen KI-Anbieter.

## Lizenz

Der Code steht unter der [Mozilla Public License 2.0](LICENSE). Die mitgelieferten Filterlisten und Scriptlets haben eigene Lizenzen (GPL-3.0 und CC BY-SA 3.0), siehe [assets/lists/NOTICE](assets/lists/NOTICE). Die fertige `pellucid.exe` enthält beides und steht deshalb unter der [GPL-3.0](assets/lists/LICENSE-GPL-3.0.txt). Alle Lizenztexte zeigt Pellucid unter Einstellungen, Über, Lizenzen.

---

## English

Pellucid is a lean browser for Windows, written in Rust on top of WebView2. It blocks ads and trackers and keeps the layout you already know. During setup you choose *Lite* (no AI at all) or *AI*, which adds an assistant that answers questions about pages, rewrites selected text and carries out tasks in the browser with your approval. You pick the provider: an API key, your ChatGPT plan, the Claude Code program installed on your PC, or a local model.

This is version 0.3. Tabs can be grouped, put away and brought back, two pages can sit side by side, and Ctrl+K searches tabs, history, bookmarks, settings and commands. PDFs open in a built-in viewer that can highlight, draw, fill in forms and sign. A reading mode and a gaming mode that frees memory are optional.

Chrome extensions can be installed, but not all of them work fully: there are no side panels, no extension shortcuts, no screenshots and no Manifest V2. An extension with access to all websites can read everything there, as in any browser. Bookmarks and history can be imported from Chrome- and Firefox-based browsers, passwords and cookies cannot. There is no sync yet, and ad blocking inside YouTube videos is not guaranteed. When you leave a tab with a playing video, it continues in a small window, which you can turn off.

**Install:** download `pellucid.exe` from the [release page](https://github.com/clemensjl/pellucid/releases/latest) and start it. The file is not signed with a paid certificate, so Windows will probably show “Windows protected your PC”. If you got the file from that page, choose **More info**, then **Run anyway**. Pellucid then offers to set itself up, no administrator password needed. It looks for updates on GitHub, which you can turn off, and installs them only when you click.

**Data:** everything stays in `%LOCALAPPDATA%\Pellucid`, keys and sign-ins in the Windows Credential Manager. Pellucid sends nothing to us. Network traffic comes from the websites you open, search suggestions and update checks on GitHub (both can be turned off), the filter lists, your extensions and a daily check for new versions of them in their store, Microsoft's WebView2 and, when you ask, your AI provider.

Build with `cargo build --release`. The interface is available in German and English; the documentation is in German. Code: MPL-2.0. Bundled filter lists: GPL-3.0 and CC BY-SA 3.0, see [NOTICE](assets/lists/NOTICE). The built `pellucid.exe` contains both and is therefore distributed under the GPL-3.0.
