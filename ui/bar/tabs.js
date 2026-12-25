// Tab-Leiste. Breite steht im Layout, jede Bewegung läuft nur über transform.
import { call } from '../ipc.js';
import { t } from '../i18n.js';
import { state } from './state.js';
import { icon, siteIcon, hostOf } from './icons.js';
import { open } from './float.js';

const MAX = 224, MIN = 40, PIN = 40, NEW = 36, FREE = 44, LEFT = 6;
const strip = document.getElementById('strip');
const run = document.getElementById('run');
const lit = document.getElementById('lit');
const add = document.getElementById('new');
const bar = document.getElementById('tabs');
const els = new Map();
let width = MAX;       // Breite eines normalen Tabs
let held = null;       // {el, id, x, ...} beim Ziehen
let limit = 0;         // nach dem Schließen gemerkte Breite, bis die Maus weggeht
let seen = 0;          // aktiver Tab, der zuletzt ins Bild geholt wurde
let shownX = NaN;
let count = 0;

export const titleOf = (tab) => {
  const inner = /^pellucid:(\w+)/.exec(tab.url)?.[1];
  return inner ? t(`tab.${inner}`) : tab.title || hostOf(tab.url) || tab.url;
};

function create(tab) {
  const el = document.createElement('div');
  el.className = document.body.classList.contains('still') ? 'tab' : 'tab born';
  el.role = 'tab';
  el.dataset.id = tab.id;
  const face = document.createElement('div');
  face.className = 'face-in';
  const pic = document.createElement('span');
  pic.className = 'tab-icon';
  const title = document.createElement('span');
  title.className = 'tab-title';
  const button = (cls, name) => {
    const b = document.createElement('button');
    b.className = `tab-btn ${cls}`;
    b.tabIndex = -1;
    if (name) b.append(icon(name));
    return b;
  };
  const sound = button('tab-sound'), x = button('tab-close', 'close');
  x.setAttribute('aria-label', t('tab.close'));
  face.append(pic, title, sound, x);
  el.append(face);
  el.parts = { pic, title, sound, x };
  el.addEventListener('animationend', (e) => e.target === face && el.classList.remove('born'));
  els.set(tab.id, el);
  return el;
}

const set = (el, key, value, write) => {
  el.was ??= {};
  if (el.was[key] === value) return;
  el.was[key] = value;
  write(value);
};

function paint(el, tab) {
  const { pic, title, sound } = el.parts;
  const on = tab.id === state.active;
  const text = titleOf(tab);
  set(el, 'text', text, () => { title.textContent = text; });
  set(el, 'tip', `${text}\n${hostOf(tab.url)}`, (v) => { el.title = v.trim(); });
  set(el, 'pic', `${tab.favicon}|${tab.url.startsWith('pellucid:') ? tab.url : hostOf(tab.url)}`, () => pic.replaceChildren(siteIcon(tab.favicon, tab.url)));
  set(el, 'on', on, () => { el.classList.toggle('on', on); el.ariaSelected = on; el.tabIndex = on ? 0 : -1; });
  const noisy = tab.muted ? 'muted' : tab.audible ? 'sound' : '';
  set(el, 'noisy', noisy, () => {
    el.classList.toggle('noisy', !!noisy);
    if (noisy) sound.replaceChildren(icon(noisy));
    sound.setAttribute('aria-label', t(tab.muted ? 'tab.unmute' : 'tab.mute'));
  });
  for (const key of ['loading', 'pinned', 'asleep']) set(el, key, tab[key], (v) => el.classList.toggle(key, v));
  set(el, 'label', tab.asleep ? `${text}, ${t('tab.asleep')}` : text, (v) => { el.ariaLabel = v; });
}

/** Wie viel Platz es höchstens gibt. Rechts bleibt immer eine Fläche zum Ziehen des Fensters frei. */
const room = () => Math.max(120, innerWidth - LEFT - NEW - FREE - state.win.buttons.w);
const pins = () => state.tabs.filter((x) => x.pinned).length;
const slot = (i, p = pins()) => (i < p ? i * PIN : p * PIN + (i - p) * width);

