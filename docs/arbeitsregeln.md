# Regeln für alle, die hier mitbauen

1. Lies `docs/entwurf.md` und `docs/ipc.md`. Der Vertrag in `ipc.md` gilt.
2. Bleib in deinen Dateien. Brauchst du eine Änderung woanders, halte sie auf wenige Zeilen und nenne sie im Bericht.
3. **Fensterzustand:** WebView2-Ereignisse fassen `Browser` nie direkt an, sondern stellen mit `ui_thread::later` (Fenster-Thread) oder `ui_thread::remote` (andere Threads) einen Auftrag ein. Auf dem Fenster-Thread wird nie gewartet und nichts von Platte oder Netz gelesen.
4. Kein Framework, kein Bundler, kein npm in der Oberfläche. Farben, Abstände, Radien und Zeiten kommen aus `ui/tokens.css`. Texte liegen in `ui/i18n.js` (Deutsch und Englisch), Alltagssprache, Sie-/Du-Form: du.
5. Inhalte von Webseiten (Titel, Adressen, KI-Antworten) nur mit `textContent` einsetzen, nie mit `innerHTML`.
6. Neue Crates nur, wenn sie wirklich Arbeit sparen. Klein und gepflegt.
7. Sparsam testen: Logik, die still falsch sein kann, bekommt einen kurzen Test. Keine großen Testreihen.
8. **Kein Fenster auf Clemens' Bildschirm.** Pellucid nur mit den agentfenster-Werkzeugen starten (`open_app`), immer mit `--data-dir D:\pellucid-build\profil-<paket>`. Fenster nur über die eigene Nummer (hwnd) ansprechen, am Ende schließen. Oberfläche allein: `python tools/vorschau.py <port>` und Playwright ohne sichtbares Fenster.
9. Eigener Worktree, eigenes Bauziel: `CARGO_TARGET_DIR=D:/pellucid-build/<paket>`, `CARGO_BUILD_JOBS=4`. Nur eigene Prozesse per PID beenden. Zwischendateien nach `D:\pellucid-build\<paket>-tmp`, am Ende löschen.
10. Secrets nie lesen, ausgeben oder protokollieren. Nichts pushen.
11. Am Ende: `cargo fmt` nur auf eigene Dateien nicht nötig, aber `cargo clippy` ohne neue Warnungen. Auf dem eigenen Branch committen. Bericht: was läuft und wie geprüft, was nicht geht, was am Vertrag dazukam. Nichts als fertig melden, was nicht gesehen wurde.
