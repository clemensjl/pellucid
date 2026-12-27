// Anzeige für PDFs: Seiten legen, sichtbare Kacheln beim PDF-Prozess bestellen, hinzeichnen.
// Alles Weitere (Text, Suche, Miniaturen, Bearbeiten) lädt nach dem ersten Bild. Siehe docs/pdf.md.
import { t, add, setLanguage } from '/i18n.js';
import { icon } from '/pdf/icons.js';

const $ = (id) => document.getElementById(id);
export const scroller = $('scroll'), sheet = $('sheet'), bar = $('bar'), side = $('side');
const app = window.chrome.webview;
export const post = (m) => app.postMessage(m);

/** Maße einer Seite in Punkten der gedrehten Ansicht. */
export const S = {
  pages: [], turn: 0, zoom: 1, fit: 'auto', dark: false, ready: false, early: false, signed: false, form: 0, title: '',
  boot: null, first: 0, last: -1, current: 0, scale: 4 / 3,
};
/** Andere Teile melden sich hier an: shown(page), hidden(page), opened(), moved(), scaled(), current(). */
const listeners = new Map();
export const on = (name, f) => { if (!listeners.has(name)) listeners.set(name, []); listeners.get(name).push(f); };
export const emit = (name, ...a) => { for (const f of listeners.get(name) ?? []) f(...a); };

add({
  'pdf.page': 'Seite', 'pdf.page.of': 'von {n}', 'pdf.page.n': 'Seite {n}', 'pdf.pages': 'Seiten und Inhalt', 'pdf.out': 'Kleiner', 'pdf.in': 'Größer', 'pdf.fit.width': 'An Breite anpassen', 'pdf.fit.page': 'Ganze Seite zeigen',
  'pdf.turn': 'Ansicht drehen', 'pdf.search': 'Im PDF suchen', 'pdf.print': 'Drucken', 'pdf.save': 'Speichern', 'pdf.more': 'Mehr', 'pdf.tools': 'PDF-Werkzeuge', 'pdf.percent': 'Zoom, {n} Prozent. Klicken für 100 Prozent',
  'pdf.loading': 'PDF wird geladen', 'pdf.loading.n': 'PDF wird geladen, {n} MB', 'pdf.broken': 'Dieses PDF ist beschädigt', 'pdf.broken.t': 'Die Datei lässt sich nicht lesen. Vielleicht wurde sie nicht vollständig heruntergeladen.',
  'pdf.net': 'Das PDF kam nicht vollständig an', 'pdf.net.t': 'Die Verbindung ist abgebrochen. Lade die Seite neu, um es noch einmal zu versuchen.', 'pdf.cut': 'Die Verbindung ist abgebrochen. Einige Seiten fehlen.',
  'pdf.crashed': 'Dieses PDF hat die Anzeige zum Absturz gebracht', 'pdf.crashed.t': 'Nur dieser Tab ist betroffen. Deine Änderungen sind noch da.', 'pdf.crashed.plain': 'Nur dieser Tab ist betroffen.',
  'pdf.lost': '„{name}“ ist nicht mehr da', 'pdf.lost.t': 'Die Datei wurde verschoben, umbenannt oder gelöscht. Gesucht wurde sie hier: {path}', 'pdf.pick': 'Andere Datei öffnen',
  'pdf.gone': 'Dieses PDF ist nicht mehr da', 'pdf.gone.t': 'Es kam direkt aus einer Website und wurde nicht gespeichert. Öffne es dort noch einmal.',
  'pdf.stale': 'Ein anderes Programm hat dieses PDF geändert', 'pdf.stale.t': 'Deine Änderungen passen nicht mehr dazu und lassen sich nicht speichern. Lade das PDF neu, um die neue Fassung zu sehen.', 'pdf.reload': 'Neu laden',
  'pdf.again': 'Erneut versuchen', 'pdf.builtin': 'Mit dem Standard-Viewer öffnen', 'pdf.locked': 'Dieses PDF ist mit einem Passwort geschützt', 'pdf.password': 'Passwort', 'pdf.wrong': 'Das Passwort stimmt nicht.', 'pdf.unlock': 'Öffnen',
}, {
  'pdf.page': 'Page', 'pdf.page.of': 'of {n}', 'pdf.page.n': 'Page {n}', 'pdf.pages': 'Pages and contents', 'pdf.out': 'Smaller', 'pdf.in': 'Larger', 'pdf.fit.width': 'Fit to width', 'pdf.fit.page': 'Show whole page',
  'pdf.turn': 'Rotate view', 'pdf.search': 'Search in PDF', 'pdf.print': 'Print', 'pdf.save': 'Save', 'pdf.more': 'More', 'pdf.tools': 'PDF tools', 'pdf.percent': 'Zoom, {n} percent. Click for 100 percent',
  'pdf.loading': 'Loading PDF', 'pdf.loading.n': 'Loading PDF, {n} MB', 'pdf.broken': 'This PDF is damaged', 'pdf.broken.t': 'The file can’t be read. It may not have been downloaded completely.',
  'pdf.net': 'The PDF did not arrive completely', 'pdf.net.t': 'The connection was lost. Reload the page to try again.', 'pdf.cut': 'The connection was lost. Some pages are missing.',
  'pdf.crashed': 'This PDF crashed the viewer', 'pdf.crashed.t': 'Only this tab is affected. Your changes are still here.', 'pdf.crashed.plain': 'Only this tab is affected.',
  'pdf.lost': '“{name}” is gone', 'pdf.lost.t': 'The file was moved, renamed, or deleted. Pellucid looked here: {path}', 'pdf.pick': 'Open another file',
  'pdf.gone': 'This PDF is no longer available', 'pdf.gone.t': 'It came straight from a website and was not saved. Open it there again.',
  'pdf.stale': 'Another program has changed this PDF', 'pdf.stale.t': 'Your changes no longer fit and can’t be saved. Reload the PDF to see the new version.', 'pdf.reload': 'Reload',
  'pdf.again': 'Try again', 'pdf.builtin': 'Open with the standard viewer', 'pdf.locked': 'This PDF is protected with a password', 'pdf.password': 'Password', 'pdf.wrong': 'That password is not correct.', 'pdf.unlock': 'Open',
});