export function layout() {
  const n = state.tabs.length, p = pins();
  const space = Math.min(room(), limit || Infinity);
  width = n > p ? Math.max(MIN, Math.min(MAX, Math.floor((space - p * PIN) / (n - p)))) : MAX;
  const total = slot(n, p), shown = Math.min(total, room());
  bar.classList.toggle('tight', width < 72);
  bar.classList.toggle('small', width < 140);
  strip.classList.toggle('over', total > shown);
  strip.style.width = `${shown}px`;
  run.style.width = `${total}px`;
  state.tabs.forEach((tab, i) => {
    const el = els.get(tab.id);
    const w = tab.pinned ? PIN : width;
    set(el, 'w', w, () => { el.style.width = `${w}px`; });
    set(el, 'last', i === n - 1, (v) => el.classList.toggle('last', v));
    if (tab.id === state.active) set(lit, 'w', w, () => { lit.style.width = `${w - 4}px`; });
    if (held?.id === tab.id) return;
    const x = slot(i, p);
    set(el, 'x', x, () => { el.style.transform = `translateX(${x}px)`; });
    if (tab.id === state.active) set(lit, 'x', x, () => { lit.style.transform = `translateX(${x}px)`; });
  });
  // Der Plus-Knopf sitzt im Layout schon am Ziel und gleitet nur optisch nach.
  if (shownX !== shown) {
    if (!Number.isNaN(shownX) && !document.body.classList.contains('still')) {
      add.animate([{ transform: `translateX(${shownX - shown}px)` }, { transform: 'none' }], { duration: matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 200, easing: 'cubic-bezier(.2, .8, .2, 1)' });
    }
    shownX = shown;
  }
  if (seen !== state.active) { seen = state.active; reveal(); }
  fades();
}

export function draw() {
  const ids = new Set(state.tabs.map((x) => x.id));
  for (const [id, el] of els) {
    if (ids.has(id)) continue;
    els.delete(id);
    el.classList.add('gone');
    setTimeout(() => el.remove(), 100);
  }
  if (state.tabs.length > count) limit = 0;
  count = state.tabs.length;
  let before = lit;
  for (const tab of state.tabs) {
    const el = els.get(tab.id) ?? create(tab);
    // Reihenfolge im Dokument folgt den Tabs, damit Vorlesen und Trennlinien stimmen.
    // moveBefore hält dabei laufende Bewegungen und den Fokus.
    if (!el.isConnected) before.after(el);
    else if (before.nextElementSibling !== el) run.moveBefore(el, before.nextElementSibling);
    before = el;
    paint(el, tab);
  }
  layout();
}
export function drawOne(tab) {
  const el = els.get(tab.id);
  if (el) paint(el, tab);
}

function reveal() {
  if (!strip.classList.contains('over')) return;
  const i = state.tabs.findIndex((x) => x.id === state.active);
  const x = slot(i), view = strip.clientWidth;
  const to = Math.max(x + width + MIN - view, Math.min(x - MIN, strip.scrollLeft));
  if (to !== strip.scrollLeft) strip.scrollTo({ left: to, behavior: document.body.classList.contains('still') ? 'instant' : 'smooth' });
}
function fades() {
  if (!strip.classList.contains('over')) return;
  const left = strip.scrollLeft, right = run.offsetWidth - strip.clientWidth - left;
  strip.style.setProperty('--fade-l', left > 1 ? '20px' : '0px');
  strip.style.setProperty('--fade-r', right > 1 ? '20px' : '0px');
}
strip.addEventListener('scroll', fades, { passive: true });
strip.addEventListener('wheel', (e) => { if (strip.classList.contains('over')) strip.scrollLeft += e.deltaY || e.deltaX; }, { passive: true });

// ---- Auswählen und Schließen

/** Sofort zeigen, dann erst fragen. */
export function select(id) {
  if (state.active === id) return;
  call('tab.select', { id });
  state.active = id;
  dispatchEvent(new Event('tab-change'));
}
export function closeTab(id, byMouse = false) {
  const i = state.tabs.findIndex((x) => x.id === id);
  if (i < 0) return;
  if (byMouse && state.tabs.length > 1) {
    // Wie in Chrome: Die Knöpfe bleiben unter der Maus stehen, bis sie die Leiste verlässt.
    const p = pins();
    limit = i === state.tabs.length - 1 ? slot(i + 1, p) : slot(state.tabs.length - 1, p);
  }
  call('tab.close', { id });
  if (state.tabs.length < 2) return;
  if (state.active === id) return;
  state.tabs = state.tabs.filter((x) => x.id !== id);
  draw();
}
bar.addEventListener('pointerleave', () => { if (limit) { limit = 0; layout(); } });

