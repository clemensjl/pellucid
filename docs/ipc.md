# Vertrag zwischen Oberfläche und App

*English: The contract between the interface (`ui/`) and the Rust side: every command, event and data shape. Written in German; the names of commands and fields are the ones used in the code.*

`call(cmd, args)` → Promise, `on(event, f)`. Beides in `ui/ipc.js`. Maße immer in CSS-Pixeln.
Namen hier sind verbindlich. Fehlt etwas, wird es hier ergänzt, nichts wird umbenannt.

Scheitert ein Befehl, trägt der `Error` in `message` einen fertigen Satz. Rust schickt dafür `err.<kennung>`, Angaben dazu je in einer eigenen Zeile; `ui/ipc.js` macht mit `ui/error-words.js` den Satz in der Sprache der Oberfläche daraus, auch bei `error.message` in Ereignissen. `name` und `detail` bei `ai.providers` sind roh, dafür gibt es `inWords()`. Eine neue Kennung braucht Deutsch und Englisch, ein Test prüft das. Erweiterungen, Übernahme und Update haben eigene kurze Kennungen.

## Tab-Objekt
`{id, url, title, favicon, color, loading, pinned, audible, muted, back, forward, secure, safety, blocked, asleep}`

`safety`: `secure`, `mixed` (Teile unverschlüsselt), `open` (HTTP), `warning` (Warnung vor falschem Zertifikat), `accepted` (falsches Zertifikat, trotzdem geöffnet) oder leer: unbekannt, eigene Seite, dieser PC, oder die Seite zu `url` ist noch nicht da. `url` und `safety` gehören immer zusammen: Kommt keine neue Seite (Abbruch, Download, leere Antwort), meldet `tab` wieder die offene. `accepted` gilt, bis Pellucid endet, WebView2 nimmt es vorher nicht verlässlich zurück. `secure` heißt `safety == "secure"`. Ein Schloss gibt es nur dafür
`group`: Kennung der Tab-Gruppe oder 0. `favicon`: eigene Kopie des Symbols, `/icon/<kennung>.<art>`, oder leer. Die Oberfläche lädt nie etwas von einer Website, ihre CSP lässt es auch nicht zu. `color`: Farbe der Website als `#rrggbb` oder `""`. `asleep`: nicht geladen oder angehalten. In Rust vor jedem Zugriff auf die Seite eines Hintergrund-Tabs `b.wake(id)` rufen, ein angehaltener Tab antwortet nicht. Interne Seiten: `pellucid:start`, `pellucid:settings`, `pellucid:history`, `pellucid:bookmarks`, `pellucid:downloads`, `pellucid:extensions`. Sie werden in `<main>` von `index.html` gezeichnet.

