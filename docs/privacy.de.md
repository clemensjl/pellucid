# Daten und Verbindungen

*English: [privacy.md](privacy.md)*

Pellucid hat keine Telemetrie, kein Konto und keinen eigenen Server. Trotzdem spricht es mit anderen Computern, ebenso der Baustein von Microsoft, auf dem es aufbaut. Hier steht jede Verbindung, die Pellucid selbst öffnet, geprüft am Quelltext von Version 0.1.0. Wie bei jeder Anfrage im Internet sieht die Gegenseite dabei deine IP-Adresse.

Was die Websites laden, die du öffnest, bestimmen sie selbst, abzüglich dessen, was der Schild blockiert. Blockierte Anfragen verlassen den PC nicht.

## Verbindungen, die Pellucid öffnet

| Was | Wohin | Wann | Was wird gesendet | Abschalten |
|---|---|---|---|---|
| **Suchvorschläge** (ab Werk an) | Deine Suchmaschine. Vorgabe ist Google: `www.google.com`. Sonst `duckduckgo.com`, `api.bing.com`, `search.brave.com`, `ac.ecosia.org`, `www.startpage.com` | Beim Tippen in der Adressleiste oder auf der Startseite | Der bisher getippte Text, ohne Cookies. Text mit `/`, `\`, `:` oder `@` und reine Zahlen gehen nicht hinaus | Einstellungen → Allgemein → Suchvorschläge beim Tippen |
| **Vorausladen, dieselbe Website** (ab Werk an) | Die Website, auf der du bist | Wenn die Maus etwa 60 ms auf einem Link steht oder du dort drückst | Ein gewöhnlicher Seitenaufruf mit den Cookies dieser Website, wie bei einem Klick. Höchstens 24 Seiten je offener Seite. Links, die nach einer Handlung aussehen (Abmelden, Kaufen, Löschen), bleiben aus | Einstellungen → Extras → Vorausladen |
| **Vorausladen, andere Websites** (ab Werk an) | Die Website, zu der der Link führt | Wie oben | Nur Namensauflösung und verschlüsselte Verbindung. Keine Seite wird abgerufen, keine Cookies gehen mit, der Server sieht aber deine IP-Adresse und den Namen der Website | Derselbe Schalter |
| **Vorausladen beim Tippen** (ab Werk an) | Die Website des obersten Vorschlags, sobald er fertig in der Adressleiste steht | Beim Tippen | Nur die Verbindung, wie oben | Derselbe Schalter |
| **Filterlisten** (ab Werk an) | `easylist.to` (3 Listen) und `ublockorigin.github.io` (5 Listen) | Zuerst rund 4 Minuten nach dem Start, danach höchstens einmal am Tag. Auch auf „Jetzt aktualisieren“ | Je Liste eine Anfrage mit der Fassung, die du schon hast | Einstellungen → Schutz → Werbung und Tracker blockieren. Damit ist auch das Blockieren aus |
| **Updates** (ab Werk an) | `github.com` und der GitHub-Server, auf den es zum Laden weiterleitet | 20 Sekunden nach dem Start, dann höchstens alle 6 Stunden, nach einem Fehlschlag alle 30 Minuten | Eine Anfrage nach `update.json`, bei einer neuen Version deren Download. Dabei steht der Programmname „Pellucid“, nicht deine Version | Einstellungen → Über → Automatisch nach Updates suchen. „Jetzt prüfen“ geht weiter |
| **Erweiterungen** | Chrome Web Store: `clients2.google.com`. Edge Add-ons: `edge.microsoft.com`. Beide leiten auf ihre Download-Server weiter | Beim Hinzufügen, danach einmal am Tag für alle hinzugefügten, auch ausgeschaltete | Kennungen und Versionen deiner Erweiterungen und die Version von WebView2 | Erweiterungen entfernen. Ohne Erweiterung aus einem Store gibt es keine Anfrage |
| **Symbole der Websites** | Die Adresse, die die Website für ihr Symbol nennt | Solange die Seite offen ist. Danach behält Pellucid eine eigene Kopie, wiederhergestellte Tabs rufen also nichts ab, bevor du sie öffnest | Ein Bildabruf, meist aus dem Zwischenspeicher beantwortet. Der Schild filtert ihn möglicherweise nicht | Kein Schalter |
| **Große PDFs** | Der Server, von dem das PDF kommt | Wenn ein PDF länger als 0,7 Sekunden lädt | Der Rest derselben Datei, mit den Cookies, die der Browser schicken würde | Kein Schalter |

Das Vorausladen pausiert bei getakteter Verbindung, im Akkusparmodus, bei knappem Arbeitsspeicher, während der Turbo läuft, in PDFs und in Tabs, in denen der Assistent arbeitet. Mit Geräten im Heimnetz verbindet es sich nie.

## KI, nur in der Variante KI

In der Variante *Lite* passiert nichts davon.

| Anbieter | Wohin |
|---|---|
| Anthropic | `api.anthropic.com` |
| OpenAI | `api.openai.com` |
| OpenRouter | `openrouter.ai` |
| ChatGPT-Abo | `auth.openai.com` zum Anmelden und Erneuern, `api.openai.com` für Anfragen |
| Claude Code | Pellucid startet das Programm auf deinem PC. Es verbindet sich mit seinen eigenen Servern |
| Ollama, LM Studio | `127.0.0.1` auf deinem PC. Ollama folgt der Variable `OLLAMA_HOST`, die auf einen anderen Computer zeigen kann |
| Eigener Server | Die Adresse, die du einträgst |

- **Wenn du fragst,** bekommt der Anbieter deine Frage, das bisherige Gespräch, den Text der angehängten Seiten und markierten Text. Erledigt der Assistent eine Aufgabe, bekommt er auch den Inhalt der Seiten, auf denen er arbeitet. Was der Anbieter damit macht, regeln seine eigenen Bedingungen.
- **Beim Verbinden eines Anbieters** lädt Pellucid dessen Modellliste und schickt eine kurze Testfrage.
- **Beim Öffnen der KI-Einstellungen oder der Modellauswahl** prüft Pellucid, ob Ollama, LM Studio und dein eigener Server antworten. Bei einem verbundenen Online-Anbieter lädt die Modellauswahl dessen Modellliste.
- **Bei der Einrichtung der KI und beim Öffnen der KI-Einstellungen oder der Modellauswahl** ruft Pellucid, falls Claude Code oder Codex installiert ist, deren eigenen Statusbefehl auf, um zu sehen, ob du angemeldet bist. Zugangsdaten liest es nicht.
- **Die Anmeldung mit ChatGPT** schickt OpenAI eine zufällige Kennung für diesen PC. Sie bleibt für spätere Anmeldungen gleich, auch nach dem Abmelden. Gelöscht wird sie, wenn du Pellucid samt Daten entfernst.

## Microsoft WebView2

Die Seiten zeigt Microsoft Edge WebView2 an, das zu Windows 11 gehört. Was es sendet, hat Pellucid nicht vollständig in der Hand.

- **Microsoft Defender SmartScreen ist an.** Es schützt vor gefährlichen Websites und Downloads. Laut Microsoft gehen Adressen, die nicht auf einer lokalen Liste bekannter Websites stehen, an Microsoft, bei Downloads Dateiname, Prüfsumme und Adresse, jeweils mit einer Kennung deines Geräts. Pellucid hat dafür keinen Schalter. Die Windows-Einstellung „SmartScreen für Microsoft Edge“ schaltet es ab, dann auch in Edge.
- **Diagnosedaten und Absturzberichte** richten sich nach der Windows-Einstellung unter Datenschutz und Sicherheit → Diagnose und Feedback. Den Teil, den Microsoft erforderlich nennt, erhebt es immer.
- WebView2 wird von Microsoft aktualisiert, unabhängig von Pellucid.

Einzelheiten von Microsoft: [Data and privacy in WebView2](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/data-privacy), [Datenschutz in Microsoft Edge](https://learn.microsoft.com/en-us/legal/microsoft-edge/privacy).

Erweiterungen haben eigene Verbindungen. Eine mit Zugriff auf alle Websites kann dort mitlesen.

## Was auf deinem PC liegt

Das installierte Programm speichert dein Profil in `%LOCALAPPDATA%\Pellucid`. Die portable Ausgabe nutzt `Profile` neben der Programmdatei, das Entwicklerskript `%LOCALAPPDATA%\Pellucid-Development\Profile`. Mit `--data-dir` wählst du einen anderen Speicherort. Alle Profile eines Windows-Kontos teilen sich die Windows-Anmeldeinformationsverwaltung.

„Hilfe und Diagnose“ zeigt für den kopierbaren Bericht die Programmversion, die WebView2-Version, die Prozessorarchitektur und den Status des abgesicherten Modus an. Die Kopie bleibt lokal. Beim Öffnen des Meldeformulars auf GitHub wird kein Bericht angehängt.

Bei einer WinGet-Installation liegt das Profil in `%LOCALAPPDATA%\Pellucid-WinGet\Profile`. So bleiben deine Daten erhalten, wenn WinGet den Paketordner ersetzt. Auch nach der Deinstallation bleibt dieses Profil auf dem PC.

Im Profil liegen folgende Daten.

- Verlauf, Lesezeichen, Einstellungen, offene Tabs und Gruppen, Downloadliste
- im Unterordner `web`, verwaltet von WebView2: Cookies, Zwischenspeicher, Berechtigungen der Websites, Formulareingaben und gespeicherte Passwörter
- Erweiterungen, Filterlisten, Symbole von Websites und Unterschriften, die du für PDFs angelegt hast
- die Stelle, an der du in einem PDF warst, und Entwürfe ungespeicherter PDF-Änderungen, unverschlüsselt, damit sie sich nach einem Absturz wiederherstellen lassen

Ein privates Fenster hat einen eigenen Ordner, der beim Schließen gelöscht wird. Lesezeichen, die du dort setzt, und Dateien, die du herunterlädst, bleiben.

**Browserdaten löschen:** WebView2 führt für jede Website, die du benutzt hast, einen Punktestand mit Adresse und Zeitpunkt, in seiner Datei `web\EBWebView\Default\Preferences` und einer Kopie davon. Einen Weg, diese Einträge zu löschen, bietet es nicht. Die besuchten Websites lassen sich dort also weiter finden. Willst du sie loswerden, lösch alle deine Daten wie unten beschrieben.

API-Schlüssel und die Anmeldung bei ChatGPT liegen in der Windows-Anmeldeinformationsverwaltung, unter Namen, die mit `Pellucid/` beginnen.

**Gespeicherte Passwörter:** WebView2 bietet an, Passwörter zu speichern, und merkt sich Eingaben in Formularen. Das schaltest du in den Einstellungen ab. Schon gespeicherte werden weiter ausgefüllt, bis du sie unter „Browserdaten löschen“ entfernst. Auflisten oder einzeln löschen kann Pellucid sie nicht. Speichere auf einem gemeinsam genutzten PC keine.

Um alles zu löschen, entferne Pellucid in den Windows-Einstellungen unter „Installierte Apps“ und wähle dabei das Löschen deiner Daten. Hast du es nie eingerichtet, lösch den Ordner und die Einträge `Pellucid/` in der Anmeldeinformationsverwaltung selbst.