const tabAt = (e) => {
  const el = e.target.closest?.('.tab');
  return el && state.tabs.find((x) => x.id === +el.dataset.id);
};
run.addEventListener('click', (e) => {
  const tab = tabAt(e);
  if (!tab) return;
  if (e.target.closest('.tab-close')) closeTab(tab.id, true);
  else if (e.target.closest('.tab-sound')) call('tab.mute', { id: tab.id, on: !tab.muted });
});
run.addEventListener('mousedown', (e) => { if (e.button === 1) e.preventDefault(); });
run.addEventListener('auxclick', (e) => { const tab = tabAt(e); if (e.button === 1 && tab) closeTab(tab.id, true); });

// ---- Ziehen: Der Tab hängt 1:1 an der Maus, die anderen machen Platz.

run.addEventListener('pointerdown', (e) => {
  const tab = tabAt(e);
  if (!tab || e.button !== 0 || held || e.target.closest('.tab-btn')) return;
  select(tab.id);
  const el = els.get(tab.id);
  const i = state.tabs.indexOf(state.tabs.find((x) => x.id === tab.id));
  held = { id: tab.id, el, from: i, start: slot(i), x: slot(i), px: e.clientX, now: e.clientX, scroll: strip.scrollLeft, live: false };
  run.setPointerCapture(e.pointerId);
});
run.addEventListener('pointermove', (e) => {
  if (!held) return;
  held.now = e.clientX;
  if (!held.live) {
    if (Math.abs(e.clientX - held.px) < 5 || state.tabs.length < 2) return;
    held.live = true;
    bar.classList.remove('settling');
    bar.classList.add('dragging');
    held.el.classList.add('held');
    follow();
  }
});
function follow() {
  if (!held?.live) return;
  const tab = state.tabs.find((x) => x.id === held.id);
  if (!tab) return drop();
  if (strip.classList.contains('over')) {
    const r = strip.getBoundingClientRect();
    if (held.now < r.left + 36) strip.scrollLeft -= 9;
    else if (held.now > r.right - 36) strip.scrollLeft += 9;
  }
  const p = pins(), n = state.tabs.length;
  const lo = tab.pinned ? 0 : p, hi = tab.pinned ? p - 1 : n - 1;
  const min = slot(lo), max = slot(hi), w = tab.pinned ? PIN : width;
  let x = held.start + held.now - held.px + strip.scrollLeft - held.scroll;
  const over = x < min ? x - min : x > max ? x - max : 0;
  if (over) x = (over < 0 ? min : max) + (over * 40 * .55) / (40 + .55 * Math.abs(over));
  held.x = x;
  held.el.style.transform = lit.style.transform = `translateX(${x}px)`;
  held.el.was.x = lit.was.x = x;
  const to = Math.max(lo, Math.min(hi, lo + Math.round((x - min) / w)));
  const at = state.tabs.indexOf(tab);
  if (to !== at) {
    state.tabs.splice(at, 1);
    state.tabs.splice(to, 0, tab);
    layout();
  }
  held.frame = requestAnimationFrame(follow);
}
function drop() {
  const h = held;
  held = null;
  if (!h?.live) return;
  cancelAnimationFrame(h.frame);
  bar.classList.replace('dragging', 'settling');
  setTimeout(() => { h.el.classList.remove('held'); if (!held) bar.classList.remove('settling'); }, 360);
  const index = state.tabs.findIndex((x) => x.id === h.id);
  if (index >= 0 && index !== h.from) call('tab.move', { id: h.id, index });
  draw();
}
run.addEventListener('pointerup', drop);
run.addEventListener('pointercancel', drop);
run.addEventListener('lostpointercapture', drop);
/** Während des Ziehens gilt die Reihenfolge unter der Maus, nicht die der App. */
export function merge(tabs) {
  if (!held?.live) return tabs;
  const order = new Map(state.tabs.map((x, i) => [x.id, i]));
  return tabs.toSorted((a, b) => (order.get(a.id) ?? 1e6) - (order.get(b.id) ?? 1e6));
}

