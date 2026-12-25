# Arbeitspakete

Jedes Paket: Worktree `C:\Users\jelec\Documents\Projekte\_wt-pellucid-<paket>`, Branch `paket/<paket>`, Bauziel ist dort schon eingestellt.
Vor schweren Builds prüfen, ob ein Spiel läuft (FortniteClient, javaw, RDR2, Steam-Spiele). Läuft eins: `CARGO_BUILD_JOBS=2`.

| Paket | Gehört ihm |
|---|---|
| store | `crates/store/**` |
| shield | `crates/shield/**`, `assets/lists/**`, `crates/app/src/shield_bridge.rs`, `guard`/`blocked` in `browser.rs` |
| seite | `crates/app/src/page.rs` (gern aufteilen in `page/`), `data.clear` für Cookies/Cache in `data.rs`, Schlafmodus der Tabs, `tab.mute`, `app.default_browser`, `app.is_default` |
| anbieter | `crates/ai/src/providers/**` |
| agent | `crates/ai/src/{chat,agent,guard}.rs`, `crates/app/src/ai_bridge.rs` (gern `ai_bridge/`) |
| leiste | `ui/index.html`, `ui/app.js`, `ui/app.css`, `ui/bar/**`, `ui/overlay.*`, `ui/overlay/**` außer `selection.js` |
| seiten | `ui/pages/**`, `ui/setup/**` |
| assistent | `ui/assistant/**`, `ui/overlay/selection.js` |
| logo | `assets/logo/**`, `ui/logo.svg`, Symbol und Manifest der exe in `crates/app/build.rs` |

`crates/ai/src/lib.rs`, `ui/tokens.css`, `ui/i18n.js`, `ui/ipc.js`, `tools/mock.js`, `docs/ipc.md`, `ipc.rs`: gemeinsam, nur ergänzen.

## Übergaben in der Oberfläche
`ctx = {state, call, on, t, go(url), newTab(url)}`. `state` ist lebendig: `{brand, version, settings, tabs, active, win, blocked_total}`.
- `ui/pages/index.js`: `export function show(main, url, ctx)` zeichnet eine interne Seite, gibt eine Aufräumfunktion zurück.
- `ui/setup/setup.js`: `export function run(root, ctx)` → Promise, fertig wenn `setup_done` gespeichert ist. Liegt über allem.
- `ui/assistant/assistant.js`: `export function mount(root, ctx)` → `{open(prompt?), close(), toggle()}`. `app.js` lädt das Modul per `import()` nur bei `variant === "ai"`, setzt die Breite über `layout.set {right}` und legt die Spalte rechts unter die Leisten. In Lite wird keine Datei aus `ui/assistant/` geladen und kein KI-Knopf gezeichnet. `root` ist `<aside id="assistant" hidden>`: Das Modul nimmt `hidden` selbst weg und setzt seine Breite, `app.js` misst sie und meldet `layout.set`.
- `ui/overlay/<kind>.js`: `export function render(root, data, ctx)`, gibt die gewünschte Größe `{w, h}` zurück (fehlt `h`, wird gemessen). `overlay.js` lädt den Inhalt nach `kind`. Freiwillig: `update(nachricht, ctx)` für `overlay.post`, `leave()` beim Schließen. `ctx = {call, on, t, place, hide, pick(wert, offenLassen)}`.
- Jedes Modul bringt seine CSS-Datei selbst mit und hängt sie einmal ein. Klassen tragen einen Vorsatz des Pakets.

## Übergaben in `pellucid-ai`
```rust
pub mod providers {
    #[derive(Serialize)] pub struct Info { pub id: &'static str, pub name: &'static str, pub needs: &'static str, pub state: &'static str, pub detail: String }
    pub fn list(base_url: &str) -> Vec<Info>;
    pub fn open(id: &str, base_url: &str) -> Result<Arc<dyn Provider>>;
    pub fn set_key(id: &str, key: &str) -> Result<()>;   // Windows-Anmeldeinformationen, nie in Dateien
}
```
