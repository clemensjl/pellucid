// Zwei Seiten nebeneinander: Plätze in der Seitenfläche, Zeichen für die aktive, Teiler, Vorschau beim Ziehen.
// Die Webseiten selbst legt `split.rs` an ihren Platz, mit denselben Maßen.
import { call, on } from '../ipc.js';
import { t } from '../i18n.js';
import { state, activeTab } from './state.js';
import { siteIcon } from './icons.js';
import { open } from './float.js';
import { chip as note } from './address.js';
import { titleOf } from './tabs.js';

const GAP = 10, NARROW = 320, EDGE = 3;
const main = document.getElementById('main');
const seats = new Map(); // Tab → Platz für seine interne Seite oder sein Standbild
const recent = [];       // zuletzt benutzte Tabs, neueste zuerst
let frame = null;        // {box, marks, grip}
let landing = null;      // {side, el} solange ein Tab über dem Rand hängt

export const pairOf = (id) => state.split.find((p) => p.left === id || p.right === id);
export const partner = (id) => { const p = pairOf(id); return p && (p.left === id ? p.right : p.left); };
/** Breite der linken und Anfang der rechten Seite in CSS-Pixeln, oder `null`, wenn zwei nicht hinpassen. */
function cut(share) {
  const s = devicePixelRatio, gap = Math.round(GAP * s), narrow = Math.round(NARROW * s), all = Math.round(main.clientWidth * s) - gap;
  if (all < 2 * narrow) return null;
  const left = Math.max(narrow, Math.min(all - narrow, Math.round(all * share)));
  return { left: left / s, right: (left + gap) / s, all: main.clientWidth };
}
export const fits = () => !!cut(.5);
/** Tabs, deren Seiten zu sehen sind. */
export function visible() {
  const p = pairOf(state.active);
  return p && !landing && !state.win.page_fullscreen && fits() ? [p.left, p.right] : [state.active];
}

/** Platz dieses Tabs in der Seitenfläche. */
export function seat(id) {
  let el = seats.get(id);
  if (!el) {
    el = document.createElement('div');
    el.className = 'seat';
    el.dataset.tab = id;
    // Ein Klick in die andere Seite macht sie zur aktiven, bevor sie etwas auslöst.
    const wake = () => {
      if (state.active === id || !visible().includes(id)) return;
      call('split.focus', { tab: id });
      state.active = id;
      dispatchEvent(new Event('tab-change'));
    };
    el.addEventListener('pointerdown', wake, true);
    el.addEventListener('focusin', wake);
    seats.set(id, el);
    main.append(el);
    layout();
  }
  return el;
}

function build() {
  const box = document.createElement('div'), grip = document.createElement('div');
  box.id = 'split';
  const marks = ['left', 'right'].map(() => { const m = document.createElement('i'); m.className = 'split-mark'; return m; });
  grip.className = 'split-grip';
  grip.role = 'separator';
  grip.tabIndex = 0;
  grip.ariaOrientation = 'vertical';
  grip.ariaLabel = t('split.grip');
  grip.onkeydown = (e) => {
    const p = pairOf(state.active), step = e.shiftKey ? .1 : .02;
    const to = { ArrowLeft: p.share - step, ArrowRight: p.share + step, Home: .05, End: .95, Enter: .5 }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    // Vom Sichtbaren aus, sonst liefe die Taste an der schmalsten Seite ins Leere.
    const all = main.clientWidth - GAP;
    p.share = Math.max(NARROW / all, Math.min(1 - NARROW / all, to));
    call('split.share', { share: p.share });
    layout();
  };
  box.append(...marks, grip);
  main.append(box);
  frame = { box, marks, grip };
}

export function layout() {
  const ids = visible(), p = ids.length > 1 ? pairOf(state.active) : null, at = p && cut(p.share), free = landing && cut(.5);
  if (p && !frame) build();
  if (frame) frame.box.hidden = !at;
  for (const [id, el] of seats) {
    el.hidden = !ids.includes(id);
    const to = at ?? free, right = at ? p.right === id : landing?.side === 'left';
    el.style.inset = !to ? '' : right ? `${EDGE}px 0 0 ${to.right}px` : `${EDGE}px ${to.all - to.left}px 0 0`;
  }
  if (!at) return;
  const [l, r] = frame.marks;
  l.style.width = `${at.left}px`;
  r.style.left = `${at.right}px`;
  l.classList.toggle('on', p.left === state.active);
  r.classList.toggle('on', p.right === state.active);
  frame.grip.style.left = `${at.left}px`;
  frame.grip.ariaValueNow = Math.round((at.left / (at.all - GAP)) * 100);
}
export function draw() {
  const open = new Set(state.tabs.map((x) => x.id));
  for (const [id, el] of seats) if (!open.has(id)) { el.remove(); seats.delete(id); }
  if (recent[0] !== state.active) recent.unshift(state.active);
  for (let i = recent.length; --i > 0;) if (recent.indexOf(recent[i]) < i || !open.has(recent[i])) recent.splice(i, 1);
  layout();
}
on('split.share', (d) => {
  const p = state.split.find((x) => x.left === d.left);
  if (!p) return;
  p.share = d.share;
  frame?.box.classList.toggle('dragging', d.dragging);
  layout();
});