// ---- Menü und Tastatur

function menuFor(tab, at, focusFirst) {
  const i = state.tabs.indexOf(tab);
  const others = state.tabs.filter((x) => x.id !== tab.id && !x.pinned);
  const right = state.tabs.slice(i + 1).filter((x) => !x.pinned);
  open('menu', {
    at, w: 284, h: 420, onPick: ({ id }) => ({
      reload: () => call('nav.reload', { id: tab.id }),
      copy: () => call('tab.duplicate', { id: tab.id }),
      pin: () => call('tab.pin', { id: tab.id, on: !tab.pinned }),
      mini: () => call('mini.open', { id: tab.id }),
      mute: () => call('tab.mute', { id: tab.id, on: !tab.muted }),
      close: () => closeTab(tab.id),
      others: () => others.forEach((x) => call('tab.close', { id: x.id })),
      right: () => right.forEach((x) => call('tab.close', { id: x.id })),
      reopen: () => call('tab.reopen'),
    })[id]?.(),
    data: { focusFirst, items: [
      { id: 'reload', label: t('tab.reload'), icon: 'reload', off: tab.url.startsWith('pellucid:') },
      { id: 'copy', label: t('tab.duplicate'), icon: 'copy' },
      { id: 'pin', label: t(tab.pinned ? 'tab.unpin' : 'tab.pin'), icon: 'pin' },
      { id: 'mute', label: t(tab.muted ? 'tab.unmute' : 'tab.mute'), icon: tab.muted ? 'sound' : 'muted', off: tab.url.startsWith('pellucid:') },
      { id: 'mini', label: t('tab.mini'), icon: 'mini', off: tab.url.startsWith('pellucid:') || tab.asleep },
      { sep: true },
      { id: 'close', label: t('tab.close'), icon: 'close', hint: `${t('key.ctrl')}+W` },
      { id: 'others', label: t('tab.others'), off: !others.length },
      { id: 'right', label: t('tab.right'), off: !right.length },
      { sep: true },
      { id: 'reopen', label: t('tab.reopen'), icon: 'undo', hint: `${t('key.ctrl')}+${t('key.shift')}+T` },
    ] },
  });
}
run.addEventListener('contextmenu', (e) => {
  e.preventDefault();
  const tab = tabAt(e);
  if (!tab) return;
  const key = e.button !== 2;
  const r = els.get(tab.id).getBoundingClientRect();
  menuFor(tab, key ? { x: r.left + 8, y: r.bottom } : { x: e.clientX, y: e.clientY }, key);
});
run.addEventListener('keydown', (e) => {
  const tab = tabAt(e);
  if (!tab || e.target !== els.get(tab.id)) return;
  const i = state.tabs.indexOf(tab), n = state.tabs.length;
  const to = { ArrowRight: (i + 1) % n, ArrowLeft: (i + n - 1) % n, Home: 0, End: n - 1 }[e.key];
  if (to !== undefined && e.ctrlKey && e.shiftKey) call('tab.move', { id: tab.id, index: to });
  else if (to !== undefined) focusTab(state.tabs[to].id);
  else if (e.key === 'Enter' || e.key === ' ') select(tab.id);
  else if (e.key === 'Delete') { focusTab(state.tabs[i + 1 < n ? i + 1 : i - 1]?.id); closeTab(tab.id); }
  else return;
  e.preventDefault();
});
/** Pfeiltasten wandern erst, Eingabe wählt: Sonst spränge die Tastatur bei jedem Schritt in die Webseite. */
function focusTab(id) {
  const el = els.get(id);
  if (!el) return;
  for (const o of els.values()) o.tabIndex = -1;
  el.tabIndex = 0;
  el.focus();
}

export function start() {
  add.append(icon('plus'));
  add.title = `${t('tab.new')} (${t('key.ctrl')}+T)`;
  add.ariaLabel = t('tab.new');
  run.ariaLabel = t('tab.list');
  add.onclick = () => call('tab.new');
  document.getElementById('grip').addEventListener('pointerdown', (e) => { if (e.button === 0) call('win.resize_top'); });
}