// ---- Fragen an den PDF-Prozess

let nextId = 1;
const open = new Map();
export function ask(cmd, args = {}) {
  const id = nextId++;
  post({ ...args, cmd, id });
  return new Promise((yes, no) => open.set(id, { yes, no }));
}
function dropAsks() { for (const { no } of open.values()) no(new Error('gone')); open.clear(); }

// ---- Kacheln
// Der Prozess zeichnet in gemeinsamen Speicher. Vergeben wird der Platz hier und erst wieder frei, wenn die Kachel da ist.

const SLOT = 4 << 20, WIDE = 1600, HIGH = 640;
let memory = null, free = [], nextKey = 1, sent = '';
const flying = new Map();   // Schlüssel → { slot, tile, gen }
let generation = 0;
const pool = [];

function canvas(w, h) {
  const i = pool.findIndex((c) => c.width === w && c.height === h);
  if (i >= 0) return pool.splice(i, 1)[0];
  const c = pool.length > 24 ? pool.shift() : document.createElement('canvas');
  c.width = w; c.height = h;
  c.setAttribute('aria-hidden', 'true');
  // Setzt sich die Grafikkarte zurück, ist das Bild weg. Dann kommt es neu.
  c.addEventListener('contextrestored', () => { const x = c.tile; if (x?.canvas === c) { x.canvas = null; c.remove(); soon(); } });
  return c;
}
function recycle(c) { c.remove(); if (pool.length < 32) pool.push(c); }

/** Ein Bild der Seite in fester Auflösung. Beim Zoomen bleibt es gestreckt stehen, bis das scharfe da ist. */
function layerOf(page, w, h) {
  const el = document.createElement('div');
  el.className = 'layer';
  page.el.insertBefore(el, page.over ?? null);
  const cols = Math.ceil(w / WIDE), rows = Math.ceil(h / HIGH);
  const layer = { page, w, h, el, cols, rows, tiles: new Map() };
  page.layers.push(layer);
  return layer;
}
function dropLayer(l) {
  for (const tile of l.tiles.values()) if (tile.canvas) recycle(tile.canvas);
  l.el.remove();
  l.gone = true;
}
function tileAt(l, c, r) {
  const nr = r * l.cols + c;
  let tile = l.tiles.get(nr);
  if (!tile) {
    const x = c * WIDE, y = r * HIGH;
    tile = { l, x, y, w: Math.min(WIDE, l.w - x), h: Math.min(HIGH, l.h - y), canvas: null, key: 0 };
    l.tiles.set(nr, tile);
  }
  return tile;
}
function paint(tile, offset) {
  const { l } = tile;
  const c = canvas(tile.w, tile.h);
  c.getContext('2d', { alpha: false }).putImageData(new ImageData(new Uint8ClampedArray(memory, offset, tile.w * tile.h * 4), tile.w, tile.h), 0, 0);
  const d = devicePixelRatio;
  c.style.cssText = `left:${tile.x / d}px;top:${tile.y / d}px;width:${tile.w / d}px;height:${tile.h / d}px`;
  tile.canvas = c; c.tile = tile; tile.failed = 0;
  l.el.append(c);
  if (!S.painted) { S.painted = true; performance.mark('pdf-first'); later(); }
}

