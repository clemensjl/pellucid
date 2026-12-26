<p align="center"><img src="assets/logo/pellucid-256.png" width="112" alt=""></p>
<h1 align="center">Pellucid</h1>
<p align="center">A small open source browser for Windows with a built-in ad blocker. AI is optional and off unless you choose it.</p>
<p align="center"><a href="README.de.md">Deutsch</a> · <a href="https://github.com/clemensjl/pellucid/releases/latest">Download</a> · <a href="docs/privacy.md">Data and connections</a> · <a href="CHANGELOG.md">Changelog</a></p>

![Pellucid's start page with the name cut out of a pixel landscape, a search field and a counter for blocked ads](docs/bilder/start-page.webp)

Pellucid is for people who want ad blocking, tab groups and a PDF editor in one program, without an account. The window, the interface and the blocker are its own, written in Rust, HTML and JavaScript. Pages are displayed by Microsoft's WebView2, so the engine is the same one as in Microsoft Edge, and Windows keeps it up to date.

> **Version 0.3, a young project.** Good for trying out. It is not mature enough for online banking or as your only browser. There is no sync, no password manager, and Chrome extensions work only in part. [Full list of limits](#what-it-cannot-do)

## What it does

**Two pages side by side, tabs in groups.** Drag a tab to the edge of the page to see two pages at once. Groups can be collapsed, or put away completely and brought back later. While a group is put away it uses no memory.

![Two Wikipedia articles side by side, both in a tab group called Iceland trip](docs/bilder/split-view.webp)

**Quick search.** Ctrl+K searches tabs, history, bookmarks, downloads, settings and commands.

![The quick search showing two open tabs, a bookmark and a web search for the letters sourd](docs/bilder/quick-search.webp)

**PDF viewer.** Read, search, highlight, draw, add notes, fill in forms, sign and reorder pages. The PDF is processed in a sandboxed process without access to the network or your files.

![A PDF with page thumbnails on the left and a sentence highlighted in yellow](docs/bilder/pdf-viewer.webp)

Also included:

- Ad and tracker blocking with Brave's filter engine, EasyList, EasyPrivacy and the uBlock Origin lists. You can turn it off for each website.
- Extensions from the Chrome Web Store or from a folder, [with gaps](docs/erweiterungen.md).
- A mini player that keeps a video running when you leave its tab.
- Import of bookmarks and history from Chrome- and Firefox-based browsers.
- Optional: a reading mode with read-aloud, and Turbo, which puts tabs to sleep while a game runs full screen.

The interface is in English and German.

### The AI variant

During setup you choose *Lite* or *AI*, and you can switch later in the settings. *Lite* shows no AI and sends no AI requests. *AI* adds an assistant that answers questions about open pages, explains or rewrites selected text, and carries out tasks in the browser while you watch.

You choose who answers: Anthropic, OpenAI, OpenRouter or your own server with an API key, your ChatGPT plan, the Claude Code program installed on your PC, or a local model through Ollama or LM Studio. What the providers allow and which of these have been tested is in [docs/anbieter.md](docs/anbieter.md) (German).

Text on websites can contain instructions meant to mislead an assistant. Pellucid's limits are therefore enforced in code, outside the model. New websites and steps with consequences need your approval. If a page tries to send something you did not confirm after the assistant clicked, Pellucid stops the request and shows you where it goes and what it contains. The assistant never fills in password or payment fields.

This protection has holes. Some websites change things as soon as an address is opened, and WebSocket connections are not covered. Read the questions it asks, and do not give it tasks you could not undo. All known gaps are listed in [docs/entwurf.md](docs/entwurf.md) (German).

## What it cannot do

- **Platforms:** Windows 10 and 11 on x64 only.
- **Missing:** sync, a list of saved passwords, voice input. Importing does not bring over passwords, cookies or extensions.
- **Extensions:** no side panels, no keyboard shortcuts, no badges on the button, no screenshots, no Manifest V2, and no permissions requested later. Whether yours works, you have to try. The terms of the Chrome Web Store do not explicitly provide for other browsers. An extension with access to all websites can read what you see there, as in any browser.
- **PDF:** the signature is a drawing, not a verified digital signature. Editing a digitally signed PDF invalidates its signature. Extensions cannot reach open PDFs. Unsaved changes are lost if the browser runtime crashes.
- **Ads in YouTube videos:** blocking them is not guaranteed.
- **Mini player and Turbo:** neither recognizes every video or every game.
- **Independence from Microsoft:** WebView2 brings Microsoft's own data collection and SmartScreen with it. [Details](docs/privacy.md#microsoft-webview2)
- **Code signing:** the program has no purchased certificate, so Windows warns when you start it for the first time.

## Install

You need Windows 10 or 11 (64-bit, x64) and the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). Windows 11 includes it, and most Windows 10 PCs have it.

1. Download `pellucid.exe` from the [release page](https://github.com/clemensjl/pellucid/releases/latest).
2. Check the file. In PowerShell, in the folder you downloaded it to:

   ```powershell
   (Get-FileHash .\pellucid.exe -Algorithm SHA256).Hash
   ```

   GitHub shows the SHA-256 next to the file on the release page. Both must match; upper and lower case do not matter. This tells you that the download is complete and unchanged. It does not tell you whether to trust the project.
3. Start it. Windows will probably say “Windows protected your PC”, because the file has no purchased certificate. If the checksum matches, choose **More info**, then **Run anyway**. Some company and school PCs do not allow this.
4. Pellucid offers to set itself up, for your user only and without an administrator password. You can remove it under Installed apps, along with your data if you want.

Pellucid looks for updates on GitHub and installs them only when you click. Each update is signed with a key that is not stored on GitHub. If the new version does not start, the old one comes back. You can turn off the automatic check under Settings → About.

## Your data

Pellucid has no telemetry, no account and no server of its own. Your data is in `%LOCALAPPDATA%\Pellucid`, API keys are in the Windows Credential Manager. These connections exist besides the websites you open:

| Connection | Default | Turn off |
|---|---|---|
| Search suggestions: what you type goes to your search engine, Google unless you change it | on | Settings → General |
| Preloading: pages and connections, when you point at a link or type an address | on | Settings → Extras |
| Filter lists from `easylist.to` and `ublockorigin.github.io`, daily | on | only together with the blocker |
| Updates from `github.com`, every 6 hours | on | Settings → About |
| Extension updates from the Chrome or Edge store, daily | only with extensions | remove the extensions |
| Website icons for the tab strip | on | no switch |
| Microsoft SmartScreen and WebView2 diagnostics | on | Windows settings |
| Your AI provider | off | Lite variant |

WebView2 also offers to save passwords. Version 0.3.0 cannot list or delete them one by one, and has no switch for it.

Addresses, timing and content of every connection: [docs/privacy.md](docs/privacy.md).

## Build it yourself

You need:

- Windows 10 or 11, x64
- [Rust](https://rustup.rs) 1.91 or newer with the target `x86_64-pc-windows-msvc`, which rustup installs by default
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the workload “Desktop development with C++”, including the Windows SDK
- Git, and the WebView2 Runtime to run the program

```powershell
git clone https://github.com/clemensjl/pellucid.git
cd pellucid
cargo build --release --locked
.\target\release\pellucid.exe --data-dir C:\pellucid-test
```

`--data-dir` keeps the test away from an installed Pellucid and its data. The first build takes several minutes and up to 1 GB of disk space. Node.js and Python are only needed for some of the [checks](CONTRIBUTING.md).

PDFium is included as a finished DLL. Where it comes from, and the source code that belongs to it: [assets/pdfium/HERKUNFT.md](assets/pdfium/HERKUNFT.md).

## Documentation

The technical documents are in German, each with a short summary in English.

| Document | Content |
|---|---|
| [privacy.md](docs/privacy.md) | Every connection and everything that is stored (English) |
| [entwurf.md](docs/entwurf.md) | Architecture, decisions, how the assistant is kept in check and where that fails |
| [ipc.md](docs/ipc.md) | Commands and events between the interface and Rust |
| [erweiterungen.md](docs/erweiterungen.md) | Extensions: what works, what does not, and why |
| [pdf.md](docs/pdf.md) | The PDF viewer and its sandbox |
| [anbieter.md](docs/anbieter.md) | AI providers: access, terms, test status |
| [update.md](docs/update.md) | Updates, setup and releases |

Contributions: [CONTRIBUTING.md](CONTRIBUTING.md). Security problems: [SECURITY.md](SECURITY.md), please do not open a public issue.

## License

The code is under the [Mozilla Public License 2.0](LICENSE). The finished `pellucid.exe` also contains filter lists and scriptlets under the GPL-3.0 and is distributed as a whole under the [GPL-3.0](assets/lists/LICENSE-GPL-3.0.txt). [NOTICE](assets/lists/NOTICE) names all sources. The license texts are in Pellucid under Settings → About → Licenses, and here in [ui/licenses.txt](ui/licenses.txt).

The screenshots show Wikipedia articles ([Strokkur](https://en.wikipedia.org/wiki/Strokkur), [Geyser](https://en.wikipedia.org/wiki/Geyser), CC BY-SA 4.0) with a [photo by Christoph Strässler](https://commons.wikimedia.org/wiki/File:Strokkur_Geysir_(14135319580)_(cropped).jpg) (CC BY-SA 2.0). The split view and quick search screenshots are therefore under CC BY-SA 4.0. Pellucid is not affiliated with Wikipedia, Microsoft, Google or any of the AI providers.
