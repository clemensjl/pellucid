# Regeln für alle, die hier mitbauen

1. Lies `docs/entwurf.md` und `docs/ipc.md`. Der Vertrag in `ipc.md` gilt.
2. Bleib in deinen Dateien. Brauchst du eine Änderung woanders, halte sie auf wenige Zeilen und nenne sie im Bericht.
3. **Fensterzustand:** WebView2-Ereignisse fassen `Browser` nie direkt an, sondern stellen mit `ui_thread::later` (Fenster-Thread) oder `ui_thread::remote` (andere Threads) einen Auftrag ein. Auf dem Fenster-Thread wird nie gewartet und nichts von Platte oder Netz gelesen.
4. Kein Framework, kein Bundler, kein npm in der Oberfläche. Farben, Abstände, Radien und Zeiten kommen aus `ui/tokens.css`. Texte liegen in `ui/i18n.js` (Deutsch und Englisch), Alltagssprache, Sie-/Du-Form: du.
5. Inhalte von Webseiten (Titel, Adressen, KI-Antworten) nur mit `textContent` einsetzen, nie mit `innerHTML`.
6. Neue Crates nur, wenn sie wirklich Arbeit sparen. Klein und gepflegt.
7. Sparsam testen: Logik, die still falsch sein kann, bekommt einen kurzen Test. Keine großen Testreihen.
8. **Nie mit echten Daten testen.** Pellucid beim Ausprobieren immer mit `--data-dir <testordner>` starten. Oberfläche allein, ohne Rust: `python tools/vorschau.py <port>`.
9. Bau die exe nicht in einen Ordner, der synchronisiert wird. Ein eigenes Ziel geht über `.cargo/config.toml` (nicht im Repo).
10. Schlüssel und Anmeldedaten nie ausgeben oder protokollieren.
11. Vor dem Einreichen: `cargo clippy --workspace` ohne Warnungen, `cargo test --workspace` grün. In der Beschreibung steht, was du im echten Fenster gesehen hast und was ungeprüft ist.
