# Pellucid
Schlanker Open-Source-Browser für Windows: Rust, eigenes Win32-Fenster, WebView2, Oberfläche in reinem HTML/CSS/JS.

- Warum und was: `docs/entwurf.md`. Schnittstelle Oberfläche ↔ App: `docs/ipc.md`. Mitbauen: `docs/arbeitsregeln.md`.
- Bauen: `cargo build --release`, Ziel über `.cargo/config.toml` (nicht im Repo) auf `D:/pellucid-build/main`.
- Startzeit messen: `pellucid.exe --timing --data-dir <testordner>`, Ergebnis in `<testordner>/start.log`.
- Nie das echte Profil `%LOCALAPPDATA%\Pellucid` für Tests nehmen, immer `--data-dir`.
- Oberfläche ohne Rust ansehen: `python tools/vorschau.py 8801`.
- Die Oberfläche liegt auf `https://0.0.0.1/`: Ein Name statt der IP kostet beim Start 2 Sekunden DNS.
