# Erweiterungen

*English: How Pellucid adds Chrome extensions on top of WebView2: installing and updating them, what they may access, and what does not work. Written in German; the main limits are listed in the [README](../README.md).*

WebView2 führt Chrome-Erweiterungen aus, bringt aber weder Store noch Knöpfe, Popups oder Updates mit. Das steht in `crates/app/src/extensions/`. Alles hier ist an Laufzeit 159 geprüft.

## Entscheidungen
- **Eigenes Profil für die Oberfläche.** Oberfläche und Overlay laufen im Profil `ui`, Webseiten im Standardprofil. Erweiterungen gelten je Profil. Das eigene Profil gibt es nur, wenn die Laufzeit mit Erweiterungen läuft; beides hängt in `create_environment` an derselben Angabe. Eine Probe mit `<all_urls>`, `scripting`, `webRequest`, `webNavigation` und `debugger` sah die Oberfläche nicht und kam nicht hinein. Wer daran etwas ändert, wiederholt diese Probe: Die Oberfläche kann alles steuern.
- **Erst einschalten, wenn gebraucht.** Die Laufzeit startet mit Erweiterungen langsamer. Ohne installierte Erweiterung bleibt der Schalter aus. WebView2 nimmt ihn nur beim Start der Laufzeit an, und ein Neustart lädt alle Tabs neu. Die erste Erweiterung wartet darum auf den nächsten Start von Pellucid, außer es sind nur Store-Seiten geladen oder jemand wählt „Jetzt starten“. Jede weitere kommt ohne Neuladen dazu.
- **Ein Knopf im Store.** `store.js` fängt im Chrome Web Store `webstorePrivate.beginInstall…` ab, worauf WebView2 nie antwortet, und öffnet unsere Frage. „Aus Chrome entfernen“ führt zu `pellucid:extensions`. Bei Edge Add-ons ist der Knopf der Seite gesperrt und wird ausgeblendet, dort steht unserer in der Adressleiste.
- **Echtheit.** `crx.rs` prüft die Unterschrift genau des Schlüssels, aus dem die Kennung entsteht, und packt nur in den eigenen Ordner aus, mit Grenzen für Zahl und Größe.
- **Brücke.** Für Erweiterungen ist jeder Tab ein eigenes Fenster. `bridge.js` macht daraus ein Fenster mit Tabs. Sie kann Tabs öffnen und nach vorn holen, mehr nicht. Die Abschiedsseite einer Erweiterung (`setUninstallURL`) unterdrückt sie: WebView2 öffnete sie unsichtbar, und die Laufzeit ginge nach dem Beenden nicht mehr zu. Nach einer Änderung an ihr oder an der Aufbereitung des Manifests `BRIDGE` erhöhen.
- **Kein Dateizugriff für den Store.** WebView2 lädt jede Erweiterung ungepackt, und Chromium gibt ungepackten den Zugriff auf `file://`. Mit `<all_urls>` las eine Probe aus Popup und Service Worker Dateien und Ordnerlisten. Bei Paketen aus dem Store wird daraus `*://*/*`, `file:`-Muster und `declarativeNetRequestFeedback` fallen weg (`no_files`). Preis: `tabs.captureVisibleTab` verlangt `<all_urls>` und geht damit nicht. `debugger` erreicht Dateien trotzdem, das steht dann in der Frage vor dem Hinzufügen. Eigene Ordner bleiben unverändert.
- **Rechte.** Ports zählen nicht, `*` und ganze Endungen wie `*.co.uk` (Liste aus `psl`) gelten als alle Websites, `*.` bleibt am Eintrag stehen.
- **Rufe des Service Workers** kommen als `tabs.create` mit der Adresse `https://pellucid.invalid/<schlüssel>#…`. Einen anderen Weg gibt es nicht: `WebResourceRequested` meldet die Anfragen von Erweiterungs-Workern nicht. Der Schlüssel ist kein Geheimnis, wenn die Erweiterung alle Dateien freigibt. Die Herkunft hilft nicht, WebView2 nennt auch bei echten Rufen die Seite, die vorn ist. Darum zählen nur Rufe mit `IsUserInitiated`: Bei echten war es immer gesetzt, eine Webseite braucht dafür einen Klick.
- **Views erst nach Ruhe abbauen (`let_go`).** Edge hängt einen solchen Ruf an die View, die zuletzt vorn war. Wird sie im selben Moment geschlossen, stürzt der ganze Browser-Prozess ab (`PopupTracker` liest freigegebenen Speicher). NordPass löste das mit zwei Rufen kurz hintereinander aus.
- **KI** sieht weder Seiten von Erweiterungen noch die Stores und kann nichts installieren (`off_limits` in `crates/ai/src/guard.rs`).
- **Updates** höchstens einmal am Tag. Will eine Fassung mehr dürfen, läuft die alte weiter, bis du zustimmst.

## Was fehlt
Seitenleisten, Bildschirmfotos (`tabs.captureVisibleTab`), Tastenkürzel der Erweiterung, Zahlen und wechselnde Symbole am Knopf, `action.openPopup`, `activeTab`, Manifest V2. Fragt eine Erweiterung im Betrieb nach weiteren Rechten (`permissions.request`), bleibt die Antwort aus, sie bekommt sie also nicht.

## Store-Bedingungen
Die Bedingungen des Chrome Web Store sehen den Zugriff nur über Googles eigene Oberfläche vor und nennen als Zweck die Nutzung mit Google Chrome. Ein Verbot anderer Browser steht nicht darin. Das Laden der Pakete durch Pellucid ist damit nicht ausdrücklich erlaubt.
