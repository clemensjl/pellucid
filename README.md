<p align="center"><img src="assets/logo/pellucid-256.png" width="112" alt=""></p>
<h1 align="center">Pellucid</h1>
<p align="center">A lightweight, open source browser for Windows with a built-in ad blocker. AI is optional and stays off unless you choose it.</p>
<p align="center"><a href="README.de.md">Deutsch</a> · <a href="https://github.com/clemensjl/pellucid/releases/latest">Download</a> · <a href="docs/privacy.md">Privacy</a> · <a href="CHANGELOG.md">Changelog</a></p>

![Pellucid's start page with the name cut out of a pixel landscape, a search field and a counter for blocked ads](docs/bilder/start-page.webp)

Pellucid is for people who want ad blocking, tab groups, and a PDF editor in one app, without an account. The window and interface are built from scratch in Rust, HTML, and JavaScript. Pages are displayed by Microsoft's WebView2, the same engine as in Microsoft Edge, and Windows keeps it up to date.

> **Version 0.1, the first release.** Pellucid is ready to try, but it isn't mature enough for online banking or as your only browser. There is no sync and no password manager, and Chrome extensions only partly work. [Full list of limitations](#limitations)

**[Download Pellucid for Windows x64](https://github.com/clemensjl/pellucid/releases/latest/download/pellucid.exe)** · [Verify and install](#install) · [Roadmap](ROADMAP.md) · [Contribute](CONTRIBUTING.md)

[Pellucid 0.1.1](https://github.com/clemensjl/pellucid/releases/tag/v0.1.1) is available for Windows x64. If you have 0.1.0 installed, check the browser menu for the update. See the [changelog](CHANGELOG.md) for details.

## Features

**Tab sidebar.** Turn on **Tab sidebar** in Settings for a compact column of site icons on the left. Expand it to read the titles. Right-click a tab for the same actions as in the top bar.

**Video playback.** Under **Help and diagnostics**, check the display range and query 10-bit decoder support. See [HDR playback](docs/hdr.md) for requirements and limits.

**See what a tab costs.** Press **Shift+Esc** to inspect page processes, suspend a background tab or keep a site awake. [How we measure memory](docs/benchmarks.md)

![Pellucid Task manager showing a sleeping tab and two active pages, with renderer memory and an adjustable tab target](docs/bilder/task-manager.webp)

**Make the browser easier to read.** Enlarge the controls independently of websites, disable transparency or reduce motion. See [keyboard navigation and accessibility](docs/accessibility.md).

**Split view and tab groups.** Drag a tab to the edge of the page to see two pages side by side. You can collapse a group, or set it aside and restore it later. Groups you set aside use no memory.

![Two Wikipedia articles side by side, both in a tab group called Iceland trip](docs/bilder/split-view.webp)

**Memory saver.** Pellucid aims to keep five pages awake, or two to three when memory runs low. Older background tabs can sleep before the usual timeout. Pages without detected edits or browsing history may unload and reload when you select them. Set the tab sleep timer to “Never” to turn this off.

**Quick search.** Press Ctrl+K to search tabs, history, bookmarks, downloads, settings, and commands.

![The quick search showing two open tabs, a bookmark and a web search for the letters sourd](docs/bilder/quick-search.webp)

**PDF viewer.** Read, search, highlight, draw, add notes, fill in forms, sign, and reorder pages. PDFs are handled in a sandboxed process with no access to the network or your files.

![A PDF with page thumbnails on the left and a sentence highlighted in yellow](docs/bilder/pdf-viewer.webp)

Also included:

- A private window. Its history and cookies are deleted when you close it.
- Ad and tracker blocking with Brave's filter engine, EasyList, EasyPrivacy, and the uBlock Origin lists. You can turn it off for individual websites.
- Extensions from the Chrome Web Store or from a folder, [with some limitations](docs/erweiterungen.md) (in German).
- A mini player that keeps a video playing when you leave its tab.
- Bookmark and history import from Chrome- and Firefox-based browsers.
- Optional: a reading mode that can read articles aloud, and Turbo, which puts tabs to sleep while a game runs in full screen.

The interface is available in English and German.

### AI mode

During setup, you choose *Lite* or *AI*. You can switch later in Settings. *Lite* shows no AI features and sends no AI requests. *AI* adds an assistant that answers questions about open pages, explains or rewrites selected text, and does tasks in the browser while you watch.

You choose the provider: Anthropic, OpenAI, OpenRouter, or your own server with an API key; your ChatGPT plan; Claude Code installed on your PC; or a local model through Ollama or LM Studio. [docs/anbieter.md](docs/anbieter.md) (in German) covers what the providers allow and which ones have been tested.

Text on websites can contain instructions meant to mislead an assistant, so Pellucid enforces its limits in code, outside the model. New websites and steps with consequences need your approval. If the assistant clicks something and the page then tries to send data you didn't approve, Pellucid holds the request and shows you where it's going and what it contains. The assistant never fills in password or payment fields.

This protection has gaps. Some websites make changes as soon as an address is opened, and WebSocket connections aren't covered. Read each approval request carefully, and don't give the assistant tasks you couldn't undo. All known gaps are listed in [docs/entwurf.md](docs/entwurf.md) (in German).

## Limitations

- **Platforms:** only Windows 10 and 11 on x64.
- **Missing:** sync, a list of saved passwords, and voice input. Passwords, cookies, and extensions can't be imported.
- **Extensions:** no side panels, keyboard shortcuts, icon badges, screenshots, Manifest V2, or permissions requested after installation. You'll have to try whether yours works. The Chrome Web Store's terms don't explicitly cover other browsers. As in any browser, an extension with access to all websites can read what you see there.
- **PDF:** signatures are drawings, not verified digital signatures. Editing a digitally signed PDF invalidates its signature. Extensions can't access open PDFs. After a crash, Pellucid offers to restore unsaved changes, but the last few seconds can be missing. PDFs that a website generates on the fly can’t be restored.
- **Ads in YouTube videos:** blocking isn't guaranteed.
- **Mini player and Turbo:** they don't recognize every video or game.
- **Reliance on Microsoft:** WebView2 comes with SmartScreen and Microsoft's own data collection. [Details](docs/privacy.md#microsoft-webview2)
- **Code signing:** the app isn't signed with a purchased certificate, so Windows warns you the first time you start it.

## Install

From 0.1.1, choose **Start browsing** for Lite or **Setup and import** for bookmarks and history. For a separate profile on a USB drive, extract the portable ZIP to a writable folder. [Installation, troubleshooting and portable profiles](docs/installation.md)

You need Windows 10 or 11 (64-bit, x64) and the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). Windows 11 includes it, and most Windows 10 PCs have it.

1. Download `pellucid.exe` from the [releases page](https://github.com/clemensjl/pellucid/releases/latest).
2. Verify the file. Open PowerShell in your download folder and run:

   ```powershell
   (Get-FileHash .\pellucid.exe -Algorithm SHA256).Hash
   ```

   GitHub shows the SHA-256 checksum next to the file on the releases page. The two must match, ignoring case. A match means the download is complete and unchanged. It doesn't tell you whether to trust the project.
3. Run the file. Windows will probably show “Windows protected your PC” because the file isn't signed with a purchased certificate. If the checksum matches, choose **More info**, then **Run anyway**. Some work and school PCs don't allow this.
4. Pellucid offers to install itself for your user account only, with no administrator password. You can uninstall it under Installed apps and choose whether to delete your data too.

Pellucid checks GitHub for updates and installs them only when you click. Each update is signed with a key that isn't stored on GitHub. If a new version doesn't start, Pellucid goes back to the old one. You can turn off automatic checks under Settings → About.

## Privacy

Pellucid has no telemetry, no accounts, and no servers of its own. Your data is stored in `%LOCALAPPDATA%\Pellucid`, and API keys are stored in Windows Credential Manager. Apart from the websites you open, these connections are made:

| Connection | Default | How to turn it off |
|---|---|---|
| Search suggestions: what you type goes to your search engine, Google unless you change it | on | Settings → General |
| Preloading: pages and connections, when you hover over a link or type an address | on | Settings → Extras |
| Filter lists from `easylist.to` and `ublockorigin.github.io`, daily | on | only by turning off ad blocking |
| Updates from `github.com`, every 6 hours | on | Settings → About |
| Extension updates from the Chrome or Edge store, daily | only with extensions | remove the extensions |
| Website icons for the tab strip | on | no switch |
| Microsoft SmartScreen and WebView2 diagnostics | on | Windows settings |
| Your AI provider | off | switch to Lite |

WebView2 also offers to save passwords. You can turn this off under Settings and delete all saved passwords under “Clear browsing data”. Pellucid can’t list them or delete them one by one.

See [docs/privacy.md](docs/privacy.md) for the address, timing, and content of every connection.

## Build from source

You need:

- Windows 10 or 11, x64
- [Rust](https://rustup.rs) 1.91 or later with the `x86_64-pc-windows-msvc` target, which rustup installs by default
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the “Desktop development with C++” workload, including the Windows SDK
- Git, and the WebView2 Runtime to run the app

```powershell
git clone https://github.com/clemensjl/pellucid.git
cd pellucid
.\setup.ps1
```

The script checks prerequisites and opens a separate development profile. Use `.\setup.ps1 -InstallPrerequisites` to opt into installing missing tools or `.\setup.ps1 -BuildOnly` to skip launch. See [setup details](docs/installation.md) and [checks](CONTRIBUTING.md).

PDFium is included as a prebuilt DLL. [assets/pdfium/HERKUNFT.md](assets/pdfium/HERKUNFT.md) explains where it comes from and where to find its source code.

## Documentation

Start with the [architecture overview](docs/architecture.md) or the [translation guide](docs/translations.md). The detailed design documents below include German originals.

| Document | Contents |
|---|---|
| [privacy.md](docs/privacy.md) | Every connection and everything that's stored (in English) |
| [entwurf.md](docs/entwurf.md) | Architecture, design decisions, and the assistant's safeguards and their gaps |
| [ipc.md](docs/ipc.md) | Commands and events between the interface and Rust |
| [erweiterungen.md](docs/erweiterungen.md) | Extensions: what works, what doesn't, and why |
| [pdf.md](docs/pdf.md) | The PDF viewer and its sandbox |
| [anbieter.md](docs/anbieter.md) | AI providers: access, terms, test status |
| [update.md](docs/update.md) | Updates, installation, and releases |

To contribute, see [CONTRIBUTING.md](CONTRIBUTING.md). To report a security problem, see [SECURITY.md](SECURITY.md). Please don't open a public issue for it.

## License

The source code is licensed under the [Mozilla Public License 2.0](LICENSE). The compiled `pellucid.exe` also contains filter lists and scriptlets licensed under the GPL-3.0, so it is distributed as a whole under the [GPL-3.0](assets/lists/LICENSE-GPL-3.0.txt). [NOTICE](assets/lists/NOTICE) lists all sources. You can read the license texts in Pellucid under Settings → About → Licenses, or here in [ui/licenses.txt](ui/licenses.txt).

The screenshots show Wikipedia articles ([Strokkur](https://en.wikipedia.org/wiki/Strokkur), [Geyser](https://en.wikipedia.org/wiki/Geyser), CC BY-SA 4.0) with a [photo by Christoph Strässler](https://commons.wikimedia.org/wiki/File:Strokkur_Geysir_(14135319580)_(cropped).jpg) (CC BY-SA 2.0). The split view and quick search screenshots are therefore licensed under CC BY-SA 4.0. Pellucid is not affiliated with Wikipedia, Microsoft, Google, or any of the AI providers.