## Befehle
| Befehl | Argumente | Antwort |
|---|---|---|
| `app.boot` | | `{brand, version, language, settings, tabs, active, groups, aside, split, closed, win, extensions, blocked_total, private}`, `extensions` wie bei `ext.list`. `private`: Das ist ein privates Fenster |
| `app.painted` | | erstes Bild ist da, genau einmal melden |
| `app.open_file` | | „Datei öffnen“ von Windows. Dateien, die jemand auf die Oberfläche zieht, kommen als `app.dropped` samt den Dateien (`postMessageWithAdditionalObjects`), den Pfad liest nur Rust |
| `app.quit` | | |
| `app.private` | | öffnet ein privates Fenster, siehe „Privates Fenster“ |
| `app.focus` | `to: "page"/"bar"` | Tastaturfokus an die Webseite oder die Leisten geben |
| `tab.new` | `url?, background?` | id |
| `tab.select/close/duplicate` | `id` | |
| `tab.reopen` | `group?, closed?` | zuletzt Geschlossenes, einen Tab oder eine ganze Gruppe. Mit `group` genau diese geschlossene Gruppe, mit `closed` genau diesen Eintrag aus `tab.closed` |
| `tab.closed` | | die 25 zuletzt geschlossenen Tabs und Gruppen, Neueste zuerst: `[{id, time, url, title, favicon, count, whole, name, color}]`. `whole`: eine ganze Gruppe, `name` und `color` gehören ihr. Gilt, bis das Fenster zu ist. `history.clear` und `data.clear` mit `history` nehmen heraus, was im Zeitraum zuging |
| `tab.focus` | | gibt die Tastatur an die Webseite zurück |
| `tab.move` | `id, index, group?` | `index` zählt ohne den Tab selbst. Ohne `group` gehört er zur Gruppe, wenn er zwischen zwei ihrer Tabs landet |
| `split.open` | `tab, beside, side?` | stellt `tab` neben `beside`, `side`: "left" oder "right" (Vorgabe), und macht ihn aktiv. Gehört einer schon zu einem Paar, löst sich dieses |
| `split.close/swap` | `tab?` | Teilung aufheben, Seiten tauschen. Ohne `tab` das Paar des aktiven Tabs |
| `split.share` | `share` | Anteil der linken Seite, 0.05 bis 0.95. Jede Seite bleibt mindestens 320 CSS-Pixel breit |
| `split.focus` | `tab` | macht die andere sichtbare Seite aktiv, ohne die Tastatur zu holen (Klick in eine interne Seite) |
| `split.preview` | `beside, side?` | beim Ziehen eines Tabs an den Rand: zeigt `beside` auf einer Hälfte und lässt `side` frei. Ohne `side` steht `beside` wieder allein |
| `group.new` | `tabs:[id], name?, color?` | id. Farben: blue, teal, green, amber, red, pink, violet, gray (`--group-…` in `tokens.css`) |
| `group.add` | `id, tabs` | hängt Tabs hinten an |
| `group.set` | `id, name?, color?, collapsed?` | Steht der aktive Tab in einer Gruppe, die zugeht, kommt der zuletzt benutzte sichtbare nach vorn |
| `group.move` | `id, index` | `index` zählt ohne die Tabs der Gruppe |
| `group.ungroup/close` | `id` | `close` macht `tab.reopen` rückgängig |
| `group.aside/back` | `id, at?` | weglegen und zurückholen. `at`: Stelle des Tabs, der danach vorn ist, sonst der erste. Weggelegt bleiben nur Adresse, Titel und Symbol der Tabs |
| `group.forget/keep` | `id` | weggelegte Gruppe löschen, die letzte Löschung zurücknehmen |
| `tab.pin`, `tab.mute` | `id, on` | |
| `nav.go` | `text, id?` | Adresse oder Suche |
| `nav.back/forward/reload/hard/stop` | `id?`, bei reload `auto?` | Müsste reload oder hard ein Formular noch einmal senden, fragt Rust vorher. Mit `auto: true` (niemand hat es verlangt) passiert dann nichts |
| `win.min/max/close/fullscreen/resize_top` | `corner?` | `resize_top` zieht am oberen Rand, mit `corner` an der rechten oberen Ecke |
| `win.menu` | | eigenes Menü der Titelleiste an der Maus. Alt+Leertaste und die Taskleiste öffnen weiter das Fenstermenü von Windows |
| `layout.find` | `tab, top, right, w, h, round` | spart in dieser Webseite oben rechts Platz für das Suchfeld aus, das die Oberfläche darunter zeichnet. `top` und `right` von der Ecke der Seite aus, `round` der Eckenradius. Ohne `w` schließt sich die Seite wieder |
| `layout.set` | `top?, left?, right?, over?, max?` | Höhe der Leisten, Breite der optionalen Tab-Seitenleiste (`tab_sidebar`, standardmäßig aus) und Breite der KI-Spalte. In einem schmalen Fenster ist `right` 0 und `over` ihre Breite: Sie liegt dann über der Seite. `max` `{right, top, w, h}`: Lage des Maximieren-Knopfs von der rechten oberen Ecke aus, `null` ohne Knöpfe |
| `overlay.show` | `kind, x, y, w, h, data, nr, focus, back, origin, ui` | Popup über der Webseite, `kind` wählt den Inhalt in `overlay.js`. Lädt nur den Inhalt, sichtbar wird es mit `overlay.place`. `nr`: laufende Nummer gegen veraltete Antworten. `focus`: Popup bekommt die Tastatur (Menüs ja, Vorschläge nein). `back` "page"/"bar": wohin der Fokus beim Schließen geht. Die Oberfläche ruft das über `ui/bar/float.js` auf |
| `overlay.place` | `x, y, w, h, nr` | Lage setzen und zeigen; mit veralteter `nr` ohne Wirkung |
| `overlay.warm`, `overlay.warmed` | `kind, w, h, data, ui` | Fläche einmal verhüllt zeichnen, damit das erste Öffnen nicht ruckelt. `overlay.warmed` meldet das Overlay danach selbst |
| `overlay.hide`, `overlay.post` (beliebig) | | an das Overlay |
| `overlay.pick` (beliebig) | `nr` | vom Overlay an die Oberfläche. Gehört `nr` dem Rechtsklickmenü (`menu-7`), bleibt es in Rust (`page/menu.rs`) |
| `overlay.seen` | | das Rechtsklickmenü ist gezeichnet, nur mit `--timing` |
| `suggest.query` | `text` | `[{kind, title, url, fill}]`, `kind`: history, bookmark, site, search |
| `suggest.search` | `text` | Live-Vorschläge der Suchmaschine, gleiche Form, `kind: "search"` |
| `palette.items` | `items: [{id, title, words, command}], names` | Befehle und Einstellungen der Schnellsuche in der Sprache der Oberfläche, dazu die Namen der internen Seiten. Kommt bei jedem Öffnen |
| `palette.open` | | öffnet die Schnellsuche, auch aus dem Hauptmenü |
| `palette.tabs` | | öffnet die Schnellsuche als Liste aller offenen Tabs (`only: "tabs"` in den Daten), in der Reihenfolge der Leiste |
| `palette.query` | `nr, seq, text, only?` | Antwort über das Ereignis `palette.rows` |
| `palette.run` | `reopen?, name?, row?, cmd?, args?` | schließt die Schnellsuche und führt danach aus: `reopen` öffnet den geschlossenen Tab mit dieser Adresse (ging er mit seiner Gruppe zu, kommt sie ganz zurück), `name` ist ein Kürzel aus der Liste in `palette.rs`, `row` springt in den Einstellungen zur Zeile mit dieser Überschrift, `cmd` und `args` sind ein Befehl aus dieser Tabelle |
| `palette.seen` | | nur mit `--timing`: das Feld ist gezeichnet |
| `pdf.do` | `what`: save, highlight, note, draw, sign, side | drückt den Knopf der PDF-Anzeige im vorderen Tab |
| `settings.set` | `key, value` | alle Einstellungen |
| `settings.reset` | | setzt im normalen Fenster die Voreinstellungen zurück, behält `setup_done`, `variant` und `ai`. Antwort wie `settings.set` |
| `appinfo.diagnostics` | | `{version,webview,arch,safe,interrupted}`. Kein automatischer Versand |
| `performance.status` | | `{target,awake,auto,tabs:[{id,title,host,state,canSleep,pid,bytes,shared}]}`. Privater Arbeitssatz des Haupt-Renderers. PID und Bytes können fehlen, dieselbe PID nur einmal zählen |
| `performance.sleep` | `id` | `true`, wenn der Hintergrundtab angehalten wurde |
| `history.list` | `query?, offset?, limit?` | `[{id, url, title, time}]`, `time` in ms |
| `history.top` | `limit?` | meistbesuchte Websites: `[{url, title, favicon?}]`, höchstens eine je Host, nur mit mindestens zwei Besuchen. |
| `history.delete` | `id` oder `url` | der gelöschte Eintrag `{url, title, visits, time}`, `null` wenn es ihn nicht gab |
| `history.restore` | Antwort von `history.delete` | `{id}`, die Nummer ist neu |
| `history.clear` | `since` (ms, 0 = alles) | |
| `bookmark.list` | | `[{id, url, title, folder, added}]` |
| `bookmark.set` | `url, title, folder?, added?, on` | `{on}`. `added` (ms) legt ein gelöschtes wieder an seinen alten Platz |
| `bookmark.has` | `url` | bool |
| `import.sources` | | `[{id, name, icon, default, what:["bookmarks","history"], profiles:[{id, name, main, search}]}]`. `icon` ist eine `data:`-PNG oder leer, `what` leer = nur über Datei |
| `import.run` | `id, profiles:[id], what:["bookmarks","history","search"]` | `{bookmarks, history, new_bookmarks, new_history, capped, search, missing:[{what, why}]}`. Meldet unterwegs `import.progress {id, share, bookmarks, history}`. Erkannte Suchmaschine wird übernommen |
| `import.file` | `title, kind` | wie `import.run`, nur Lesezeichen; öffnet die Windows-Dateiauswahl. Abbruch = Fehler `cancelled` |
| `import.cancel` | | bricht den laufenden Lauf ab |
| `data.clear` | `what: ["cookies","cache","history","passwords","permissions"], since?` | löscht, was seit `since` (ms seit 1970) dazukam, ohne `since` alles. Cookies, Websitedaten und Cache halten sich nachgemessen daran (WebView2 159). `passwords`: Passwörter und Formulardaten, den Zeitraum hält laut Doku die Laufzeit ein. `permissions`: gemerkte Antworten auf Anfragen, ohne Zeitangabe, darum mit `since` der Fehler `err.no_date`. `history` leert auch die Downloadliste, die Dateien und laufende Downloads bleiben, und räumt alle Symbole weg, die kein Tab mehr zeigt |
| `shield.info` | `id?` | `{on, host, blocked, total, ready, updated}` |
| `shield.site` | `host, on` | lädt den Tab neu |
| `shield.update` | | `{changed}` |
| `page.find` | `text, next?: 1/-1` | `{current, total}`; leerer Text beendet. `next` ohne neuen Text springt weiter |
| `page.zoom` | `delta?: 1/-1/0` | `{percent}`; ohne `delta` nur lesen. Zoom gilt je Website und bleibt gespeichert |
| `page.print`, `page.devtools`, `page.view_source` | | |
| `page.is_pdf` | `id?` | zeigt der Tab die PDF-Anzeige? Dort sucht man im Adressfeld, sonst in einem Feld über der Seite |
| `page.save_as` | | „Speichern unter“ von WebView2, im PDF das der Anzeige |
| `page.tasks` | | Aufgabenübersicht von WebView2, ein eigenes Fenster |
| `permission.list` | `id?` | was sich die Website im Tab gemerkt hat: `[{what, kind, allow}]`, `what` wie im Ereignis `permission`, `kind` Nummer für `permission.forget` |
| `permission.forget` | `id?, kind` | nimmt eine gemerkte Antwort zurück, die Website fragt dann wieder |
| `download.list/open/folder/cancel/pause/resume/remove` | `id?` | `[{id, name, url, received, total, state}]`, `state`: running, paused, done, failed. Jeder Befehl außer open/folder gibt die neue Liste zurück. `download.folder` ohne `id` öffnet den eingestellten Ordner. Dazu `instead` (Ordner, falls die Datei nur ersatzweise dort liegt, sonst leer), `time` (Beginn in ms) und `unknown`: SmartScreen kennt die Datei nicht und wartet auf eine Antwort. `resume` bei failed lädt neu, der neue Download übernimmt die `id`; bis er läuft, bleibt der alte Eintrag |
| `download.restore` | `id` | nimmt das letzte `download.remove` zurück, gibt die Liste zurück |
| `download.dir` | | der eingestellte Ordner |
| `download.away` | | prüft, ob sich dort speichern lässt (bei einem toten Netzlaufwerk rund 20 s). `null`: ja, sonst der Ordner, in den so lange gespeichert wird |
| `download.choose` | | Ordnerwahl von Windows. Antwort wie `settings.set`, `null` bei Abbruch, Fehler `err.dl_place`, wenn sich dort nichts speichern lässt |
| `download.review` | | zeigt die Rückfrage zu einer `unknown`-Datei erneut (geht beim ersten Mal von selbst auf) |
| `ext.list` | | `{list, news, later, plain}`. `later`: Die Erweiterungen stehen in der Liste, laufen aber erst ab dem nächsten Start. `plain`: Der Knopf im Chrome Web Store ließ sich nicht abfangen, die Leiste zeigt ihren eigenen. Eintrag: `{id, name, description, version, source: "chrome"/"edge"/"folder", origin, on, pinned, action, options, icon, rights, waiting}`. `action`: hat einen Knopf. `rights`: `{all, sites, files, can, technical}` (`sites` mit `*.` davor meint auch Unterdomains, `files` Dateien auf dem PC), den Text dazu macht `ui/extensions-words.js`. `waiting`: neue Fassung, die mehr dürfen will: `{version, more}` oder `null`. `news`: `{kind: "added"/"updated"/"failed"/"later", anew?, id, name}` oder `null` |
| `ext.seen` | | `news` ist erzählt |
| `ext.look` | `url` einer Store-Seite | lädt und prüft, installiert nichts. Eintrag, dazu `installed` (Version oder `null`) und `later`: Sie startet erst beim nächsten Öffnen, damit offene Seiten bleiben |
| `ext.folder` | | fragt nach einem Ordner, dann wie `ext.look`. `null` bei Abbruch |
| `ext.install`, `ext.forget` | `id` / | Ja oder Nein zum zuletzt Geprüften. Ob es geklappt hat, steht danach in `news` |
| `ext.start` | | startet wartende Erweiterungen sofort, alle Tabs laden neu. Fehler `downloads`, solange einer läuft |
| `ext.on`, `ext.pin` | `id, on` | |
| `ext.remove`, `ext.options`, `ext.reload` | `id` | `reload` nur bei `source: "folder"` |
| `ext.click` | `id, x, y` | Popup auf oder zu, `x, y` ist die Ecke unten rechts am Knopf |
| `ext.check` | | Anzahl neuer Fassungen |
| `ext.accept`, `ext.decline` | `id` | Antwort auf `waiting` |
| `permission.answer` | `request, allow, remember` | |
| `mini.open` | `id?` | öffnet das Video des Tabs im Mini-Player, auch ein angehaltenes. Ohne Video kommt `mini.none` |
| `mini.back` | | zurück zum Tab, das Video läuft dort weiter |
| `preload.address` | `url` | oberster Vorschlag, der schon fertig im Feld steht. Die App baut höchstens die Verbindung auf |
| `turbo.status` | | `{active, freed}`: läuft er gerade, und wie viele Bytes er zuletzt freigegeben hat |
| `reader.status` | | Liste `{tab, article, open}` |
| `reader.prepare` | | bereitet die Leseansicht vor, sobald die Maus auf dem Knopf ist |
| `reader.toggle` | | Leseansicht im vorderen Tab auf oder zu. Fehler, wenn sie aus ist, die Seite kein Artikel ist oder dort die KI arbeitet |
| `app.default_browser` | | öffnet die Windows-Einstellung |
| `app.is_default` | | bool |
| `update.status` | | `{phase, current, version, notes: {de, en}, progress, error, checked, portable, bad, back, url}`. `phase`: none, checking, loading (`progress` 0 bis 1), ready (geladen, ein Klick genügt), manual (nur über `url`), installing. `error`: leer, offline, missing (GitHub antwortet, aber nichts veröffentlicht), invalid (Unterschrift), damaged (Prüfsumme), folder (Programmordner), setup. `portable`: läuft nicht aus dem Programmordner. `bad`: neuere Version, die hier nicht gestartet ist, `back`: gerade eben zurückgedreht |
| `update.check` | | prüft und lädt sofort, Rest über das Ereignis `update` |
| `update.install` | | setzt eine geladene Version ein und startet neu, nur bei `ready`. Fragt vorher bei laufender KI, Übernahme aus einem anderen Browser und Downloads |
| `update.setup` | | richtet ein nicht eingerichtetes Pellucid ein und startet es von dort neu |