/** Miniaturen und andere, die ein ganzes Seitenbild in ein eigenes Canvas wollen. Sie kommen nach allem Sichtbaren. */
export const extras = new Set();   // { page, w, h, done(canvas) }

export function forgetTiles() {
  generation++;
  sent = '';
  for (const f of flying.values()) { f.tile.key = 0; f.tile = null; }
}
function came(k, good) {
  const f = flying.get(k);
  if (!f) return;
  flying.delete(k);
  const tile = f.tile;
  if (tile) tile.key = 0;
  if (good !== null && tile && f.gen === generation) {
    if (!good) tile.failed = (tile.failed ?? 0) + 1;
    else if (tile.extra) {
      extras.delete(tile.extra);
      const c = document.createElement('canvas');
      c.width = tile.w; c.height = tile.h;
      c.getContext('2d', { alpha: false }).putImageData(new ImageData(new Uint8ClampedArray(memory, f.slot * SLOT, tile.w * tile.h * 4), tile.w, tile.h), 0, 0);
      tile.extra.done(c);
    } else if (!tile.l.gone) paint(tile, f.slot * SLOT);
  }
  free.push(f.slot);
}

/** Schickt die Wunschliste: Was fehlt, das Wichtigste zuerst. Was nicht mehr draufsteht, zeichnet der Prozess nicht mehr. */
function order(list) {
  if (!S.ready || !memory || recovering) return;
  const want = [];
  for (const tile of list) {
    if (!tile.key) {
      // Platz für Dringendes schafft, wer hinten steht.
      if (!free.length) break;
      const slot = free.pop();
      tile.key = nextKey++;
      flying.set(tile.key, { slot, tile, gen: generation });
    }
    want.push(tile);
  }
  const tiles = want.map((x) => ({ k: x.key, p: S.pages.indexOf(x.page ?? x.l.page), full: x.full ?? [x.l.w, x.l.h], at: [x.x, x.y], size: [x.w, x.h], o: flying.get(x.key).slot * SLOT }));
  const text = tiles.map((x) => x.k).join();
  if (text === sent) return;
  sent = text;
  performance.mark('pdf-want');
  post({ cmd: 'want', tiles });
}

// ---- Layout

const GAP = 12;
let tops = [], total = 0, widest = 0, sheetW = 0;
const snap = (v) => Math.round(v * devicePixelRatio) / devicePixelRatio;
export const sizeOf = (p) => [Math.max(1, Math.round(p.w * S.scale * devicePixelRatio)), Math.max(1, Math.round(p.h * S.scale * devicePixelRatio))];

function layout() {
  const d = devicePixelRatio;
  let y = GAP; widest = 0; tops = new Array(S.pages.length);
  S.pages.forEach((p, i) => { const [w, h] = sizeOf(p); tops[i] = y; y = snap(y + h / d + GAP); if (w / d > widest) widest = w / d; });
  total = y;
  sheetW = Math.max(widest + 2 * GAP, scroller.clientWidth);
  sheet.style.height = `${total}px`;
  sheet.style.width = `${sheetW}px`;
  for (const p of mounted) place(p);
}
function place(p) {
  const d = devicePixelRatio, i = p.nr, [w, h] = sizeOf(p);
  p.el.style.cssText = `width:${w / d}px;height:${h / d}px;transform:translate(${snap((sheetW - w / d) / 2)}px,${tops[i]}px)`;
  for (const l of p.layers) l.el.style.transform = l.w === w && l.h === h ? '' : `scale(${w / l.w},${h / l.h})`;
  if (p.over) p.over.style.transform = `scale(${S.scale})`;
}
export const topOf = (i) => tops[i] ?? 0;
function at(y) {
  let a = 0, b = tops.length - 1;
  while (a < b) { const m = (a + b + 1) >> 1; if (tops[m] <= y) a = m; else b = m - 1; }
  return Math.max(0, a);
}
const longest = () => { let s = 0; for (const p of S.pages) s += p.h; return s || 1; };
/** Browser zeichnen nichts, was höher als rund 33 Millionen Pixel ist. */
const maxZoom = () => Math.min(8, Math.max(.2, (30e6 - S.pages.length * GAP) / (longest() * 4 / 3)));
function fitted() {
  const p = S.pages[S.current] ?? S.pages[0];
  if (!p) return 1;
  const w = (scroller.clientWidth - 2 * GAP) / (p.w * 4 / 3), h = (scroller.clientHeight - 2 * GAP) / (p.h * 4 / 3);
  return S.fit === 'page' ? Math.min(w, h) : S.fit === 'width' ? w : Math.min(w, 1.25);
}

