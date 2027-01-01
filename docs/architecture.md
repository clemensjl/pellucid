# How Pellucid fits together

Pellucid is a Windows desktop app. Rust owns the windows and the browser state. The browser controls are HTML, CSS and JavaScript. Microsoft Edge WebView2 renders the controls and web pages in separate views. A shared WebView2 environment can still run multiple renderer processes.

## Find the right file

| What you want to change | Start here |
| --- | --- |
| Startup arguments and profile selection | [main.rs](../crates/app/src/main.rs), [single.rs](../crates/app/src/single.rs) |
| Window, tabs and keyboard shortcuts | [browser.rs](../crates/app/src/browser.rs), [window.rs](../crates/app/src/window.rs), [ui/bar](../ui/bar) |
| Navigation, permissions, downloads and sleeping tabs | [app/src/page](../crates/app/src/page) |
| Browser menus and popups | [overlay.rs](../crates/app/src/overlay.rs), [ui/overlay](../ui/overlay) |
| Settings, history and bookmarks | [store](../crates/store/src), [ui/pages](../ui/pages) |
| Filtering and block lists | [shield](../crates/shield/src), [shield_bridge.rs](../crates/app/src/shield_bridge.rs) |
| PDF viewer and editor | [pdf](../crates/pdf/src), [app/src/pdf](../crates/app/src/pdf), [ui/pdf](../ui/pdf) |
| Optional AI assistant | [ai](../crates/ai/src), [ai_bridge](../crates/app/src/ai_bridge), [ui/assistant](../ui/assistant) |
| Installation and updates | [update.rs](../crates/app/src/update.rs), [update](../crates/app/src/update) |

## Trace a tab from click to screen

1. A toolbar action calls `call('tab.new', { url })`. [ui/ipc.js](../ui/ipc.js) assigns a request ID and sends the message to Rust.
2. [ipc.rs](../crates/app/src/ipc.rs) checks private-window restrictions and dispatches the command to `Browser`. A `Reply` resolves or rejects the original promise. Separate events tell every interested UI component what changed.
3. Rust assigns the tab an ID. A tab can exist before it has a view. Restoring a session keeps background pages unloaded until selected.
4. For a website, `Browser::wake` resumes a sleeping view or creates one asynchronously. Before using a callback result, check the tab still exists and still refers to the same navigation. The user may have moved on.
5. For a built-in address such as `pellucid:settings`, [ui/pages/index.js](../ui/pages/index.js) loads the page module into the shared interface. Use the supplied `ctx.on` and `ctx.end` to remove subscriptions and timers when the user leaves.

## Boundaries that matter

- **Browser and web content.** [assets.rs](../crates/app/src/assets.rs) serves embedded UI files under a reserved origin. The main UI and overlay have access to browser commands. Keep website content out of that channel. Insert untrusted titles and URLs as text.
- **Thread ownership.** WebView2 callbacks can run during an existing state change. Use [ui_thread](../crates/app/src/ui_thread.rs) to queue work with `later` or return from a worker with `remote`. Keep blocking work off the window thread.
- **Profile storage.** SQLite stores settings and the saved session in `state.db`. History and bookmarks live in `data.db`, opened on a worker. For every development launch use a separate `--data-dir`. See [Contributing](../CONTRIBUTING.md).
- **Sizing.** The UI sends CSS pixels. Rust accounts for display scale and interface zoom when positioning native controls. Website zoom stays independent. Check split view and menus after changes to layout.

## Make a small change

To add a setting, start with defaults and validation in [settings.rs](../crates/store/src/settings.rs). Add its control to [settings.js](../ui/pages/settings.js) and its [translations](translations.md). Check old profiles, private windows and invalid input. If you change an IPC message, update the [command reference](ipc.md) and [preview mock](../tools/mock.js) together. The preview exercises the interface. Check native behavior separately in the app.

See the [accessibility checks](accessibility.md), [privacy notes](privacy.md) and the [original design notes in German](entwurf.md).
