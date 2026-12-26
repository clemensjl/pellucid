# Contributing

Bug reports and pull requests are welcome in English or German. For anything larger than a fix, please open an issue first, so we can agree on whether it fits. Pellucid is meant to stay small.

How to build it is in the [README](README.md#build-it-yourself). Code comments and most technical documents are in German. You can write yours in English.

## Before you start

[docs/entwurf.md](docs/entwurf.md) explains the architecture, [docs/ipc.md](docs/ipc.md) the contract between the interface and Rust. If you add a command or an event, add it to `ipc.md` in the same change.

Always try things out with a separate profile:

```powershell
cargo build --release --locked
.\target\release\pellucid.exe --data-dir C:\pellucid-test
```

Without `--data-dir`, Pellucid uses your real history and settings. Do not build into a folder that is synchronized, for example by OneDrive. You can set another one with `target-dir` in `.cargo/config.toml`, which Git ignores.

To look at the interface without Rust, run `python tools/vorschau.py 8801`. It uses made-up data from `tools/mock.js`.

To measure the start time, add `--timing`. The result is in `start.log` in the data folder.

## Rules for the code

- WebView2 events never touch `Browser` directly. They queue a task with `ui_thread::later` (window thread) or `ui_thread::remote` (other threads). The window thread never waits and never reads from disk or network.
- The interface has no framework, no bundler and no npm packages. Colors, spacing, radii and durations come from `ui/tokens.css`.
- Every text exists in German and English, in everyday language. Texts sit next to the part they belong to, for example in `ui/pages/settings-texts.js`, and are registered with `add` from `ui/i18n.js`. German texts address the reader as "du".
- Content from websites, including titles, addresses and AI answers, is inserted with `textContent`, never with `innerHTML`.
- The interface is served from `https://0.0.0.1/`. A host name instead of the IP address costs two seconds of DNS lookup at start.
- Add a crate only if it saves real work. It should be small and maintained.
- Logic that can fail silently gets a short test.
- Never print or log keys and sign-in data.

## Before you open a pull request

The same checks run on GitHub:

```powershell
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python tools/lizenzen.py --pruefen
node tools/test_markdown.mjs
```

If you changed `Cargo.lock`, run `python tools/lizenzen.py` first. It rewrites `ui/licenses.txt`. The checks need Python 3 and Node.js 22 or newer.

Please write in the description what you saw in the real window and what you did not test. For changes to the assistant, `python tools/angriffe/server.py` starts two small websites with traps.

## License of your contribution

Contributions are under the [Mozilla Public License 2.0](LICENSE), like the rest of the code. If you use code from another project, name the project and its license in the file, and add it to [assets/lists/NOTICE](assets/lists/NOTICE).

## Known websites

`crates/store/src/sites.txt` is a list of well-known websites. Pellucid uses it only on your PC, to suggest addresses while you type and to spell names correctly. It opens none of them by itself. Many entries are Austrian because the project comes from there. Additions from other countries are welcome.