/** Stelle, die waagrecht in der Mitte steht, gemessen ab der Mitte der Seite. Ändert sich die Breite, bleibt sie dort. */
let across = 0;
const aside = () => { across = sheetW > scroller.clientWidth ? (scroller.scrollLeft + scroller.clientWidth / 2 - sheetW / 2) / S.scale : 0; };
const center = () => { scroller.scrollLeft = sheetW / 2 + across * S.scale - scroller.clientWidth / 2; };

let settle = 0, zooming = false;
/** `x`, `y`: Punkt im Fenster der Seiten, der stehen bleibt. */
export function setZoom(zoom, fit = null, x = scroller.clientWidth / 2, y = 0) {
  S.fit = fit;
  if (fit) zoom = fitted();
  zoom = Math.min(maxZoom(), Math.max(.1, zoom));
  if (Math.abs(zoom - S.zoom) < 1e-4 && tops.length) return showZoom();
  const i = at(scroller.scrollTop + y), p = S.pages[i], old = S.scale;
  const inside = p ? (scroller.scrollTop + y - tops[i]) / old : 0;
  // Beim ersten Mal gibt es noch keine Stelle, dann steht die Seite in der Mitte.
  const first = !sheetW, from = sheetW ? (scroller.scrollLeft + x - sheetW / 2) / old : 0;
  S.zoom = zoom; S.scale = zoom * 4 / 3;
  layout();
  if (p) { scroller.scrollTop = tops[i] + inside * S.scale - y; if (first) center(); else { scroller.scrollLeft = sheetW / 2 + from * S.scale - x; aside(); } }
  zooming = true;
  clearTimeout(settle);
  settle = setTimeout(() => { zooming = false; draw(); }, 90);
  showZoom();
  emit('scaled');
  soon();
}
const STEPS = [.1, .25, .33, .5, .67, .75, .8, .9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4, 5, 6, 8];
export function step(by) {
  if (!by) return setZoom(1);
  const zoom = by > 0 ? STEPS.find((s) => s > S.zoom + .005) ?? 8 : STEPS.findLast((s) => s < S.zoom - .005) ?? .1, was = S.fit;
  // Wer wieder dort landet, wo das PDF von selbst stand, hat nichts Eigenes gewählt. Dann passt es sich weiter an.
  S.fit = 'auto';
  const own = fitted();
  S.fit = was;
  setZoom(zoom, Math.abs(own - zoom) < .005 ? 'auto' : null);
}

export function goTo(i, y = null, smooth = false) {
  i = Math.max(0, Math.min(S.pages.length - 1, i));
  if (!S.pages.length) return;
  const top = tops[i] + (y == null ? -GAP / 2 : y * S.scale - 24);
  scroller.scrollTo({ top, behavior: smooth && Math.abs(top - scroller.scrollTop) < scroller.clientHeight * 2 ? 'smooth' : 'instant' });
}

// ---- Zeichnen

export const mounted = new Set();
let waiting = false, lastTop = 0, down = true;
export function soon() { if (!waiting) { waiting = true; requestAnimationFrame(() => { waiting = false; draw(); }); } }

function mount(p) {
  if (!p.el) {
    p.el = document.createElement('section');
    p.el.className = 'page';
    p.layers = [];
  }
  p.el.ariaLabel = t('pdf.page.n', { n: p.nr + 1 });
  mounted.add(p);
  place(p);
  // In der Reihenfolge des Dokuments, sonst liest ein Bildschirmleser durcheinander.
  let next = null;
  for (const o of mounted) if (o !== p && o.nr > p.nr && o.el.isConnected && (!next || o.nr < next.nr)) next = o;
  sheet.insertBefore(p.el, next?.el ?? null);
}
export function unmount(p) {
  mounted.delete(p);
  emit('hidden', p);
  p.layers.forEach(dropLayer);
  p.layers = [];
  p.el.remove();
}
/** Hält ein anderer Teil die Seite fest, etwa wegen einer Auswahl, bleibt sie stehen. */
export const held = new Set();

