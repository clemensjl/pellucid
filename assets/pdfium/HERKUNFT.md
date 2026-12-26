# Origin of pdfium.dll.gz

`pdfium.dll.gz` is PDFium, the PDF library from Chromium, as built by the project [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries). Pellucid does not change the DLL, it only compresses it with gzip. The build recipe of pdfium-binaries applies small patches of its own to the PDFium source, see below.

| | |
|---|---|
| Version | 162.0.8230.0 (`chromium/8230`), Windows x64 |
| Binary | [Release `chromium/8230`](https://github.com/bblanchon/pdfium-binaries/releases/tag/chromium%2F8230), file `pdfium-win-x64.tgz` |
| SHA-256 of the archive | `87e9e231c61305fb571cd18e2fa19f9d95a2f3604bd2214a82153da9bfaebdfa` |
| SHA-256 of `bin/pdfium.dll` | `1e87882fd4e480fc1ced12d6fb5c1b39f0d920f00a228832422cc8bbc128cb8f` |
| SHA-256 of `pdfium.dll.gz` | `da5c5961e883b364741ab1e4c530069db4a9cef2ff528d7b2a0344fd34025418` |
| Built without | V8 and XFA. JavaScript in PDFs cannot run. |

## Source code for this DLL

- PDFium: https://pdfium.googlesource.com/pdfium, branch `chromium/8230`, commit `2be387ab2df44893ceeafda0a692c20c48bad941`.
- Libraries built into it: [revinfo.json](revinfo.json) lists the repository and commit of each one. The file comes from the archive above.
- Build settings: [args.gn](args.gn), also from the archive.
- Build scripts and patches: https://github.com/bblanchon/pdfium-binaries at commit `1534a5845fe94615e981afcc3eb3bc1663c89c80` (`build.sh`, `steps/`, `patches/`).
- Build log: https://github.com/bblanchon/pdfium-binaries/actions/runs/51290803758

To build it yourself, check out pdfium-binaries at that commit and run `./build.sh -b chromium/8230 win x64`. Its README describes the script. We have not repeated this build. That the archive comes from that public workflow can be checked with its attestation:

```
gh attestation verify pdfium-win-x64.tgz --repo bblanchon/pdfium-binaries
```

The license texts are in `assets/licenses/pdfium/` and in Pellucid under Settings → About → Licenses. For the Rust standard library, that folder has a short notice with a link to the full one, which is 2.5 MB long.

## Updating (German)

1. Archiv laden, Bescheinigung prüfen, `bin/pdfium.dll` mit `gzip -9 -n` packen und hier ablegen, dazu `args.gn` und `revinfo.json`.
2. Fassung, Commits und Prüfsummen hier und in `assets/lists/NOTICE` eintragen, die Prüfsumme auch in `crates/pdf/src/library.rs`. Ohne passende Summe lädt Pellucid die DLL nicht.
3. Kopfdateien mit `crates/pdf/src/ffi.rs` vergleichen, `licenses/` nach `assets/licenses/pdfium/` übernehmen, `python tools/lizenzen.py`.
4. `cargo test --locked -p pellucid-pdf` und die Fälle aus `docs/pdf.md`.

PDFium bekommt oft Sicherheitskorrekturen. Vor jeder Veröffentlichung von Pellucid wird deshalb hier nachgesehen.
