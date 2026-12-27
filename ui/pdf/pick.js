// Eine gesetzte Anmerkung anfassen: Rahmen auf der Seite, verschieben, Größe ändern, löschen. Mit Maus, Stift und Tastatur.
import { t, add } from '/i18n.js';
import { S, on, redraw } from '/pdf/pdf.js';
import { apply, may, track, typed, press, make } from '/pdf/edit.js';

add({
  'pdf.mark.kind.highlight': 'Markierung', 'pdf.mark.kind.ink': 'Zeichnung', 'pdf.mark.kind.sign': 'Unterschrift', 'pdf.mark.kind.note': 'Notiz: {text}', 'pdf.mark.note': 'Notiz', 'pdf.delete': 'Löschen',
  'pdf.pick.move': 'Pfeiltasten verschieben.', 'pdf.pick.grow': 'Plus und Minus ändern die Größe.', 'pdf.pick.del': 'Entf löscht.',
}, {
  'pdf.mark.kind.highlight': 'Highlight', 'pdf.mark.kind.ink': 'Drawing', 'pdf.mark.kind.sign': 'Signature', 'pdf.mark.kind.note': 'Note: {text}', 'pdf.mark.note': 'Note', 'pdf.delete': 'Delete',
  'pdf.pick.move': 'Use the arrow keys to move it.', 'pdf.pick.grow': 'Press plus or minus to resize it.', 'pdf.pick.del': 'Press Delete to remove it.',
});

const MOVES = ['ink', 'sign', 'note'], GROWS = ['ink', 'sign'];
let now = null;      // { p, m, el, tag, b, image, veil }, `b` ist der Rahmen, `m.b` der Stand im PDF
let wait = 0, dragged = false;

const px = (e, [x, y, w, h]) => { e.style.left = `${x * S.scale}px`; e.style.top = `${y * S.scale}px`; e.style.width = `${w * S.scale}px`; e.style.height = `${h * S.scale}px`; };
function show() {
  const { p, el, tag, b } = now;
  px(el, b);
  if (now.veil) px(now.veil, now.from);
  // Die Beschriftung bleibt auf der Seite, was darüber hinausragt, schneidet der Browser ab.
  tag.classList.toggle('above', (b[1] + b[3]) * S.scale + 48 > p.h * S.scale);
  tag.classList.toggle('right', b[0] * S.scale + tag.offsetWidth > p.w * S.scale);
}
/** Bild der Anmerkung aus den Kacheln, damit beim Ziehen etwas mitkommt. */
function lift() {
  if (now.image) return;
  const { p, m, el } = now, l = p.layers.at(-1), k = l.w / p.w, [x, y, w, h] = m.b.map((v) => Math.round(v * k));
  const c = now.image = document.createElement('canvas'), g = c.getContext('2d');
  c.width = Math.max(1, w); c.height = Math.max(1, h);
  for (const f of l.tiles.values()) if (f.canvas) g.drawImage(f.canvas, f.x - x, f.y - y);
  now.from = [...m.b];
  now.veil = make('div', 'veil');
  el.before(now.veil); el.prepend(c);
}
/** Das Bild am Rahmen wird nicht mehr gebraucht. Ist das neue Seitenbild noch nicht da, bleibt es bis dahin auf der Seite liegen. */
function settle(keep = false) {
  if (!now?.image) return;
  const { p, image, veil, b } = now;
  now.image = now.veil = null;
  if (!keep) { image.remove(); veil.remove(); return; }
  image.className = 'lifted'; px(image, b);
  p.el.append(image);
  (p.wet ??= []).push(image, veil);
}