export function draw() {
  if (!S.pages.length) return;
  const top = scroller.scrollTop, high = scroller.clientHeight, left = scroller.scrollLeft, wide = scroller.clientWidth;
  if (top !== lastTop) { down = top > lastTop; lastTop = top; }
  const first = at(top), last = at(top + high);
  // Eine Bildschirmhöhe voraus, eine halbe zurück.
  const from = at(top - high * (down ? .6 : 1.2)), to = at(top + high * (down ? 2.2 : 1.6));
  for (const p of [...mounted]) if ((p.nr < from || p.nr > to) && !held.has(p)) unmount(p);
  for (let i = from; i <= to; i++) if (!mounted.has(S.pages[i])) mount(S.pages[i]);
  const middle = at(top + high * .4);
  S.first = first; S.last = last;
  if (middle !== S.current || !S.told) { S.current = middle; S.told = true; showPage(); emit('current'); }

  const d = devicePixelRatio, list = [], ahead = [];
  for (const p of mounted) {
    if (p.nr < from || p.nr > to) continue;
    const [w, h] = sizeOf(p);
    let l = p.layers.at(-1);
    if (!l || (!zooming && (l.w !== w || l.h !== h || l.old))) l = layerOf(p, w, h);
    const k = l.w / w, px = (sheetW - w / d) / 2 - left, py = tops[p.nr] - top;
    const c0 = Math.max(0, Math.floor(-px * d * k / WIDE)), c1 = Math.min(l.cols - 1, Math.floor((wide - px) * d * k / WIDE));
    let whole = true;
    for (let r = 0; r < l.rows; r++) {
      const y = py + r * HIGH / d / k, end = y + HIGH / d / k;
      const seen = end > 0 && y < high, near = end > -high * .5 && y < high * 1.6;
      for (let c = c0; c <= c1; c++) {
        const tile = near ? tileAt(l, c, r) : l.tiles.get(r * l.cols + c);
        if (!tile) continue;
        if (tile.canvas || tile.failed > 2) {
          // Weit weg: Speicher zurück.
          if (tile.canvas && !near && (end < -high * 1.2 || y > high * 2.4)) { recycle(tile.canvas); tile.canvas = null; }
          continue;
        }
        if (seen) { whole = false; list.push([Math.abs(y - high * .3), tile]); } else if (near) ahead.push([(y > 0) === down ? Math.abs(y) : Math.abs(y) + high, tile]);
      }
    }
    // Das neue Bild steht, das gestreckte darunter kann weg.
    if (whole && p.layers.length > 1 && l.w === w) { for (const o of p.layers.splice(0, p.layers.length - 1)) dropLayer(o); emit('clean', p); }
    if (p.nr >= first && p.nr <= last) emit('shown', p);
  }
  const byWay = (a, b) => a[0] - b[0];
  const all = [...list.sort(byWay), ...ahead.sort(byWay)].map((x) => x[1]);
  if (S.painted && all.length < 8) for (const e of extras) { if (all.length > 12) break; all.push(e.tile ??= { extra: e, page: e.page, full: [e.w, e.h], x: 0, y: 0, w: e.w, h: e.h, key: 0 }); }
  order(all.filter((x) => !(x.failed > 2)));
  watch(list.map((x) => x[1]));
}
/** Fehlt lange etwas Sichtbares und meldet sich der Prozess nicht, obwohl er antwortet, ist die Bestellung verloren. Dann beginnt sie von vorn.
 *  Wer nur langsam zeichnet, antwortet erst nach dem Bild und wird darum nicht gestört. */
let watching = 0, heardAt = 0, recovering = false, missing = [];
function watch(list) {
  missing = list;
  if (!list.length || !S.ready || S.early) { return; }
  watching ||= setTimeout(async () => {
    // Im Hintergrund zeichnet niemand die Liste neu, darum hier noch einmal nachsehen.
    const quiet = () => performance.now() - heardAt > 1200 && missing.some((x) => !x.canvas && !x.l.gone);
    try {
      if (!quiet()) return;
      await ask('ping');
      await new Promise((r) => setTimeout(r, 400));
      if (!quiet()) return;
      recovering = true;
      forgetTiles();
      post({ cmd: 'want', tiles: [] });
      await ask('ping');
      // Alles davor ist beantwortet. Was jetzt noch als unterwegs gilt, kommt nicht mehr.
      for (const f of flying.values()) free.push(f.slot);
      flying.clear();
      performance.mark('pdf-recovered');
    } catch { /* Prozess weg, dafür gibt es eine eigene Meldung */ } finally { recovering = false; watching = 0; soon(); }
  }, 1500);
}

/** Eine Seite hat sich geändert. Das alte Bild bleibt, bis das neue da ist. */
export function redraw(p) { const l = p.layers?.at(-1); if (l) l.old = true; soon(); }

// ---- Leiste

