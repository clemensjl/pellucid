# Vertrag zwischen Oberfläche und App

`call(cmd, args)` → Promise, `on(event, f)`. Beides in `ui/ipc.js`. Maße immer in CSS-Pixeln.
Namen hier sind verbindlich. Fehlt etwas, wird es ergänzt und im Abschlussbericht genannt, nichts wird umbenannt.

## Tab-Objekt
`{id, url, title, favicon, color, loading, pinned, audible, muted, back, forward, secure, blocked, asleep}`
`color`: Farbe der Website als `#rrggbb` oder `""`. `asleep`: nicht geladen oder angehalten. In Rust vor jedem Zugriff auf die Seite eines Hintergrund-Tabs `b.wake(id)` rufen, ein angehaltener Tab antwortet nicht. Interne Seiten: `pellucid:start`, `pellucid:settings`, `pellucid:history`, `pellucid:bookmarks`, `pellucid:downloads`. Sie werden in `<main>` von `index.html` gezeichnet.

## Befehle
| Befehl | Argumente | Antwort |
|---|---|---|
| `app.boot` | | `{brand, version, language, settings, tabs, active, win, blocked_total}` |
| `app.painted` | | erstes Bild ist da, genau einmal melden |
| `app.quit` | | |
| `tab.new` | `url?, background?` | id |
| `tab.select/close/duplicate` | `id` | |
| `tab.reopen` | | |
| `tab.move` | `id, index` | |
| `tab.pin`, `tab.mute` | `id, on` | |
| `nav.go` | `text, id?` | Adresse oder Suche |
| `nav.back/forward/reload/hard/stop` | `id?` | |
| `win.min/max/close/fullscreen/resize_top` | | |
| `layout.set` | `top?, right?` | Höhe der Leisten, Breite der KI-Spalte |
| `overlay.show` | `kind, x, y, w, h, data` | Popup über der Webseite, `kind` wählt den Inhalt in `overlay.js` |
| `overlay.place` | `x, y, w, h` | Lage ändern ohne neuen Inhalt |
| `overlay.hide`, `overlay.post` (beliebig) | | an das Overlay |
| `overlay.pick` (beliebig) | | vom Overlay an die Oberfläche |
| `suggest.query` | `text` | `[{kind, title, url, fill}]`, `kind`: history, bookmark, site, search |
| `settings.set` | `key, value` | alle Einstellungen |
| `history.list` | `query?, offset?, limit?` | `[{id, url, title, time}]`, `time` in ms |
| `history.delete` / `history.clear` | `id` / `since` (ms, 0 = alles) | |
| `bookmark.list` | | `[{id, url, title, folder}]` |
| `bookmark.set` | `url, title, folder?, on` | `{on}` |
| `bookmark.has` | `url` | bool |
| `import.sources` | | `[{id, name}]` gefundene Browser |
| `import.run` | `id` | `{bookmarks, history}` Anzahl |
| `data.clear` | `what: ["cookies","cache","history"]` | `history` leert auch die Downloadliste, die Dateien und laufende Downloads bleiben |
| `shield.info` | `id?` | `{on, host, blocked, total, ready, updated}` |
| `shield.site` | `host, on` | lädt den Tab neu |
| `shield.update` | | `{changed}` |
| `page.find` | `text, next?: 1/-1` | `{current, total}`; leerer Text beendet. `next` ohne neuen Text springt weiter |
| `page.zoom` | `delta?: 1/-1/0` | `{percent}`; ohne `delta` nur lesen. Zoom gilt je Website und bleibt gespeichert |
| `page.print`, `page.devtools`, `page.view_source` | | |
| `download.list/open/folder/cancel/pause/resume/remove` | `id?` | `[{id, name, url, received, total, state}]`, `state`: running, paused, done, failed. Jeder Befehl außer open/folder gibt die neue Liste zurück. Dazu `time` (Beginn in ms) und `unknown`: SmartScreen kennt die Datei nicht und wartet auf eine Antwort. `resume` bei failed lädt neu |
| `download.review` | | zeigt die Rückfrage zu einer `unknown`-Datei erneut (geht beim ersten Mal von selbst auf) |
| `permission.answer` | `request, allow, remember` | |
| `app.default_browser` | | öffnet die Windows-Einstellung |
| `app.is_default` | | bool |

## Ereignisse
`tabs {tabs, active}`, `tab {…}`, `win {maximized, fullscreen, page_fullscreen, dark, buttons:{w,h}}`, `focus` (bool), `settings {…}`, `blocked {tab, count, total}`, `focus.address`, `shortcut` ("find", "bookmark", "history", "downloads", "assistant", "settings"), `overlay.pick`, `popup.blocked {tab}`, `download {…}`, `permission {request, tab, host, what}`, `permission.done {request, tab}`, `find {tab, current, total}`, `zoom {tab, percent}`, `page.failed {tab}`, `theme`.
`permission.what`: camera, microphone, location, notifications, clipboard, downloads (mehrere hintereinander), files, fonts, windows, midi, sensors, other. Kamera und Mikrofon zusammen kommen als zwei Fragen. `permission.done` heißt: Frage weg, egal ob beantwortet, Seite verlassen oder nach zwei Minuten abgelehnt.
`find` und `zoom` kommen auch, wenn F3 oder Strg+Mausrad der Auslöser war.
An das Overlay: `overlay.show {kind, data, …}`, `overlay.hidden`, `overlay.post`.

`win.buttons`: Diese Ecke oben rechts gehört den echten Windows-Knöpfen. Die Oberfläche ist dort ausgestanzt und lässt sie frei.

## Einstellungen
`setup_done` bool, `variant` "lite"/"ai", `language` "auto"/"de"/"en", `theme` "auto"/"light"/"dark", `search` google/duckduckgo/bing/brave/ecosia/startpage, `search_suggest` bool, `restore` bool, `tint` bool, `shield` bool, `sleep_minutes` 0/15/30/60, `ai` Objekt `{provider, model, base_url, commands:[{name, prompt}]}`.

## KI (nur Variante `ai`, in Lite antwortet jeder Befehl mit einem Fehler)
Anbieter-Kennungen: `anthropic`, `openai`, `openrouter`, `compatible`, `ollama`, `lmstudio`, `claude_code`, `codex`.
| Befehl | Argumente | Antwort |
|---|---|---|
| `ai.providers` | | `[{id, name, needs: "key"/"login"/"none", state: "ready"/"no_key"/"missing"/"signed_out"/"offline", detail}]` |
| `ai.models` | `provider` | `[{id, name}]` |
| `ai.key` | `provider, key` | leerer Schlüssel löscht. Der Schlüssel kommt nie zurück |
| `ai.test` | `provider, model` | `{ok}` nach einer echten Mini-Anfrage |
| `ai.send` | `chat, text, tabs:[id], act: bool, selection?` | sofort `null`, Rest über Ereignisse |
| `ai.stop` | `chat` | |
| `ai.answer` | `request, decision: "once"/"site"/"deny"` | |
| `ai.reset` | `chat` | |
| `ai.jump` | `tab, quote` | springt zur Textstelle und hebt sie hervor |
| `ai.write` | `tab, text` | ersetzt den markierten Text im Eingabefeld |

Ereignisse: `ai.text {chat, text}` (Stück), `ai.step {chat, id, label, state: "running"/"done"/"failed"}`, `ai.ask {chat, request, kind: "site"/"action", host, action, element, text}`, `ai.done {chat, error?: {kind, message}}`, `ai.selection {tab, text, editable, x, y}`.
Zitate im Antworttext: `[[tab:ID|wörtliche Stelle]]`.
