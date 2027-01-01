# Contributing

Bug reports and pull requests are welcome in English or German. For anything larger than a fix, please open an issue first so we can discuss whether it fits. Pellucid is meant to stay small.

See the [README](README.md#build-from-source) for build instructions. Code comments and most technical documents are in German, but you can write yours in English.

## Before you start

Read our [community expectations](CODE_OF_CONDUCT.md). Try a [good first issue](https://github.com/clemensjl/pellucid/labels/good%20first%20issue) or a [starter task](docs/starter-tasks.md). A small documentation fix is welcome without a full Windows build.

From the project directory on Windows x64, run `.\setup.ps1`. It checks build tools and opens a separate development profile. Run `.\setup.ps1 -CheckOnly` to see what is missing. To install prerequisites explicitly, use `.\setup.ps1 -InstallPrerequisites`. See [installation](docs/installation.md) for details.

The [English architecture guide](docs/architecture.md) maps common changes to files. For interface work, see [translations](docs/translations.md) and [accessibility checks](docs/accessibility.md).

[docs/entwurf.md](docs/entwurf.md) explains the architecture, and [docs/ipc.md](docs/ipc.md) describes the contract between the interface and Rust. If you add a command or an event, document it in `ipc.md` in the same change.

Always test with a separate profile:

```powershell
cargo build --release --locked
.\target\release\pellucid.exe --data-dir C:\pellucid-test
```

Without `--data-dir`, Pellucid uses your real history and settings. Don't build into a synced folder, such as one managed by OneDrive. You can choose a different folder with `target-dir` in `.cargo/config.toml`, which Git ignores.

To look at the interface without Rust, run `python tools/vorschau.py 8801`. It uses sample data from `tools/mock.js`.

To measure startup time, add `--timing`. The result is written to `start.log` in the data folder.

## Code guidelines

- WebView2 events never touch `Browser` directly. They queue a task with `ui_thread::later` (window thread) or `ui_thread::remote` (other threads). The window thread never waits and never reads from disk or network.
- The interface uses no framework, bundler, or npm packages. Colors, spacing, radii, and durations come from `ui/tokens.css`.
- All interface text is available in German and English and uses everyday language. Strings live next to the feature they belong to, for example in `ui/pages/settings-texts.js`, and are registered with `add` from `ui/i18n.js`. English strings use US spelling. German strings address the reader as "du".
- Content from websites, including titles, addresses, and AI answers, is inserted with `textContent`, never with `innerHTML`.
- The interface is served from `https://0.0.0.1/`. A host name instead of the IP address adds a two-second DNS lookup at startup.
- Only add a crate if it saves real work. It should be small and actively maintained.
- Add a short test for logic that can fail silently.
- Never print or log keys or sign-in data.

## Before you open a pull request

For browser controls, run the headless checks with a local mock. The update test exercises both buttons without installing an update.

```powershell
python -m pip install playwright==1.61.0
python -m playwright install chromium --only-shell
python tools/accessibility.py
python tools/test_update.py
```

The same checks run on GitHub:

```powershell
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python tools/lizenzen.py --pruefen
node tools/test_markdown.mjs
node tools/test_adresse.mjs
node tools/test_translations.mjs
```

If you changed `Cargo.lock`, run `python tools/lizenzen.py` first. It rewrites `ui/licenses.txt`. The checks need Python 3 and Node.js 22 or later.

In the description, please say what you saw when you ran the app and what you didn't test. For changes to the assistant, `python tools/angriffe/server.py` starts two small websites with traps for it.

## Licensing

Contributions are licensed under the [Mozilla Public License 2.0](LICENSE), like the rest of the code. If you use code from another project, name the project and its license in the file, and add it to [assets/lists/NOTICE](assets/lists/NOTICE).

## Known websites

`crates/store/src/sites.txt` is a list of well-known websites. Pellucid uses it only on your PC, to suggest addresses as you type and to spell names correctly. It never opens any of them on its own. Many entries are Austrian because that's where the project comes from. Additions from other countries are welcome.