export function button(name, key, act, into) {
  const b = document.createElement('button');
  b.type = 'button'; b.className = 'tool'; b.dataset.name = name;
  b.append(icon(name));
  b.title = b.ariaLabel = t(key);
  b.addEventListener('click', act);
  into?.append(b);
  return b;
}
let field, count, percent, fitButton;
function buildBar() {
  bar.ariaLabel = t('pdf.tools');
  button('side', 'pdf.pages', () => part('side').then((m) => { m.toggle(); if (!m.told.done) { m.told.done = true; part('edit').then((e) => e.pagesTool?.(m)); } }), $('left')).setAttribute('aria-expanded', 'false');
  field = document.createElement('input');
  field.id = 'page'; field.inputMode = 'numeric'; field.autocomplete = 'off'; field.ariaLabel = t('pdf.page');
  const go = () => { const n = parseInt(field.value, 10); if (n > 0) goTo(n - 1); showPage(); };
  field.addEventListener('focus', () => field.select());
  field.addEventListener('keydown', (e) => { if (e.key === 'Enter') { go(); scroller.focus(); } else if (e.key === 'Escape') { showPage(); scroller.focus(); } });
  field.addEventListener('blur', showPage);
  count = document.createElement('span'); count.id = 'count';
  const pages = document.createElement('label'); pages.id = 'pages'; pages.append(field, count);
  $('left').append(pages);
  button('minus', 'pdf.out', () => step(-1), $('middle'));
  percent = document.createElement('button'); percent.id = 'percent'; percent.type = 'button'; percent.addEventListener('click', () => setZoom(1));
  $('middle').append(percent);
  button('plus', 'pdf.in', () => step(1), $('middle'));
  fitButton = button('width', 'pdf.fit.width', () => setZoom(0, S.fit === 'width' ? 'page' : 'width'), $('middle'));
  button('turn', 'pdf.turn', () => turn(S.turn + 1), $('middle'));
}
function showPage() {
  if (!field) return;
  if (document.activeElement !== field) field.value = S.pages.length ? S.current + 1 : '';
  field.style.width = `${Math.max(2, String(S.pages.length).length) + 1.6}ch`;
  count.textContent = S.pages.length ? t('pdf.page.of', { n: S.pages.length }) : '';
}
let toldZoom = 0;
function showZoom() {
  const n = Math.round(S.zoom * 100);
  if (percent) {
    percent.textContent = `${n} %`; percent.title = percent.ariaLabel = t('pdf.percent', { n });
    const next = S.fit === 'width' ? 'page' : 'width';
    fitButton.replaceChildren(icon(next));
    fitButton.title = fitButton.ariaLabel = t(`pdf.fit.${next}`);
  }
  if (n !== toldZoom) { post({ cmd: 'zoomed', percent: n, quiet: !toldZoom || !!S.fit }); toldZoom = n; }
}

export async function turn(to) {
  const i = S.current;
  S.turn = ((to % 4) + 4) % 4;
  forgetTiles();
  const { sizes } = await ask('turn', { turn: S.turn });
  resize(sizes);
  for (const p of [...mounted]) unmount(p);
  if (S.fit) S.zoom = 0;
  S.zoom ? layout() : setZoom(0, S.fit);
  goTo(i);
  emit('moved');
  soon();
}
export function resize(sizes) { sizes.forEach(([w, h], i) => { const p = S.pages[i]; if (p) { p.w = w || 595; p.h = h || 842; } }); }
export function relayout() { S.pages.forEach((p, i) => { p.nr = i; }); layout(); showPage(); soon(); }

// ---- Meldungen

const notice = $('notice');
/** `long`: bleibt stehen, bis etwas anderes kommt. */
export function say(text, long = false) { const e = $('say'); e.textContent = text; e.classList.toggle('on', !!text); clearTimeout(say.t); if (!long) say.t = setTimeout(() => e.classList.remove('on'), 5000); }
function tell(title, text, buttons = []) {
  const h = document.createElement('h1'), p = document.createElement('p'), row = document.createElement('div');
  h.textContent = title; p.textContent = text ?? '';
  row.className = 'row';
  buttons.forEach(([label, act], i) => { const b = document.createElement('button'); b.type = 'button'; b.className = i ? 'quiet' : 'main'; b.textContent = label; b.addEventListener('click', act); row.append(b); });
  notice.replaceChildren(h, ...(text ? [p] : []), ...(buttons.length ? [row] : []));
  notice.hidden = false;
}
function clearNotice() { notice.hidden = true; notice.replaceChildren(); }
const edited = () => S.edited?.() ?? !!S.boot?.steps?.length;
export const builtin = () => { const go = () => { window.onbeforeunload = null; post({ cmd: 'builtin', edited: edited() }); }; if (S.ready && S.hold) S.hold(go); else go(); };
export function restart() {
  dropAsks();
  flying.clear(); sent = '';
  free = Array.from({ length: memory ? memory.byteLength / SLOT : 0 }, (_, i) => i).reverse();
  generation++;
  for (const p of S.pages) for (const l of p.layers ?? []) for (const x of l.tiles.values()) x.key = 0;
  for (const e of extras) e.tile = null;
  S.ready = false;
  post({ cmd: 'restart', ops: S.ops?.() ?? S.boot.steps?.flat() ?? [], turn: S.turn });
}
function password(again) {
  const form = document.createElement('form'), h = document.createElement('h1'), label = document.createElement('label'), input = document.createElement('input'), err = document.createElement('p'), b = document.createElement('button');
  h.textContent = t('pdf.locked');
  label.textContent = t('pdf.password');
  input.type = 'password'; input.autocomplete = 'off'; input.id = 'password'; label.htmlFor = 'password';
  err.className = 'error'; err.id = 'wrong'; err.textContent = again ? t('pdf.wrong') : '';
  input.setAttribute('aria-describedby', 'wrong'); input.ariaInvalid = String(!!again);
  b.className = 'main'; b.textContent = t('pdf.unlock');
  form.append(h, label, input, err, b);
  form.addEventListener('submit', (e) => { e.preventDefault(); if (input.value) { b.disabled = true; post({ cmd: 'password', text: input.value }); } else input.focus(); });
  notice.replaceChildren(form);
  notice.hidden = false;
  input.focus();
}

