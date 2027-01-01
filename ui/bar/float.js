// Öffnet schwebende Flächen am auslösenden Knopf und reicht ihre Antworten zurück.
import { call, on } from '../ipc.js';
import { state } from './state.js';

let nr = 0;
let current = null;
let last = { trigger: null, at: 0 };
let skip = null;

/** `at`: Knopf oder {x, y}. `focus: false` lässt die Tastatur in der Leiste (Vorschläge). */
export function open(kind, { at, align = 'start', w, h, data = {}, focus = true, back = 'page', gap = 6, onPick, onClose }) {
  const el = at instanceof Element ? at : null;
  const r = el ? el.getBoundingClientRect() : { left: at.x, right: at.x, bottom: at.y };
  if (current && current.trigger !== el) finish();
  const x = Math.round(Math.max(8, Math.min(align === 'end' ? r.right - w : r.left, innerWidth - w - 8)));
  const y = Math.round(r.bottom + (el ? gap : 0));
  current = { kind, nr: ++nr, trigger: el, onPick, onClose };
  if (focus && el) el.setAttribute('aria-expanded', 'true');
  call('overlay.show', { kind, nr, x, y, w: Math.round(w), h, focus, back, data, origin: Math.round((r.left + r.right) / 2 - x), ui: look() });
}
const look = () => ({ language: state.settings.language, system: state.language, theme: document.documentElement.dataset.theme, private: state.private });
/** Zeichnet eine Fläche einmal unsichtbar, damit das erste Öffnen so schnell ist wie jedes weitere. */
export const warm = (kind, { w, h, data = {} }) => call('overlay.warm', { kind, w, h, data, ui: look() }).catch(() => {});
/** Knopf, der seine Fläche beim zweiten Klick wieder schließt. */
export function toggle(kind, options) {
  const again = skip === options.at;
  skip = null;
  if (current?.trigger === options.at) return close();
  if (again) return;
  open(kind, options);
}
export function post(message) { if (current) call('overlay.post', { nr: current.nr, ...message }); }
export function close() {
  if (!current) return;
  finish();
  call('overlay.hide');
}
export const showing = (kind) => current?.kind === kind;
export const occupied = () => current !== null;

function finish() {
  const c = current;
  current = null;
  if (!c) return;
  c.trigger?.setAttribute('aria-expanded', 'false');
  last = { trigger: c.trigger, at: performance.now() };
  c.onClose?.();
}
on('overlay.closed', (d) => { if (current && d.nr === current.nr) finish(); });
on('overlay.pick', (d) => { if (current && d?.nr === current.nr) current.onPick?.(d); });
// Der Druck auf den Knopf hat die Fläche schon geschlossen; der Klick danach darf sie nicht neu öffnen.
addEventListener('pointerdown', (e) => {
  const b = e.target.closest?.('button');
  skip = b && (current?.trigger === b || (last.trigger === b && performance.now() - last.at < 250)) ? b : null;
}, true);
