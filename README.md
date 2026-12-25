<p align="center"><img src="assets/logo/pellucid-256.png" width="112" alt="Pellucid"></p>
<h1 align="center">Pellucid</h1>

Ein schlanker Browser für Windows. Er blockiert Werbung und Tracker, startet schnell und sieht aus wie ein Browser. KI gibt es nur, wenn du sie im Setup wählst.

*English version below.*

> Version 0.1, frisch gebaut. Zum Ausprobieren gut, für Bankgeschäfte und als einziger Browser noch zu jung.

![Vorschläge beim Tippen](docs/bilder/vorschlaege.png)

## Was er kann

- **Surfen:** Tabs oben, Adresse und Suche in einem Feld, Vorschläge aus Verlauf, Lesezeichen und Suchmaschine. Neue Fenster gehen immer als Tab auf. Tabs im Hintergrund schlafen ein und geben Arbeitsspeicher frei.
- **Werbung und Tracker:** Braves Filter-Engine mit EasyList, EasyPrivacy und den uBlock-Listen. Je Website abschaltbar.
- **Umziehen:** Lesezeichen und Verlauf aus Chrome, Edge, Brave und Comet übernehmen.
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

- Keine Browser-Erweiterungen, also auch keine Passwortmanager-Erweiterung.
- Keine Synchronisierung, kein Sprachmodus, nur Windows 10 und 11.
- Bei Werbung in YouTube-Videos gibt es keine Zusage.
- Kein automatisches Update des Browsers. Die Filterlisten und WebView2 aktualisieren sich selbst.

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

Alles liegt unter `%LOCALAPPDATA%\Pellucid`, Schlüssel und Anmeldungen in der Windows-Anmeldeinformationsverwaltung. Pellucid selbst sendet nichts an uns. Netzverkehr entsteht durch deine Websites, Suchvorschläge (abschaltbar), die Filterlisten, Microsofts WebView2 und, wenn du fragst, deinen KI-Anbieter.

## Lizenz

Der Code steht unter der [Mozilla Public License 2.0](LICENSE). Die mitgelieferten Filterlisten und Scriptlets haben eigene Lizenzen (GPL-3.0 und CC BY-SA 3.0), siehe [assets/lists/NOTICE](assets/lists/NOTICE). Die fertige `pellucid.exe` enthält beides und steht deshalb unter der [GPL-3.0](assets/lists/LICENSE-GPL-3.0.txt). Alle Lizenztexte zeigt Pellucid unter Einstellungen, Über, Lizenzen.

---

## English

Pellucid is a lean browser for Windows, written in Rust on top of WebView2. It blocks ads and trackers and keeps the layout you already know. During setup you choose *Lite* (no AI at all) or *AI*, which adds an assistant that answers questions about pages, rewrites selected text and carries out tasks in the browser with your approval. You pick the provider: an API key, your ChatGPT plan, the Claude Code program installed on your PC, or a local model.

This is version 0.1. There are no browser extensions, no sync and no automatic app updates yet, and ad blocking inside YouTube videos is not guaranteed.

Build with `cargo build --release`. The interface is available in German and English; the documentation is in German. Code: MPL-2.0. Bundled filter lists: GPL-3.0 and CC BY-SA 3.0, see [NOTICE](assets/lists/NOTICE). The built `pellucid.exe` contains both and is therefore distributed under the GPL-3.0.