// ---- Teile nachladen

const parts = new Map();
export function part(name) {
  if (!parts.has(name)) parts.set(name, import(`/pdf/${name}.js`));
  return parts.get(name);
}
let more = false;
function later() {
  if (more) return;
  more = true;
  setTimeout(() => { part('read'); part('edit'); }, 30);
}

// ---- Nachrichten

/** Eine Datei von diesem PC heißt wie sie selbst, ein PDF aus dem Netz so, wie es sich nennt. */
const titled = () => (!S.boot.local && S.title) || S.boot.name;
function opened(m) {
  performance.mark('pdf-open');
  clearNotice();
  const fresh = !S.pages.length;
  Object.assign(S, { ready: true, early: m.early, signed: m.signed, form: m.form, title: m.title });
  if (m.count !== S.pages.length) { for (const p of [...mounted]) unmount(p); S.pages = Array.from({ length: m.count }, (_, nr) => ({ nr, w: m.rest[0], h: m.rest[1], el: null, layers: [] })); S.told = false; }
  resize(m.sizes);
  document.title = titled();
  if (fresh) {
    const was = S.boot.place;
    if (was) S.fit = was.fit ?? null;
    S.zoom = 0;
    setZoom(was && !was.fit ? was.zoom : 0, was ? was.fit ?? null : 'auto');
    if (was && m.count > was.page) goTo(was.page, was.y); else { const to = /#.*\bpage=(\d+)/.exec(S.boot.url); if (to) goTo(to[1] - 1); }
  } else { layout(); for (const p of mounted) redraw(p); }
  emit('opened');
  draw();
}
const events = {
  boot(m) {
    performance.mark('pdf-hello');
    S.boot = m;
    setLanguage(m.language ?? 'auto', m.system);
    if (m.theme && m.theme !== 'auto' && m.theme !== 'system') document.documentElement.dataset.theme = m.theme;
    document.title = m.name;
    if (m.place) { S.dark = !!m.place.dark; S.turn = 0; sheet.classList.toggle('dark', S.dark); }
    buildBar(); showZoom(); showPage();
    scroller.ariaLabel = m.name;
    scroller.focus({ preventScroll: true });
    if (m.lost) {
      let path = m.url.replace(/^file:\/\/\/?/, '').replaceAll('/', '\\');
      try { path = decodeURIComponent(path); } catch { /* dann eben so */ }
      return tell(t('pdf.lost', { name: m.name }), t('pdf.lost.t', { path }), [[t('pdf.pick'), () => post({ cmd: 'pick' })], [t('pdf.again'), () => post({ cmd: 'retry' })]]);
    }
    // Eine Datei von der Platte ist sofort da, eine Meldung würde nur blitzen.
    setTimeout(() => { if (!S.pages.length && notice.hidden) tell(t('pdf.loading')); }, m.local ? 600 : 250);
  },
  open: (m) => { opened(m); if (S.boot.place?.turn && !S.turned) { S.turned = true; turn(S.boot.place.turn); } },
  sizes(m) {
    // Weichen Seiten von der ersten ab, verschiebt sich alles. Die Stelle bleibt.
    const i = at(scroller.scrollTop), inside = scroller.scrollTop - topOf(i);
    resize(m.sizes);
    layout();
    scroller.scrollTop = topOf(i) + inside;
    soon();
  },
  tile(m) { heardAt = performance.now(); came(m.k, m.ok); soon(); },
  drop(m) { heardAt = performance.now(); for (const k of m.k) came(k, null); soon(); },
  loading(m) { if (!S.pages.length) tell(t('pdf.loading.n', { n: (m.have / 1e6).toLocaleString(document.documentElement.lang, { maximumFractionDigits: 1 }) })); },
  cut() { say(t('pdf.cut')); },
  password: (m) => password(m.again),
  failed(m) {
    S.ready = false;
    const key = m.why === 'net' ? 'net' : 'broken';
    tell(t(`pdf.${key}`), t(`pdf.${key}.t`), [[t('pdf.builtin'), builtin]]);
  },
  crashed() { S.ready = false; dropAsks(); tell(t('pdf.crashed'), t(edited() ? 'pdf.crashed.t' : 'pdf.crashed.plain'), [[t('pdf.again'), restart], [t('pdf.builtin'), builtin]]); },
  stale(m) {
    if (!m.stop) return say(`${t('pdf.stale')}. ${t('pdf.stale.t')}`, true);
    // Zum Speichern gibt es nichts mehr, also auch nichts zu fragen.
    S.ready = false; dropAsks(); tell(t('pdf.stale'), t('pdf.stale.t'), [[t('pdf.reload'), () => { window.onbeforeunload = null; post({ cmd: 'leave', why: 'reload' }); }]]);
  },
  woken: () => restart(),
  gone: () => { setLanguage('auto', navigator.language); tell(t('pdf.gone'), t('pdf.gone.t')); },
  zoom(m) { step(m.delta); },
  press: (m) => Promise.all([part('read'), part('edit'), part('sign')]).then(() => document.querySelector(`#bar [data-name="${m.what}"]:not(:disabled)`)?.click()),
  print: () => part('read').then((r) => r.print()),
  find: (m) => part('read').then((r) => r.find(m)),
  jump: (m) => part('read').then((r) => r.jump(m.text)),
  found: (m) => emit('found', m),
  raw: (m) => emit('raw', m), 
  saved(m) { if (m.moved) { S.boot.name = m.name; S.boot.local = true; document.title = titled(); scroller.ariaLabel = m.name; } emit('saved', m); }, file: (m) => emit('file', m),
  leave: (m) => part('edit').then((e) => e.leave(m.why)),
};
app.addEventListener('message', ({ data: m }) => {
  if (m.id !== undefined) { const a = open.get(m.id); open.delete(m.id); if (a) m.err ? a.no(new Error(m.err)) : a.yes(m.ok); return; }
  events[m.ev]?.(m);
});
app.addEventListener('sharedbufferreceived', (e) => {
  memory = e.getBuffer();
  free = Array.from({ length: memory.byteLength / SLOT }, (_, i) => i).reverse();
  soon();
});

// Ein PDF auf die Seiten ziehen öffnet es daneben. Den Pfad liest Pellucid, hier kommt er nicht an.
document.addEventListener('dragover', (e) => { if (e.dataTransfer?.types.includes('Files')) { e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; } });
document.addEventListener('drop', (e) => { if (e.dataTransfer?.files.length) { e.preventDefault(); app.postMessageWithAdditionalObjects({ cmd: 'dropped' }, e.dataTransfer.files); } });
document.addEventListener('pointerdown', () => document.body.classList.remove('keys'), { passive: true });
let wasWide = 0;
scroller.addEventListener('scroll', () => { if (scroller.clientWidth === wasWide) aside(); soon(); }, { passive: true });
scroller.addEventListener('wheel', (e) => {
  if (!e.ctrlKey) return;
  e.preventDefault();
  const box = scroller.getBoundingClientRect();
  setZoom(S.zoom * Math.exp(-Math.max(-60, Math.min(60, e.deltaY)) * .0035), null, e.clientX - box.left, e.clientY - box.top);
}, { passive: false });
new ResizeObserver(() => { if (!S.pages.length) return; const was = S.zoom; if (S.fit) setZoom(0, S.fit); if (S.zoom === was) { layout(); center(); } wasWide = scroller.clientWidth; soon(); }).observe(scroller);
matchMedia(`(resolution: ${devicePixelRatio}dppx)`).addEventListener('change', () => { layout(); soon(); });
document.addEventListener('keydown', (e) => {
  if (e.key === 'Tab') document.body.classList.add('keys');
  if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement) return;
  if (e.key === 'Home' && !e.shiftKey) goTo(0, 0);
  else if (e.key === 'ArrowRight' && e.target === scroller && scroller.scrollWidth <= scroller.clientWidth) goTo(S.current + 1);
  else if (e.key === 'ArrowLeft' && e.target === scroller && scroller.scrollWidth <= scroller.clientWidth) goTo(S.current - 1);
  else return;
  e.preventDefault();
});
performance.mark('pdf-boot');
post({ cmd: 'boot' });