// ---- Öffnen und Lösen

export const items = (tab) => (pairOf(tab.id)
  ? [{ id: 'swap', label: t('split.swap'), icon: 'swap' }, { id: 'part', label: t('split.part') }]
  : [{ id: 'beside', label: t(tab.id === state.active ? 'split.open' : 'split.beside'), icon: 'split', hint: tab.id === state.active ? `${t('key.ctrl')}+${t('key.shift')}+D` : '' }]);
export const acts = (tab, at, focusFirst) => ({
  swap: () => call('split.swap', { tab: tab.id }),
  part: () => call('split.close', { tab: tab.id }),
  beside: () => (tab.id === state.active ? setTimeout(() => choose(at, focusFirst), 30) : beside(tab.id)),
});
export function beside(id) {
  call('split.open', { tab: id, beside: state.active, side: 'right' });
  if (!fits()) note('split', { icon: 'split', text: t('split.narrow'), ttl: 4000, action: () => note('split') });
}
/** Welcher Tab soll daneben? */
function choose(at, focusFirst) {
  const others = recent.filter((id) => id !== state.active && !pairOf(id)).map((id) => state.tabs.find((x) => x.id === id));
  for (const x of state.tabs) if (x.id !== state.active && !others.includes(x) && !pairOf(x.id)) others.push(x);
  open('menu', {
    at, w: 300, h: 460,
    onPick: ({ id }) => (id === 'new' ? call('tab.new', { background: true }).then(beside) : beside(+id)),
    data: { focusFirst, items: [
      { id: 'new', label: t('split.new'), icon: 'plus' }, ...(others.length ? [{ sep: true }] : []),
      ...others.slice(0, 9).map((x) => ({ id: String(x.id), label: titleOf(x), url: x.url })),
    ] },
  });
}
/** Das Kürzel: ohne Paar die Auswahl, mit Paar seine Möglichkeiten. */
export function shortcut() {
  const tab = activeTab(), r = main.getBoundingClientRect(), at = { x: r.left + r.width / 2 - 150, y: r.top + 12 };
  if (!pairOf(tab.id)) return choose(at, true);
  open('menu', {
    at, w: 300, h: 300,
    onPick: ({ id }) => ({ ...acts(tab), half: () => call('split.share', { share: .5 }) })[id]?.(),
    data: { focusFirst: true, items: [items(tab)[0], { id: 'half', label: t('split.half'), icon: 'split' }, items(tab)[1]] },
  });
}

// ---- Vorschau, während ein Tab an den Rand gezogen wird

/** Seite, auf der ein Tab an dieser Stelle landen würde. */
export function side(x, y) {
  const r = main.getBoundingClientRect();
  if (y < r.top + 12 || y > innerHeight || x < r.left || x > r.right || !fits()) return null;
  return x < r.left + r.width * .3 ? 'left' : x > r.right - r.width * .3 ? 'right' : null;
}
/** Neben wem er dort steht. */
export function neighbour(tab, before, where) {
  const p = before !== tab && pairOf(before);
  if (p) return where === 'right' ? p.left : p.right;
  if (before !== tab) return before;
  return recent.find((id) => id !== tab && !pairOf(id)) ?? state.tabs.find((x) => x.id !== tab && !pairOf(x.id))?.id;
}
export function preview(tab, where) {
  if ((landing?.side ?? null) === where) return;
  landing?.el.remove();
  landing = null;
  if (where) {
    const el = document.createElement('div'), name = document.createElement('span'), at = cut(.5);
    el.className = `landing ${where}`;
    el.style.width = `${where === 'left' ? at.left : at.all - at.right}px`;
    name.textContent = titleOf(tab);
    el.append(siteIcon(tab.favicon, tab.url), name);
    main.append(el);
    landing = { side: where, el };
  }
  layout();
}