export function pick(p, m) {
  drop();
  const el = make('div', 'picked'), name = m.kind === 'note' ? t('pdf.mark.note') : t(`pdf.mark.kind.${m.kind}`), moves = MOVES.includes(m.kind), grows = GROWS.includes(m.kind);
  const tag = make('div', 'tag');
  tag.append(make('span', '', name), press(t('pdf.delete'), 'quiet', () => remove()));
  el.tabIndex = 0; el.role = 'group'; el.ariaLabel = name;
  el.ariaDescription = [moves && t('pdf.pick.move'), grows && t('pdf.pick.grow'), t('pdf.pick.del')].filter(Boolean).join(' ');
  if (grows) el.append(make('i', 'grip'));
  el.append(tag);
  el.classList.toggle('moves', moves);
  now = { p, m, el, tag, b: [...m.b], image: null, veil: null };
  el.addEventListener('pointerdown', (e) => { if (!e.target.closest('button')) grab(e, p, now?.m); });
  el.addEventListener('keydown', keys);
  p.el.append(el);
  show();
  el.focus({ preventScroll: true });
}
/** Ausstehendes Verschieben abschicken. */
export function flush() {
  clearTimeout(wait); wait = 0;
  if (!now) return;
  const { p, m, b } = now, by = [b[0] - m.b[0], b[1] - m.b[1]], k = b[2] / m.b[2];
  if (Math.hypot(...by) < .05 && Math.abs(k - 1) < .002) return;
  const op = { do: 'shift', page: p.nr, index: m.n, at: [m.b[0], m.b[1]], by, k };
  m.b = [...b];
  now.busy = true;
  track((async () => { if (!await may() || !await apply([op], { page: p })) back(p, m, op); })());
}
/** Hat nicht geklappt: Der Rahmen geht dorthin zurück, wo die Anmerkung noch ist. */
function back(p, m, op) {
  m.b = [op.at[0], op.at[1], m.b[2] / op.k, m.b[3] / op.k];
  if (now?.m === m) { now.b = [...m.b]; settle(); show(); }
  redraw(p);
}
export function drop(focus = false) {
  if (!now) return;
  flush();
  const { p, m, el } = now;
  settle(now.busy); now = null;
  el.remove();
  if (focus) p.over?.querySelector(`.mark-at[data-n="${m.n}"]`)?.focus({ preventScroll: true });
}
async function remove() {
  const { p, m } = now;
  now.b = [...m.b];
  now.busy = false;
  drop();
  if (await may()) apply([{ do: 'erase', page: p.nr, index: m.n }], { page: p });
}
const inside = (v, most) => Math.max(0, Math.min(Math.max(0, most), v));
function move(x, y) { const { p, b } = now; lift(); b[0] = inside(x, p.w - b[2]); b[1] = inside(y, p.h - b[3]); show(); }
function grow(k, [x, y, w, h] = now.b) {
  const { p } = now;
  k = Math.min(Math.max(k, 12 / Math.max(w, h)), (p.w - x) / w, (p.h - y) / h);
  lift();
  now.b = [x, y, w * k, h * k];
  show();
}
const later = () => { typed(true); clearTimeout(wait); wait = setTimeout(flush, 500); };
function keys(e) {
  if (e.target !== now?.el && e.key !== 'Escape' || e.altKey) return;
  const { m, b } = now, far = e.shiftKey ? 12 : e.ctrlKey ? .5 : 3;
  const way = { ArrowLeft: [-far, 0], ArrowRight: [far, 0], ArrowUp: [0, -far], ArrowDown: [0, far] }[e.key];
  if (way && MOVES.includes(m.kind)) { move(b[0] + way[0], b[1] + way[1]); later(); }
  else if ((e.key === '+' || e.key === '-') && !e.ctrlKey && GROWS.includes(m.kind)) { grow(e.key === '+' ? 1.1 : 1 / 1.1); later(); }
  else if (e.key === 'Delete' || e.key === 'Backspace') remove();
  else if (e.key === 'Escape' || e.key === 'Enter') drop(true);
  else return;
  e.preventDefault(); e.stopPropagation();
}
/** Ziehen, auch gleich an einer Notiz, die noch keinen Rahmen hat. Ein Klick ohne Bewegung bleibt ein Klick. */
export function grab(e, p, m) {
  dragged = false;
  if (e.button || !m || !MOVES.includes(m.kind)) return;
  const big = !!e.target.closest('.grip'), at = [e.clientX, e.clientY];
  let from = null;
  if (now) e.preventDefault();
  const go = (x) => {
    if (x.pointerId !== e.pointerId) return;
    const dx = x.clientX - at[0], dy = x.clientY - at[1];
    if (!from) {
      if (Math.hypot(dx, dy) < 4) return;
      if (now?.m !== m) pick(p, m);
      flush();
      dragged = true; from = [...now.b];
      now.el.setPointerCapture(e.pointerId);
    }
    if (!now) return end();
    if (big) grow(Math.max((from[2] * S.scale + dx) / (from[2] * S.scale), (from[3] * S.scale + dy) / (from[3] * S.scale)), from); else move(from[0] + dx / S.scale, from[1] + dy / S.scale);
  };
  const end = () => { removeEventListener('pointermove', go); removeEventListener('pointerup', end); removeEventListener('pointercancel', end); if (from) flush(); setTimeout(() => { dragged = false; }); };
  addEventListener('pointermove', go); addEventListener('pointerup', end); addEventListener('pointercancel', end);
}
/** War das gerade ein Ziehen? Dann ist der Klick danach keiner. */
export const wasDrag = () => { const d = dragged; dragged = false; return d; };
export const nudge = (e, p, m) => { if (!e.key.startsWith('Arrow')) return; pick(p, m); keys({ key: e.key, shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, target: now.el, preventDefault() { e.preventDefault(); }, stopPropagation() { e.stopPropagation(); } }); };

document.addEventListener('pointerdown', (e) => { if (now && !now.el.contains(e.target)) drop(); }, true);
on('scaled', () => { if (now) show(); });
on('clean', (p) => { if (now?.p === p && !wait) { settle(); now.busy = false; } });
on('hidden', (p) => { if (now?.p === p) drop(); });
on('moved', () => drop()); on('pages', () => drop());

let fresh = null;
/** Was gerade gesetzt wurde, liegt gleich im Rahmen: So sieht man, dass es noch beweglich ist. */
export const pickNext = (p, kind) => { fresh = { p, kind }; };
on('dressed', (p) => {
  if (fresh?.p === p) { const m = p.marks.findLast((x) => x.kind === fresh.kind); fresh = null; if (m) return pick(p, m); }
  if (now?.p !== p) return;
  const m = p.marks.find((x) => x.n === now.m.n && x.kind === now.m.kind);
  if (!m) { now.b = [...now.m.b]; return drop(); }
  const still = !wait && now.b.every((v, i) => Math.abs(v - now.m.b[i]) < .01);
  now.m = m;
  if (still) { now.b = [...m.b]; show(); }
});