### Worked example: bookmarks (English)

Start with an empty profile. The [Rust handlers](../crates/store/src/lib.rs#L478-L512)
look up bookmarks by URL. [`set_bookmark`](../crates/store/src/lib.rs#L89-L105)
uses `on: true` to save or update a bookmark and `on: false` to remove it.
The returned `on` echoes the requested state.

```js
const url = 'https://example.org/';
await call('bookmark.has', { url }); // false
await call('bookmark.set', { url, title: 'Example Domain', folder: 'Reading', on: true });
// { on: true }
await call('bookmark.has', { url }); // true
await call('bookmark.list');
// [{ id: 1, url: 'https://example.org/', title: 'Example Domain', folder: 'Reading', added: 1700000000000 }]
await call('bookmark.set', { url, on: false }); // { on: false }
```

The ID and timestamp above are examples. The list is ordered by folder,
then by the time added (milliseconds since the Unix epoch), then by ID.

## Ereignisse
`tabs {tabs, active, groups, aside, split, closed}` (`closed`: wie viel sich wieder öffnen lässt), `split.share {left, share, dragging}` (Teiler bewegt sich), `tab {…}`, `win {maximized, fullscreen, page_fullscreen, dark}`, `win.max_button {over, down}`, `focus` (bool), `settings {…}`, `blocked {tab, count, total}`, `focus.address`, `focus.page`, `shortcut` ("find", "bookmark", "history", "downloads", "assistant", "settings", "beside", "group"), `overlay.ready`, `overlay.pick`, `overlay.closed {nr}`, `popup.blocked {tab, url}`, `download {…}`, `permission {request, tab, host, what}`, `permission.done {request, tab}`, `update` (wie die Antwort von `update.status`), `find {tab, current, total}`, `zoom {tab, percent}`, `page.failed {tab}`, `mini {tab, on, still?}` (Mini-Player offen, `still`: Standbild der Seite als JPEG in Base64, nur wenn ihr Platz sichtbar leer bleibt; `on: false` auch, wenn man diesen Tab verlässt und der Mini-Player offen bleibt), `mini.none {tab}`, `reader {tab, article, open}`, `theme`, `bookmarks` (ein privates Fenster hat eines gesetzt oder gelöscht), `import.progress {id, share, bookmarks, history}`.
`groups`: `[{id, name, color, collapsed}]`, `name` darf leer sein. `aside` (weggelegt): `[{id, name, color, time, count, title}]`, `title` ist der erste Tab. Die Tabs einer Gruppe stehen immer beisammen, Angeheftete gehören zu keiner. In Rust nach jeder Änderung an Reihenfolge oder Gruppe `groups::tidy` rufen.

`split`: `[{left, right, share}]`, Tabs, die nebeneinander offen sind. Sie stehen in der Leiste beisammen und in derselben Gruppe, außer einer ist angeheftet. `tab.move` bewegt beide. `active` ist immer genau ein Tab, der andere ist nur zu sehen. In Rust gilt darum: Ob eine Seite zu sehen ist, sagt `b.visible(id)` und nicht `b.active == id`, wo sie liegt, sagt `b.area_of(id)` und nicht `b.page_area()`. In der Oberfläche sagen das `visible()` und `seat(id)` aus `ui/bar/split.js`. Im gespeicherten Tab steht der Partner als `beside {tab, share}`, `tab` ist die Stelle in der Liste.
`ext` (wie `ext.list`), `ext.add {url}` (im Chrome Web Store auf „Hinzufügen“ geklickt: Frage zeigen), `ext.popup {id}` (`null`: zu). Fehler der `ext.`-Befehle sind Kennungen: format, identity, signature, path, size, disk, manifest, nomanifest, old, kind, net, missing, downloads.
`permission.what`: camera, microphone, location, notifications, clipboard, downloads (mehrere hintereinander), files, fonts, windows, midi, sensors, other. Kamera und Mikrofon zusammen kommen als zwei Fragen. `permission.done` heißt: Frage weg, egal ob beantwortet, Seite verlassen oder nach zwei Minuten abgelehnt.
`find` und `zoom` kommen auch, wenn F3 oder Strg+Mausrad der Auslöser war.
An das Overlay: `overlay.show {kind, data, …}`, `overlay.warm`, `overlay.hidden`, `overlay.post`, `palette.rows`.
`settings.row {title}`: Die Einstellungen sollen zur Zeile mit dieser Überschrift springen.

Fensterknöpfe zeichnet die Oberfläche. Über dem Maximieren-Knopf liegt ein unsichtbares Fenster (`caption.rs`), damit Windows dort seine Andock-Vorschau zeigt. `win.max_button` sagt, ob die Maus darüber steht und drückt, den Klick erledigt die App.

## Schnellsuche (`ui/overlay/palette.js`, `palette.rs`)
Rust öffnet sie selbst (`overlay.show` mit `kind: "palette"`), damit zwischen Taste und Bild kein Umweg liegt. `nr` ist hier ein Text (`palette-1`), damit er nie einer Fläche der Leiste gleicht.
`palette.rows {nr, seq, rows, address, done}`: `rows` `[{kind, id, at, title, note, url, marks, note_marks, group, group_marks, favicon?, done}]`, `kind`: tab, aside (Tab in einer weggelegten Gruppe, `id` ist die Gruppe, `at` seine Stelle darin), closed, bookmark, history, download, item. `marks` sind Bereiche `[von, bis]` in `title`, `note_marks` in `note`, `group_marks` im Namen der Gruppe, gezählt wie in JavaScript. `group`: `{name, color}` oder `null`. `address`: Die Eingabe ist selbst eine Adresse. Mit `done: false` folgt eine zweite Antwort, sobald der Verlauf gelesen ist. Antworten mit alter `seq` verfallen. Die Websuche am Ende setzt die Oberfläche.
Einstellungen, die `set.<name>` und `set.<name>_text` haben und in `settings.js` über `row` gezeichnet werden, findet die Schnellsuche von selbst.
Strg+K bekommt zuerst die Webseite. Ruft sie `preventDefault`, gehört ihr die Taste, sonst öffnet sich die Schnellsuche. Ein zweites Strg+K innerhalb einer Sekunde und Strg+Umschalt+K öffnen sie immer. Wartet der Tab noch auf den Server oder zeigt er eine Fehlerseite, kann WebView2 die Seite nicht fragen, dann öffnet sie sich gleich.

## Einstellungen
Ab 0.1.1 steuert `ui_zoom` die Oberfläche (100, 110, 125, 150, 175 oder 200 Prozent). `reduce_motion` und `opaque` sind boolesch. `awake_limit` von 1 bis 100 setzt ein Ziel für wache Seiten, 0 wählt automatisch. `sleep_exceptions` enthält bis zu 256 genaue Hostnamen mit optionalem Port. Der native Kurzbefehl `performance` öffnet mit Umschalt+Esc den Taskmanager.

`setup_done` bool, `variant` "lite"/"ai", `language` "auto"/"de"/"en", `theme` "auto"/"light"/"dark", `search` google/duckduckgo/bing/brave/ecosia/startpage, `search_suggest` bool, `restore` bool, `tint` bool, `shield` bool, `bookmark_bar` bool, `mini_player` bool, `auto_update` bool, `preload` bool (Vorgabe an), `save_passwords` bool (Vorgabe an, auch für Formulardaten; im privaten Fenster immer aus), `turbo` bool, `reader` bool (beide aus), `download_dir` Ordner oder "" (Downloads-Ordner von Windows), `download_ask` bool (aus): vor jedem Download Ort und Namen wählen, `reader_look` `{size 14–32, width 45–90, theme light/sepia/dark, voice, rate 0.5–2}`, `sleep_minutes` 0/15/30/60, `ai` Objekt `{provider, model, base_url, commands:[{name, prompt}], selection_bar}`. Befehlsnamen ohne Leerzeichen.

## Privates Fenster (`private.rs`)
Ein eigener Prozess derselben exe: `pellucid.exe --data-dir <Datenordner> --private <Nummer des Fensters, das es öffnet>`. Pellucid kennt je Prozess ein Fenster, einen Speicher und eine Laufzeit, darum ist das die kleinste Trennung, die nichts übersieht.
Webseiten laufen mit `IsInPrivateModeEnabled`. Einstellungen und Lesezeichen liest es einmal beim Start und hält sie im Arbeitsspeicher. Was die Laufzeit auf die Platte legt, steht in `<Datenordner>/private/<Kennung>/` und wird beim Schließen gelöscht, nach einem Absturz vom normalen Fenster oder beim nächsten Start. Die Datei `<Kennung>.lock` daneben ist offen, solange das Fenster lebt.
`bookmark.set` schreibt zusätzlich in die Datenbank des Datenordners. `ai.*`, `ext.*`, `update.*`, `import.*` und `settings.set` für `variant`, `ai`, `auto_update` antworten mit dem Fehler `err.private`.

## Mini-Player (`ui/mini/`, eigene durchsichtige Fläche über dem Video)
Schickt ohne `id`, Antworten bekommt sie keine. `mini.ready`, `mini.do {what: play/pause/seek/mute/volume, value}`, `mini.hover {on}` (dann vier Meldungen je Sekunde statt einer), `mini.back`, `mini.close` (hält an, für diese Adresse geht er nicht mehr von selbst auf), `mini.focus` (holt die Tastatur), `mini.grab {edge, x, y}`, `mini.at {x, y}`, `mini.drop`, `mini.zoom {by}`. `edge` leer heißt verschieben, sonst n, e, s, w, nw, ne, sw, se.
Bekommt `mini.look {language, system, site}`, `mini.state {t, from, to, live, buffered, rate, paused, ended, waiting, muted, volume, …}` (Sekunden), `mini.focus` (bool), `mini.leave`, `mini.hidden`.
Lage und Größe je Bildschirm stehen in `mini.json` im Datenordner.

## Extras
Je Teil eine Einstellung. Ist sie aus, hängt nichts an den Tabs, läuft kein Zeitgeber und lädt kein Skript.
- **Vorausladen** (`preload.rs`): Der Link unter der Maus kommt aus der Statuszeile von WebView2. Gleiche Herkunft: `speculationrules` mit `prefetch`, höchstens zwei zugleich, 24 je Dokument, nur wenn die Richtlinie der Seite es zulässt. Andere Website: nur die Verbindung, über eine unsichtbare View, deren Aufruf die App selbst mit 204 beantwortet. Was als harmlos gilt, entscheidet `judge`. Aus bei getakteter Verbindung, Akkusparmodus, unter 1 GB freiem Speicher, laufendem Turbo und in Tabs der KI.
- **Turbo** (`turbo.rs`): `EVENT_SYSTEM_FOREGROUND` meldet das vordere Fenster. Als Spiel gilt ein Vollbildfenster ohne Titelleiste, das exklusiv über Direct3D läuft oder die Grafikkarte zu mindestens 25 % auslastet. `turbo.json` hält den letzten Wert.
- **Lesemodus** (`reader/`): Readability 0.6.0, eigene JavaScript-Welt `pellucid-lesen`, geschlossener Schattenbaum im Tab. Die Ansicht kennt keine Befehle; die App fragt mit `next()` nach Neuigkeiten.

## PDF-Anzeige (`ui/pdf/`, im Tab der Website unter `pellucid-pdf://view/`)
Ein eigener Kanal, kein `call`. Die Anzeige schickt `{cmd, …}`, mit `id` kommt `{id, ok}` oder `{id, err}` zurück. Hintergrund: `docs/pdf.md`.
- An den PDF-Prozess durchgereicht: `want {tiles}`, `text {page}`, `rects`, `hits`, `target`, `outline`, `find {text, nr}`, `turn {turn}`, `apply {op}`, `rebuild {ops}`, `plain`, `password {text}`, `ping` (antwortet, sobald alles davor erledigt ist).
- An Pellucid: `boot`, `restart {ops, turn}`, `steps {keep, add, kept, dirty, typing}` (Stand der Änderungen: die ersten `keep` Schritte bleiben, `add` kommt dazu, `kept` davon sind gespeichert), `save {edited}`, `raw {edited}`, `builtin {edited}`, `append`, `draft` (Entwurf vom letzten Mal? `null`, `{steps, time, missing: [{path, changed}]}` oder `{changed}`; mit `missing` enthält `steps` nur, was vor dem Anhängen kam), `no_draft` (verwerfen), `draft_later` (aufheben, bis das fehlende PDF wieder da ist), `signs`, `sign {list}`, `place {page, y, fit, zoom, turn, dark}`, `link {url, quiet}`, `leave {why}`, `stay` (doch nicht verlassen), `search`, `found`, `zoomed`, `retry` (Datei noch einmal suchen), `pick` (andere Datei öffnen), `dropped` (samt Dateien).
- An die Anzeige, `{ev, …}`: `boot {name, url, language, system, theme, place, steps, kept, total, only_here, local, lost}`, `open`, `sizes`, `tile {k, ok}`, `drop {k}`, `loading {have}`, `cut`, `password {again}`, `failed {why}`, `crashed`, `stale {stop}` (ein anderes Programm hat in die Datei geschrieben; `stop`: der Prozess startet damit nicht mehr), `woken`, `gone`, `found`, `find`, `zoom`, `jump`, `print`, `raw {url}`, `saved {name, moved | error | cancelled}` (`moved`: der Tab gehört jetzt dieser Datei), `file {file}`, `leave {why: close/go/quit/reload}`.

## KI (nur Variante `ai`, in Lite antwortet jeder Befehl mit einem Fehler)
Anbieter-Kennungen: `anthropic`, `openai`, `openrouter`, `compatible`, `ollama`, `lmstudio`, `claude_code`, `codex`.
| Befehl | Argumente | Antwort |
|---|---|---|
| `ai.providers` | | `[{id, name, needs: "key"/"login"/"none", state: "ready"/"no_key"/"missing"/"signed_out"/"offline", detail}]` |
| `ai.found` | | `[id]`: `claude_code`, wenn das Programm auf dem PC installiert und angemeldet ist, `codex`, wenn das für Codex gilt oder Pellucid schon mit ChatGPT angemeldet ist. Dauert bis zu 8 Sekunden |
| `ai.sign_in` / `ai.sign_in_cancel` / `ai.sign_out` | `provider` | Anmeldung mit ChatGPT (nur `codex`), öffnet einen Tab und schließt ihn am Ende wieder, der vorige Tab ist dann vorn. `ai.sign_in` antwortet erst zum Schluss: `{signed_in: true}`, nach einem Abbruch `{signed_in: false, closed}`, sonst ein Fehler. Abgebrochen wird durch einen zweiten Aufruf, `ai.sign_in_cancel` (ohne `provider`), `ai.sign_out`, den Wechsel zu Lite und das Schließen des Tabs (`closed: true`) |
| `ai.models` | `provider, base_url?, key?, plain?` | `[{id, name}]`. Mit `base_url` eine Probe: `key` und Adresse werden benutzt, aber nicht gespeichert, ohne `key` gilt der gespeicherte |
| `ai.key` | `provider, key, base_url?, plain?` | leerer Schlüssel löscht. Der Schlüssel kommt nie zurück. Der von `compatible` gilt nur für `base_url`, ohne Angabe für die Adresse aus den Einstellungen |
| `ai.test` | `provider, model, base_url?, key?, plain?` | `{ok}` nach einer echten Mini-Anfrage. Probe wie bei `ai.models` |
| `ai.send` | `chat, text, tabs:[id], act: bool, selection?` | sofort `null`, Rest über Ereignisse. Eine laufende Anfrage desselben Gesprächs endet. `/name` wird durch den Kurzbefehl ersetzt. Mit `act` arbeitet die KI im aktiven der gewählten Tabs, die anderen darf sie nur lesen |
| `ai.stop` | `chat` | |
| `ai.answer` | `request, decision: "once"/"site"/"form"/"deny"` | |
| `ai.reset` | `chat` | |
| `ai.jump` | `tab, quote` | springt zur Textstelle und hebt sie hervor |
| `ai.write` | `tab, text` | ersetzt den markierten Text im Eingabefeld |

`plain: true` heißt: Der Nutzer hat bestätigt, dass der Schlüssel unverschlüsselt an eine http-Adresse außerhalb dieses PCs gehen darf. Ohne das antworten `ai.models`, `ai.test` und `ai.key` dort mit einem Fehler. `ai.key` merkt sich die Bestätigung zusammen mit dem Schlüssel und seiner Adresse.
`ai.providers`, `ai.found`, `ai.models` und `ai.test` enden beim Wechsel zu Lite sofort mit `err.stopped`.

Ereignisse: `ai.text {chat, text}` (Stück), `ai.step {chat, id, label, state: "running"/"done"/"failed"}`, `ai.ask {chat, request, kind: "site"/"action", host, action, element, text, note, site, form}`, `ai.done {chat, error?: {kind, message}}`, `ai.selection {tab, text, editable, x, y}`, `ai.acting {tab, on}`.
Zitate im Antworttext: `[[tab:ID|wörtliche Stelle]]`. Erfundene sind schon entfernt.
- `ai.ask`: `host` ist Host samt Port, bei unverschlüsselten Websites mit `http://` davor. `action` ist open, click, type, type_submit, select, download oder send. Bei `send` hält Pellucid eine Anfrage der Seite schon an: `element` ist der Auslöser, `text` nennt je Anfrage Art, Adresse und Inhalt, und `site: true` heißt hier „Gleiches in dieser Aufgabe immer“ (gleiche Art, Adresse und Felder), nicht „die ganze Website“. `text` ist der getippte Text, die gewählte Option oder die ganze Adresse, beim Absenden alles, was die KI eingetragen hat und was sonst im Formular steht (geheime Felder nie). `element`, `text` und `note` immer vollständig zeigen, nie abschneiden. `note` ist ein Warnhinweis oder leer. Bei `site: false` keinen Knopf "Für diese Website" zeigen, er wirkte nur wie "Einmal". `kind: "site"` mit "once" erlaubt, die eine Seite zu öffnen und zu lesen, mit "site" auch Links dort. `form: true` erlaubt den Knopf fürs ganze Formular ("form"): Tippen, Auswählen und Ankreuzen in genau diesem Formular, bis es abgeschickt ist oder die Seite wechselt. Folgenreiche Auswahl und das Absenden fragen weiter. Steht bei `kind: "site"` ein `note`, darf die KI dort schon arbeiten, kennt aber inzwischen auch Inhalte einer anderen Website. Alles gilt nur für diesen Auftrag. Nach 10 Minuten ohne Antwort gilt Nein.
- `ai.step`: Schweigt das Modell länger als 2,5 Sekunden, kommt der Schritt „Denkt nach“, beim ersten Zeichen `done`. Er kann mehrmals je Anfrage auftreten, jedes Mal mit eigener `id`.
- `ai.sign_in {tab}`: In diesem Tab läuft eine Anmeldung bei einem Anbieter, `null` heißt vorbei. Im Setup tritt die Einrichtung dafür zu einer Leiste zur Seite (`ui/setup/aside.js`).
- `ai.done` nach Stopp trägt `error.kind` "stopped".
- `ai.selection` mit leerem `text`: Markierung ist weg. Mit `ai.selection_bar: false` kommt das Ereignis nie. `x, y` in Pixeln der Oberfläche, Unterkante der Markierung oder Mauszeiger.
- `ai.acting`: In diesem Tab handelt die KI gerade, der Tab soll sichtbar markiert sein. Er darf dabei nicht schlafen gelegt werden.
- Antworttext ist nicht vertrauenswürdig: keine Bilder laden, Links nur mit sichtbarer Zieladresse.

Oberfläche des Assistenten:
- `ai.selection_bar` (bool, Vorgabe an, auch wenn der Wert fehlt): Leiste an markiertem Text.
- `ai.send.tabs`: genau die sichtbaren Marken, die offene Seite zuerst. Leer heißt: keine Seite lesen. `selection` ist fremder Text wie Seiteninhalt.
- `chat` vergibt die Oberfläche, je Gespräch neu. Die Leiste an markiertem Text nutzt eigene kurze Gespräche mit `act: false` und `tabs: []`.
- `ai.ask`: Unbekannte `action` wird als „Nicht näher benannt“ gezeigt. Steht bei `click` ein `text`, schickt der Klick ein Formular mit diesem Inhalt ab. „Für diese Website“ gibt es nur bei `kind: "site"` oder `action: "click"`, jeweils nur mit `site: true`. `send` hat dafür seinen eigenen Knopftext.
- `ai.done.error.kind`: `auth`, `limit`, `offline`, `missing`, `stopped`, sonst allgemeine Meldung mit `message`.
- `ai.jump` und `ai.write` antworten mit einem Fehler, wenn es die Stelle oder das Eingabefeld nicht mehr gibt.
- `overlay.pick {from: "bookmark", url, on}` ohne `nr`: Die Lesezeichen-Fläche hat selbst gespeichert.
- Leiste an markiertem Text: `ai.*`-Ereignisse kommen nur in der Oberfläche an. `selection_host.js` reicht sie weiter: `overlay.pick {from: "selection", nr, do, …}` und `overlay.post {to: "selection", id, type, …}`. `nr` ist hier ein Text (`sel1`), damit er nie einer Fläche der Leiste gleicht.
- Rechtsklickmenü: Rust öffnet es selbst mit `overlay.show {kind: "menu", nr: "menu-7", screen: [x, y], still, …}`. `screen` ist der Bildschirmpunkt, an dem es aufklappt, `still` lässt die Einblendung weg. Einträge wie in `ui/overlay/menu.js`, `id` ist die Stelle in der Liste, die Rust sich merkt. Eingabefelder des Overlays bekommen es über `overlay.field {nr, items, x, y}` in die eigene Fläche.
- `ai.menu {tab, do, text, x, y}` an die Oberfläche: im Rechtsklickmenü gewählt, `do` ist `explain`, `translate` oder `ask`. Nur in der KI-Variante.
- `error` an einem Tab: `{kind, code, post}`, wenn sich seine Seite nicht öffnen ließ, sonst `null`. `kind`: dns, offline, timeout, refused, reset, loop, http (mit `code`), file, form (Zurück oder Vor auf die Antwort eines Formulars, von der es keine Kopie mehr gibt), other. `post`: Es war ein abgeschicktes Formular, so eine Seite nie von selbst neu laden. Solange ist die View verborgen und `ui/pages/failed.js` zeichnet an ihrem Platz. Warnungen vor Zertifikaten zählen nicht dazu, die zeigt WebView2.
- `nav.go` mit `search: true`: `text` ist immer eine Suche, auch wenn er wie eine Adresse aussieht.
- Fragen der Seiten (`alert`, `confirm`, `prompt`, `beforeunload`, Anmeldung per HTTP) und die Rückfrage vor dem erneuten Senden eines Formulars (`what: "resend"`) öffnet Rust im Overlay (`kind: "dialog"`, `nr: "dialog-3"`). Antwort: `page.dialog_answer {request, ok, text?, user?, password?, quiet?}` direkt aus dem Overlay, damit Passwörter nie durch die Oberfläche gehen. `dialog {tab, who}` meldet eine offene Frage, `who: null` das Ende; `page.dialog_show {id}` holt sie nach vorn. Fragt das Popup einer Erweiterung, liegt die Frage über dem Popup und kommt ohne `dialog`-Ereignis aus.
- `overlay.hide {nr?}`: mit `nr` nur, wenn noch diese Fläche offen ist.
