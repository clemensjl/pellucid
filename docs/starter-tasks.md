# First contributions

Check [open issues](https://github.com/clemensjl/pellucid/issues) before starting to avoid duplicate work. You can write in English or German.

## Add a small set of regional public services to address suggestions

Help people outside Austria find local public services in the address bar. Pick one country and add up to five official public service or library domains missing from `crates/store/src/sites.txt`.

Follow the existing `host=Name` format, without `www.`, paths or tracking parameters. Check for duplicate domains. Keep the existing order and put new entries together. In the pull request, list the country and describe one example suggestion using a clean test profile. Run `cargo test -p pellucid-store --locked` if you have the Windows build tools.

See [Contributing](https://github.com/clemensjl/pellucid/blob/main/CONTRIBUTING.md). Please use public examples only.

## Document the bookmark commands in English with a worked example

Help first-time contributors trace a small feature from the JavaScript interface into Rust. Add a short English example to `docs/ipc.md` near the bookmark commands.

Show how `bookmark.has`, `bookmark.set` and `bookmark.list` work together. Use `https://example.org/` as sample data. Explain the `on` field and the return values. Link to the corresponding handler in `crates/store/src/lib.rs` and check the names against the current code. Leave the existing German contract in place.

Documentation only. No build is required. Please check that the Markdown table still renders correctly.
