// Schwebende Fläche. Lädt den Inhalt nach `kind` aus overlay/<kind>.js und meldet die passende Größe zurück.
import { call, on } from './ipc.js';
import { t, setLanguage } from './i18n.js';
import './bar/words.js';
import './bar/groups-words.js';

const root = document.getElementById('root');
const modules = new Map();
const load = (kind) => {
  if (!modules.has(kind)) modules.set(kind, import(`./overlay/${kind}.js`).catch((e) => { modules.delete(kind); throw e; }));
  return modules.get(kind);
};

let now = null; // {nr, kind, x, y, w, h, mod}
/** Mehrfach aufrufbar, wenn sich der Inhalt ändert. */
function place(size = {}) {
  if (!now) return;
  const w = size.w ?? now.w;
  const h = Math.min(now.h, Math.ceil(size.h ?? root.firstElementChild?.scrollHeight ?? now.h));
  call('overlay.place', { nr: now.nr, x: now.right ? now.x + now.w - w : now.x, y: now.y, w, h });
}
const hide = () => call('overlay.hide');
const ctx = {
  call, on, t, place, hide,
  /** Antwort an die Oberfläche. Schließt die Fläche, außer `stay` ist gesetzt. */
  pick(value, stay = false) { call('overlay.pick', { ...value, nr: now?.nr }); if (!stay) hide(); },
};

on('overlay.show', async (a) => {
  const fresh = now?.kind !== a.kind;
  now = { ...a };
  setLanguage(a.ui?.language ?? 'auto', a.ui?.system ?? 'de');
  document.documentElement.dataset.theme = a.ui?.theme ?? '';
  document.documentElement.toggleAttribute('data-private', !!a.ui?.private);
  let mod;
  try { mod = await load(a.kind); } catch (e) { console.warn(e.message); return hide(); }
  if (now?.nr !== a.nr) return;
  now.mod = mod;
  root.className = fresh ? 'in' : '';
  root.style.width = `${a.w}px`;
  root.style.transformOrigin = `${a.origin ?? 0}px 0`;
  if (fresh) root.replaceChildren();
  const size = mod.render(root, a.data ?? {}, ctx);
  place(size ?? {});
});
// Probelauf gleich nach dem Start, im verhüllten Fenster. Danach liegen Schrift, Symbole und Flächen bereit.
on('overlay.warm', async (a) => {
  const frame = () => new Promise((done) => { requestAnimationFrame(done); setTimeout(done, 200); });
  setLanguage(a.ui?.language ?? 'auto', a.ui?.system ?? 'de');
  document.documentElement.dataset.theme = a.ui?.theme ?? '';
  document.documentElement.toggleAttribute('data-private', !!a.ui?.private);
  const mod = await load(a.kind).catch(() => null);
  if (mod && !now) {
    root.className = 'in';
    root.style.width = `${a.w}px`;
    mod.render(root, a.data ?? {}, ctx);
    for (const b of [null, ...root.querySelectorAll('button')].slice(0, 3)) { if (now) break; b?.focus(); await frame(); }
    if (!now) root.replaceChildren();
    await frame();
  }
  call('overlay.warmed');
});
on('overlay.post', (m) => { if (now?.mod && (m.nr === undefined || m.nr === now.nr)) now.mod.update?.(m, ctx); });
on('overlay.hidden', () => {
  now?.mod?.leave?.();
  now = null;
  root.replaceChildren();
});
addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.defaultPrevented) { e.preventDefault(); hide(); } });
addEventListener('contextmenu', (e) => { if (!e.target.closest('input')) e.preventDefault(); });

call('overlay.ready');
for (const kind of ['suggest', 'menu', 'shield', 'palette']) load(kind).catch(() => {});
