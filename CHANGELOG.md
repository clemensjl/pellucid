# Changelog

German release notes are shown in Pellucid when an update is available.

## 0.1.1 (release candidate)

- Turn on **Tab sidebar** in Settings to switch tabs by icon or expand the sidebar to see titles. Use the up and down arrow keys and press Enter to select a tab.
- Downloads show progress, completion or failure in the toolbar without moving focus. Reduced motion keeps the status visible without the animation.
- Check display range and 10-bit VP9 and AV1 decoding under Help and diagnostics. HDR output depends on Windows, WebView2, the display and the video source.

- Start browsing in Lite immediately or choose the guided setup. A portable ZIP stores its own profile next to the executable.
- Open Task manager with Shift+Esc. Inspect renderer memory, suspend tabs and set site exceptions. Older pages can reload when selected.
- Resize browser controls separately from websites. Keyboard navigation, contrast themes and motion settings have been updated.
- Review release notes before restarting. Use Help and diagnostics to copy a limited report or reset preferences. Start with `--safe-mode` to skip extensions.
- After an interrupted session with restoration enabled, select recovered tabs individually to reload them.
- Developers can use `setup.ps1` for an isolated profile. See [installation](docs/installation.md).

## 0.1.0 (2026-12-27)

First public release.

**Browsing**
- Tab groups with names and colors. Collapse a group, or set it aside and restore it later. Groups you set aside use no memory.
- Split view: drag a tab to the edge of the page to see two pages side by side.
- Quick search with Ctrl+K: tabs, history, bookmarks, downloads, settings, and commands in one place, even with typos.
- Private window. Its history and cookies are deleted when you close it.
- Mini player: videos keep playing in a small window when you switch to another tab or app. You can turn this off.
- Pages start loading when you hover over a link. You can turn this off.
- Import from Chrome- or Firefox-based browsers: bookmarks, history, and search engine.

**Ad blocking and safety**
- Ads and trackers are blocked with Brave's filter engine, EasyList, EasyPrivacy, and the uBlock Origin lists.
- The lock in the address bar shows the real state of the connection, not just the start of the address.
- Review and take back what a website may do. Clear browsing data by time range.

**PDF and reading**
- Built-in PDF viewer: read, search, highlight, draw, add notes, fill in forms, sign, and reorder pages. PDFs are handled in a sandboxed process.
- Reading mode for articles, which can also read them aloud. Off by default.

**Extensions**
- Extensions from the Chrome Web Store or from a folder. Before you add one, Pellucid shows you its permissions. For limitations, see [docs/erweiterungen.md](docs/erweiterungen.md) (in German).

**AI, only if you choose it**
- An assistant that answers questions about open pages and does tasks in the browser. It holds requests that could change something until you approve them.
- Works with an API key, a ChatGPT plan, Claude Code on your PC, or a local model.

**Updates**
- Pellucid checks for and downloads updates, then installs them when you click. If the new version doesn't start, Pellucid goes back to the old one.
