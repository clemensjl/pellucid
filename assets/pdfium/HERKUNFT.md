# pdfium.dll.gz

PDFium, die PDF-Bibliothek aus Chromium, unverändert und nur gepackt.

| | |
|---|---|
| Version | 162.0.8230.0 (`chromium/8230`) |
| Quelle | https://github.com/bblanchon/pdfium-binaries/releases/tag/chromium%2F8230, Datei `pdfium-win-x64.tgz` |
| SHA-256 des Archivs | `87e9e231c61305fb571cd18e2fa19f9d95a2f3604bd2214a82153da9bfaebdfa` |
| SHA-256 `bin/pdfium.dll` | `1e87882fd4e480fc1ced12d6fb5c1b39f0d920f00a228832422cc8bbc128cb8f` |
| SHA-256 `pdfium.dll.gz` | `da5c5961e883b364741ab1e4c530069db4a9cef2ff528d7b2a0344fd34025418` |
| Gebaut ohne | V8 und XFA. JavaScript in PDFs kann deshalb gar nicht laufen. |

Dass das Archiv aus dem öffentlichen Bauablauf dieses Projekts stammt, belegt seine Bescheinigung:
`gh attestation verify pdfium-win-x64.tgz --repo bblanchon/pdfium-binaries`

## Neue Version

1. Archiv laden, Bescheinigung prüfen, `bin/pdfium.dll` mit `gzip -9 -n` packen und hier ablegen.
2. Prüfsummen hier und in `crates/pdf/src/library.rs` eintragen. Ohne passende Summe lädt Pellucid die DLL nicht.
3. Kopfdateien mit `crates/pdf/src/ffi.rs` vergleichen, `licenses/` nach `assets/licenses/pdfium/` übernehmen, `python tools/lizenzen.py`.
4. `cargo test -p pellucid-pdf` und die Fälle aus `docs/pdf.md`.

PDFium bekommt oft Sicherheitskorrekturen. Es gehört deshalb zu jeder Veröffentlichung von Pellucid, hier nachzusehen.
