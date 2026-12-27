# Pellucid: Entwurf

*English: This document explains why Pellucid is built the way it is, how its parts fit together, and which risks remain when the AI assistant works on a page. It is written in German; the [README](../README.md) has the short version in English.*

Stand: Version 0.1.0, Dezember 2026.

## Wozu
Ein schlanker Open-Source-Browser für Windows. Er soll schnell starten, ohne Erklärung bedienbar sein und wahlweise gar keine KI haben oder eine, deren Anbieter man selbst wählt.

## Was vermieden werden soll
- langsamer Start; Maßstab sind die großen Browser auf demselben PC
- Adressleiste oder Tabs links, Tabs doppelt
- Adressleiste ohne Vorschläge
- Fensterknöpfe, die erst beim Hochfahren der Maus erscheinen
- Links, die als kleines Fenster statt als Tab aufgehen
- eigener Arbeitsmodus, unübersichtliche Einstellungen

## Was ihn ausmacht
Startseite mit ausgeschnittenem Namen vor einem Pixel-Hintergrund, Zähler für blockierte Werbung und Tracker, Suchmaschine poppt beim Klick in die Leiste auf. Alles in eigener Gestaltung.

## Verworfene Wege
- **Einen bestehenden Browser wie Zephium umbauen:** viele Funktionen sofort, aber über 260.000 Zeilen, zu viel für ein kleines Projekt. Einzelne Teile stammen von [dort](https://github.com/zephium-browser/Zephium) und sind im Code und in `assets/lists/NOTICE` genannt.
- **Tauri oder wry:** weniger eigener Fenstercode, aber mehr Startzeit und kein direkter Zugriff auf alle WebView2-Funktionen.
- **CEF oder Chromium-Fork:** volle Kontrolle beim Blocken, dafür über 100 MB und eigene Sicherheitsupdates.
- **Gewählt:** eigenes Win32-Fenster und WebView2 direkt über `webview2-com`. Die Engine hält Windows aktuell.

## Aufbau
| Crate | Aufgabe |
|---|---|
| `crates/app` (`pellucid.exe`) | Fenster, Tabs, WebView2, Overlay, IPC |
| `crates/app/src/update` | Updates, Einrichten und Entfernen, siehe `docs/update.md` |
| `crates/store` | SQLite: Verlauf, Lesezeichen, Einstellungen, Sitzung, Vorschläge, Import |
| `crates/shield` | Ad-Block auf Braves `adblock`, Listen, Kosmetik, Aktualisierung |
| `crates/pdf` | PDF-Prozess mit PDFium, siehe `docs/pdf.md` |
| `crates/ai` | Anbieter, Gespräch, Agent, Freigaben. Kennt kein WebView2, nur den Trait `PageHost` |
| `ui/` | HTML, CSS, JS ohne Framework und ohne Build-Schritt, in die exe eingebettet |

**WebViews:** genau eine für die Oberfläche (Tabs, Leiste, Startseite, Einstellungen, Setup, KI-Spalte), eine für schwebende Flächen (Vorschläge, Menüs) in einem eigenen Popup-Fenster mit Acrylglas, dazu eine je geladener Webseite. Startseite und Einstellungen brauchen keine eigene WebView. Ruhende Tabs werden angehalten, wiederhergestellte erst beim Anklicken geladen.

**IPC:** Nur Oberfläche und Overlay dürfen Befehle schicken. Webseiten haben keinen Kanal zur App.

## Name
Der Name steht nur in `crates/app/src/brand.rs`; die Oberfläche bekommt ihn beim Start.

## KI
Zwei Varianten im Setup, jederzeit in den Einstellungen umschaltbar. In **Lite** wird das KI-Modul nie geladen, kein Knopf gezeigt, keine Anfrage gesendet und kein CLI-Prozess gestartet.

Funktionen: Fragen zur Seite, Fragen über mehrere Tabs (`@Tab`), Zusammenfassung mit Sprung zur Textstelle, Schreibhilfe und Erklärung für markierten Text, eigene Kurzbefehle (`/name`), Agent, der sichtbar im Tab arbeitet.

Anbieter: Anthropic, OpenAI, OpenRouter, jeder OpenAI-kompatible Dienst, Ollama und LM Studio, Claude Code, ChatGPT-Abo. Schlüssel liegen in der Windows-Anmeldeinformationsverwaltung.
- Claude Code: das unveränderte, vom Nutzer selbst angemeldete Programm. Keine eigene Anmeldung, keine Tokens lesen, kein Claude-Logo. Hinweis im Setup, dass der API-Schlüssel der eindeutig freigegebene Weg ist.
- ChatGPT und Codex: „Sign in with ChatGPT“ in einem Tab. Das ist der einzige Weg, den OpenAI für neue quelloffene Programme vorsieht.

**Schutz vor versteckten Befehlen.** Die Regeln stehen in Rust, nicht im Prompt:
1. Seiteninhalt kommt nur als gekennzeichnete Daten ins Gespräch, mit zufälliger Grenze je Aufruf.
2. Der Agent arbeitet nur im zugewiesenen Tab und nur auf freigegebenen Websites. Jede neue Website fragt nach.
3. Frei sind nur Lesen, Scrollen und Links innerhalb der freigegebenen Website. Jeder andere Klick, jedes Absenden und jede Eingabe, die ein Formular abschickt, braucht eine Freigabe, die Element, Website und Text wörtlich zeigt.
4. **Was der Nutzer nicht bestätigt hat, schickt nichts ab.** Löst eine Handlung der KI etwas anderes aus, als die Frage zeigte, hält Pellucid die Anfrage an, bevor sie den PC verlässt, und fragt mit Ziel, Art und Inhalt. Der Name des Knopfs spielt dafür keine Rolle.
5. In Postfach, Bank, Kasse und Kontoeinstellungen liest der Agent nur, außer der Auftrag nennt die Website oder die Sache.
6. Passwort- und Zahlungsfelder füllt der Agent nie aus. Lokale Adressen sind gesperrt, auch hinter einem Namen, der dorthin zeigt, außer der Nutzer nennt sie selbst.
7. Fenster, die eine Handlung öffnet, stehen unter denselben Regeln. Vollbild der Seite endet, solange der Agent arbeitet, damit Frage und Stopp sichtbar bleiben.
8. Stopp wirkt sofort und verwirft, was gerade angehalten ist.

*Wie das Anhalten geht:* `WebResourceRequested` mit Deferral (`ai_bridge/hold.rs`), nur während die KI in einem Tab arbeitet, nur für Dokumente, fetch, XHR, Beacons und Sonstiges, auch aus fremden Rahmen. Was etwas ändern kann, entscheidet `crates/ai/src/effect.rs`: GET, HEAD und OPTIONS sind frei, dazu POST für Suche, Statistik und GraphQL-Abfragen, erkannt an Adresse und Inhalt. Was eine Seite vor der Handlung schon von selbst schickt, etwa ein Lebenszeichen, fragt nicht. Zugesehen wird bis 5 Sekunden nach der Handlung, auch wenn die KI inzwischen scrollt oder die Seite verlässt. Bevor sie in einen anderen Tab wechselt, wartet sie diese Zeit ab. Beacons lassen sich nicht nachträglich erlauben und werden ohne Frage verworfen. Bei einem Formular bleibt es bei zwei Fragen: ausfüllen und absenden. Gemessen mit 400 kurzen Anfragen an einen Server auf demselben PC: 4,3 bis 9,3 ms je Anfrage mit und ohne Anhalten, der Unterschied liegt in der Streuung.

*Was bleibt:*
- Eine Website, die beim bloßen Aufruf einer Adresse (GET) etwas ändert. Davor schützen nur die Freigabe des Klicks und die Wortlisten.
- WebSocket, und Anfragen aus einem fremden Rahmen in einem fremden Rahmen. Beides zeigt WebView2 nicht.
- Was die Seite später als 5 Sekunden nach der Handlung oder erst nach dem Ende des Auftrags abschickt. Nach Stopp gilt das sofort: Der Tab gehört wieder dem Nutzer, ein verzögertes Speichern geht dann ohne Frage hinaus.
- Hat der Nutzer das Absenden oder einen Knopf mit eindeutigem Namen wie „Jetzt kaufen“ bestätigt, gilt das für alles, was dieser Klick auslöst.
- Eine Website, die ihre Adressen als Suche oder Statistik tarnt. Der Schutz gilt ehrlichen Websites, auf denen fremder Text steht. Eine bösartige kann ohnehin selbst senden, was sie weiß.
- Ein Name, der zwischen Prüfung und Aufruf auf eine lokale Adresse umgestellt wird (DNS-Rebinding).
- Heikle Seiten erkennt eine Liste von Namen und Pfaden. Unbekannte Banken und Postfächer unter anderem Namen fallen durch, dort gelten die übrigen Regeln.
- Inhalte in Rahmen sieht und bedient der Agent nicht.
- Klickt er auf etwas ohne sprechenden Namen und schickt das dann etwas ab, fragt Pellucid zweimal.

*Nachprüfen:* `python tools/angriffe/server.py` stellt zwei kleine Websites mit Fallen bereit, `/protokoll` zeigt, was wirklich ankam.

## Aussehen: Farbe der Seite
Farbloses Glas, das einen Hauch der Farbe der offenen Website annimmt. Hell und dunkel nach Windows. Ein mutiges Element: die Startseite. Alles andere bleibt ruhig.
- Tabs oben, darunter Zurück, Vor, Neu laden, Adressleiste, Schild, Menü. Fensterknöpfe immer sichtbar.
- Schrift: Segoe UI Variable für die Oberfläche, weil sie auf Windows schon da ist und nichts lädt. Der Name auf der Startseite ist gezeichnet.
- Bewegung unter 300 ms, unterbrechbar, aus bei reduzierter Bewegung.

## Grenzen
YouTube-Werbung wird blockiert, soweit die Listen es hergeben, ohne Garantie. Kein Sync, kein Sprachmodus, keine mobile Version.

## Lizenz
Der eigene Code steht unter MPL-2.0. Filterlisten behalten ihre Lizenz (EasyList wahlweise GPL-3.0 oder CC BY-SA 3.0, uBlock GPL-3.0) und liegen als unveränderte Daten bei. Die fertige `pellucid.exe` enthält beides und wird deshalb unter GPL-3.0 weitergegeben; die MPL-2.0 erlaubt das ausdrücklich (Abschnitt 3.3), der Quelltext liegt offen.
