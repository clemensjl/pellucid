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
const hide = () => call('overlay.hide', { nr: now?.nr });
const ctx = {
  call, on, t, place, hide,
  /** Antwort an die Oberfläche. Schließt die Fläche, außer `stay` ist gesetzt. */
  pick(value, stay = false) { call('overlay.pick', { ...value, nr: now?.nr }); if (!stay) hide(); },
};

on('overlay.show', async (a) => {
  const fresh = now?.kind !== a.kind;
  // Die verfügbare Fläche schrumpft auch bei hohem UI-Zoom. Das Menü scrollt intern.
  const scale = (a.ui?.ui_zoom ?? 100) / 100;
  a.h = Math.min(a.h, Math.max(100, Math.floor(screen.availHeight / scale) - 12));
  a.w = Math.min(a.w, Math.max(180, Math.floor(screen.availWidth / scale) - 12));
  now = { ...a };
  document.documentElement.toggleAttribute('data-opaque', !!a.ui?.opaque);
  document.documentElement.toggleAttribute('data-still', !!a.ui?.reduce_motion);
  setLanguage(a.ui?.language ?? 'auto', a.ui?.system ?? 'de');
  document.documentElement.dataset.theme = a.ui?.theme ?? '';
  document.documentElement.toggleAttribute('data-private', !!a.ui?.private);
  let mod;
  try { mod = await load(a.kind); } catch (e) { console.warn(e.message); return hide(); }
  if (now?.nr !== a.nr) return;
  now.mod = mod;
  root.className = fresh && !a.still ? 'in' : '';
  root.style.setProperty('--room', `${a.h}px`);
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
// Rechtsklick in ein Eingabefeld dieser Fläche: Das Menü liegt in ihr selbst, ein zweites Overlay gibt es nicht.
let field = null;
on('overlay.field', async ({ nr, items, x, y }) => {
  const from = document.activeElement;
  field?.remove();
  const box = field = document.createElement('div');
  box.className = 'field-menu';
  document.body.append(box);
  let done = false;
  const end = (id) => {
    if (done) return;
    done = true;
    box.remove();
    if (field === box) field = null;
    from?.focus();
    call('overlay.pick', { nr, id });
  };
  const set = ({ w, h }) => { box.style.translate = `${Math.max(4, Math.min(x, innerWidth - w - 4))}px ${Math.max(4, y + h > innerHeight - 4 && y - h > 4 ? y - h : Math.min(y, innerHeight - h - 4))}px`; };
  const mod = await load('menu');
  if (done || field !== box) return;
  box.style.setProperty('--room', `${innerHeight - 8}px`);
  const size = mod.render(box, { items, fit: true }, { ...ctx, place: set, pick: ({ id }) => end(id) });
  set({ ...size, h: Math.min(size.h, innerHeight - 8) });
  box.addEventListener('focusout', (e) => { if (!box.contains(e.relatedTarget)) end(); });
  box.addEventListener('keydown', (e) => { e.stopPropagation(); if (e.key === 'Escape' && !e.defaultPrevented) { e.preventDefault(); end(); } });
});
on('overlay.hidden', () => {
  field?.remove();
  field = null;
  now?.mod?.leave?.();
  now = null;
  root.replaceChildren();
});
addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.defaultPrevented) { e.preventDefault(); hide(); } });
addEventListener('contextmenu', (e) => { if (!e.target.closest('input')) e.preventDefault(); });

call('overlay.ready');
for (const kind of ['suggest', 'menu', 'shield', 'palette']) load(kind).catch(() => {});
