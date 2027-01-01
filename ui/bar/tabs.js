// Tab-Leiste. Breite steht im Layout, jede Bewegung läuft nur über transform.
// Ihr Bauplan ist eine Liste von Stücken: Tab, Schild einer Gruppe, Ende einer Gruppe. Beim Ziehen (`drag.js`) ändert sich nur diese Liste.
import { call, on } from '../ipc.js';
import { t } from '../i18n.js';
import { state } from './state.js';
import { icon, siteIcon, hostOf, ownerOf } from './icons.js';
import { open } from './float.js';
import { strip, run, lit, bar, els, set } from './strip.js';
import * as groups from './groups.js';
import * as split from './split.js';
import * as drag from './drag.js';

const PIN = 40;
const MAX = 224, MIN = 40, NEW = 36, FREE = 44, LEFT = 6, CAPS = 132, END = 6;
const READ = 160;      // So breit bleibt der aktive Tab mindestens: Titel und Schließen-Knopf
const LIST = 34;       // Knopf für die Liste aller Tabs, sobald die Titel der anderen kaum noch lesbar sind
const CROWDED = 96;
const EDGE = 26;       // Knopf an jedem Ende einer vollen Leiste
const add = document.getElementById('new'), all = document.getElementById('all'), ends = { l: document.getElementById('prev'), r: document.getElementById('later') };
let width = MAX;       // Breite eines normalen Tabs
let full = false;      // Es passen nicht alle Tabs hinein
let crowded = false;
let total = 0;
let limit = 0;         // nach dem Schließen gemerkte Breite, bis die Maus weggeht
let seen = '';         // aktiver Tab, wie er zuletzt ins Bild geholt wurde
let shownX = NaN;
let count = 0;

export const titleOf = (tab) => {
  const inner = /^pellucid:(\w+)/.exec(tab.url)?.[1];
  return inner ? t(`tab.${inner}`) : tab.title || (/^about:blank\b/.test(tab.url) ? t('tab.new') : ownerOf(tab.url));
};
const byId = (id) => state.tabs.find((x) => x.id === id);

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
  // Beim Auswählen wacht er auf, noch bevor die App das meldet.
  const asleep = tab.asleep && !on && !tab.loading;
  for (const [key, is] of Object.entries({ loading: tab.loading, pinned: tab.pinned, asleep })) set(el, key, is, (v) => el.classList.toggle(key, v));
  const group = groups.of(tab), pair = split.pairOf(tab.id);
  set(el, 'beside', !!pair, (v) => el.classList.toggle('beside', v));
  set(el, 'label', [text, pair && t('split.label'), group && groups.nameOf(group), asleep && t('tab.asleep')].filter(Boolean).join(', '), (v) => { el.ariaLabel = v; });
}

// ---- Bauplan und Lage

/** `{tab, pinned, join}`, `join` 'l' oder 'r' bei zwei Tabs, die nebeneinander offen sind und hier beisammenstehen. `{chip, packed}`, `{end}`. Tabs eingeklappter Gruppen stehen in `inside` ihres Schilds. */
export function pieces() {
  const list = [];
  let group = null, chip = null;
  const end = () => { if (group && !chip.packed) list.push({ end: group.id }); group = chip = null; };
  for (const tab of state.tabs) {
    const g = groups.of(tab);
    if (g !== group) {
      end();
      if (g) list.push(chip = { chip: g.id, packed: g.collapsed, inside: [] });
      group = g;
    }
    if (chip?.packed) chip.inside.push(tab.id);
    else {
      const p = split.pairOf(tab.id), before = list.at(-1);
      const right = p?.right === tab.id && before?.tab === p.left && !before.pinned && !tab.pinned;
      if (right) before.join = 'l';
      list.push({ tab: tab.id, pinned: tab.pinned, join: right ? 'r' : '' });
    }
  }
  end();
  return list;
}

/** Wie viel Platz es höchstens gibt. Rechts bleibt immer eine Fläche zum Ziehen des Fensters frei. */
const space = () => Math.max(120, innerWidth - LEFT - NEW - groups.shelf() - (crowded ? LIST : 0) - FREE - CAPS);
/** Davon sieht man so viel. Ist die Leiste voll, brauchen die Knöpfe an den Enden auch Platz. */
const room = () => space() - (full ? 2 * EDGE : 0);

/** Gibt jedem Stück seine Lage. */
export function measure(list) {
  let fixed = 0, tabs = 0;
  const wide = list.filter((p) => p.tab && !p.pinned && p.tab === (drag.carries() || state.active));
  // Zwei Seiten nebeneinander teilen sich eine Scheibe, dort bleiben beide lesbar, solange das Fenster dafür reicht.
  for (const p of space() < 400 ? [] : [...wide]) if (p.join) wide.push(list[list.indexOf(p) + (p.join === 'l' ? 1 : -1)]);
  for (const p of list) {
    if (p.chip) fixed += p.w = groups.width(p.chip);
    else if (p.end) fixed += p.w = END;
    else if (p.pinned) fixed += p.w = PIN;
    else tabs++;
  }
  let read, one;
  const share = () => {
    const free = Math.min(space(), limit || Infinity) - fixed;
    one = tabs ? Math.floor(free / tabs) : MAX;
    // In einem sehr schmalen Fenster behalten auch die anderen noch Platz.
    read = Math.min(READ, Math.max(72, Math.floor(space() * .6 / (wide.length || 1))));
    if (one >= read || !wide.length) read = one;
    else if (tabs > wide.length) one = Math.floor((free - wide.length * read) / (tabs - wide.length));
  };
  crowded = false;
  share();
  if (tabs > 1 && one < CROWDED) { crowded = true; share(); }
  if (one < 72) {
    // Eng: Auch lange Namen von Gruppen treten zurück.
    for (const p of list) if (p.chip) { const w = groups.width(p.chip, true); fixed += w - p.w; p.w = w; }
    share();
  }
  width = Math.max(MIN, Math.min(MAX, one));
  let x = 0;
  for (const p of list) {
    if (p.tab && !p.pinned) p.w = wide.includes(p) ? Math.max(MIN, Math.min(MAX, read)) : width;
    p.x = x;
    x += p.w;
  }
  total = x;
  full = total > space();
}
let scrolled = 0; // Stand der Leiste. Ihn hier abzufragen hieße, sie mitten in der Änderung neu berechnen zu lassen.
const move = (el, x) => {
  if (el.was?.x === x) return;
  // Was außerhalb des Bilds bleibt, springt. Hundert unsichtbare Übergänge kosten sonst ein ganzes Bild.
  const out = (at) => at > scrolled + room() || at + (el.was?.w ?? MAX) < scrolled;
  set(el, 'far', out(x) && out(el.was?.x ?? x), (v) => el.classList.toggle('far', v));
  set(el, 'x', x, () => { el.style.transform = `translateX(${x}px)`; });
};
const widen = (el, w) => set(el, 'w', w, () => { el.style.width = `${w}px`; });

export function layout(list = drag.pieces() ?? pieces()) {
  measure(list);
  const shown = Math.min(total, room());
  bar.classList.toggle('tight', width < 72);
  bar.classList.toggle('small', width < 140);
  strip.classList.toggle('over', full);
  bar.classList.toggle('full-row', full);
  set(all, 'on', crowded, (v) => { all.hidden = !v; });
  strip.style.width = `${shown}px`;
  run.style.width = `${total}px`;
  const chips = new Map();
  const bright = drag.carries() || state.active;
  let current = null;
  list.forEach((p, i) => {
    if (p.end) { current.to = p.x; current = null; return; }
    if (p.chip) {
      const el = groups.chip(p.chip);
      chips.set(p.chip, current = { x: p.x, to: p.x + p.w });
      widen(el, p.w);
      if (!drag.holds(p)) move(el, p.x);
      // Eingeklappt schieben sich die Tabs unter das Schild.
      for (const id of p.inside) {
        const tab = els.get(id);
        if (!tab) continue;
        set(tab, 'packed', p.packed, (v) => tab.classList.toggle('packed', v));
        move(tab, p.x + p.w - (tab.was.w ?? p.w));
      }
      if (p.packed) current = null;
      return;
    }
    const el = els.get(p.tab);
    if (!el) return;
    set(el, 'packed', false, () => el.classList.remove('packed'));
    widen(el, p.w);
    set(el, 'wide', !p.pinned && p.w >= 72, (v) => el.classList.toggle('wide', v));
    const next = list[i + 1];
    set(el, 'last', !next || !next.tab, (v) => el.classList.toggle('last', v));
    set(el, 'join', p.join, (v) => { el.classList.toggle('pair-l', v === 'l'); el.classList.toggle('pair-r', v === 'r'); });
    if (p.tab === bright) widen(lit, p.w - 4);
    if (drag.holds(p)) return;
    move(el, p.x);
    if (p.tab === bright) move(lit, p.x);
  });
  groups.lines(chips);
  // Der Plus-Knopf sitzt im Layout schon am Ziel und gleitet nur optisch nach.
  if (shownX !== shown) {
    if (!Number.isNaN(shownX) && !document.body.classList.contains('still')) {
      const slide = [[{ transform: `translateX(${shownX - shown}px)` }, { transform: 'none' }], { duration: (state.settings.reduce_motion || matchMedia('(prefers-reduced-motion: reduce)').matches) ? 0 : 200, easing: 'cubic-bezier(.2, .8, .2, 1)' }];
      for (const b of [ends.r, ...add.parentElement.children]) b.animate(...slide);
    }
    shownX = shown;
  }
  // Auch wenn das Fenster schmaler wird. Wer selbst weitergescrollt hat, bleibt sonst, wo er ist.
  const now = `${state.active}|${list.find((p) => p.tab === state.active)?.w}|${shown}`;
  if (seen !== now && !drag.carries()) { seen = now; reveal(list, shown); }
  fades();
}

export function draw() {
  drag.refresh();
  const ids = new Set(state.tabs.map((x) => x.id));
  for (const [id, el] of els) {
    if (ids.has(id)) continue;
    els.delete(id);
    el.classList.add('gone');
    setTimeout(() => el.remove(), 100);
  }
  if (state.tabs.length > count) limit = 0;
  count = state.tabs.length;
  groups.sync();
  let before = lit, group = null;
  // Reihenfolge im Dokument folgt der Leiste, damit Vorlesen und Trennlinien stimmen.
  // moveBefore hält dabei laufende Bewegungen und den Fokus.
  const next = (el) => {
    if (!el.isConnected) before.after(el);
    else if (before.nextElementSibling !== el) run.moveBefore(el, before.nextElementSibling);
    before = el;
  };
  for (const tab of state.tabs) {
    const g = groups.of(tab);
    if (g && g !== group) next(groups.chip(g.id));
    group = g;
    const el = els.get(tab.id) ?? create(tab);
    next(el);
    paint(el, tab);
  }
  layout();
}
export function drawOne(tab) {
  const el = els.get(tab.id);
  if (el) paint(el, tab);
}

function reveal(list, view) {
  if (!full) return;
  const p = list.find((x) => x.tab === state.active);
  if (!p) return;
  // Daneben schaut noch ein Nachbar hervor, wenn dafür Platz ist.
  const beside = Math.max(0, Math.min(MIN, (view - p.w) / 2));
  const to = Math.max(0, Math.min(total - view, Math.max(p.x + p.w + beside - view, Math.min(p.x - beside, scrolled))));
  if (to !== scrolled) glide(to);
}
const glide = (left) => strip.scrollTo({ left, behavior: document.body.classList.contains('still') || (state.settings.reduce_motion || matchMedia('(prefers-reduced-motion: reduce)').matches) ? 'instant' : 'smooth' });
function fades() {
  if (!full) return;
  const more = { l: scrolled > 1, r: total - room() - scrolled > 1 };
  for (const side of ['l', 'r']) set(strip, side, more[side], (v) => { strip.style.setProperty(`--fade-${side}`, v ? '28px' : '0px'); ends[side].ariaDisabled = !v; });
}
strip.addEventListener('scroll', () => { scrolled = strip.scrollLeft; fades(); }, { passive: true });
for (const el of [strip, ends.l, ends.r]) el.addEventListener('wheel', (e) => { if (full) strip.scrollLeft += e.deltaY || e.deltaX; }, { passive: true });

// ---- Auswählen und Schließen

let picked = 0;
/** Sofort zeigen, dann erst fragen. */
export function select(id) {
  if (state.active === id) return;
  call('tab.select', { id });
  state.active = id;
  picked = performance.now();
  dispatchEvent(new Event('tab-change'));
}
export function closeTab(id, byMouse = false) {
  const list = pieces(), i = list.findIndex((p) => p.tab === id);
  if (byMouse && i >= 0 && state.tabs.length > 1) {
    // Wie in Chrome: Die Knöpfe bleiben unter der Maus stehen, bis sie die Leiste verlässt.
    measure(list);
    // Schließt der aktive, wird ein anderer an seiner Stelle breit: Es fehlt nur ein gewöhnlicher Tab.
    limit = i === list.length - 1 ? total : total - (list[i].pinned ? PIN : width);
  }
  call('tab.close', { id });
  if (state.tabs.length < 2) return;
  if (state.active === id) return;
  state.tabs = state.tabs.filter((x) => x.id !== id);
  draw();
}
bar.addEventListener('pointerleave', () => { if (limit) { limit = 0; layout(); } });

export const tabAt = (e) => {
  const el = e.target.closest?.('.tab');
  return el && byId(+el.dataset.id);
};
run.addEventListener('click', (e) => {
  const tab = tabAt(e);
  if (!tab) return;
  // Beim Auswählen wächst der Tab und sein Schließen-Knopf kann unter die Maus rücken. Ein Doppelklick schließt ihn nicht.
  if (e.target.closest('.tab-close')) { if (performance.now() - picked > 400) closeTab(tab.id, true); }
  else if (e.target.closest('.tab-sound')) call('tab.mute', { id: tab.id, on: !tab.muted });
});
run.addEventListener('mousedown', (e) => { if (e.button === 1) e.preventDefault(); });
run.addEventListener('auxclick', (e) => { const tab = tabAt(e); if (e.button === 1 && tab) closeTab(tab.id, true); });

// ---- Menü und Tastatur

export function menuFor(tab, at, focusFirst) {
  const i = state.tabs.indexOf(tab);
  const others = state.tabs.filter((x) => x.id !== tab.id && !x.pinned);
  const right = state.tabs.slice(i + 1).filter((x) => !x.pinned);
  const inner = tab.url.startsWith('pellucid:');
  open('menu', {
    at, w: 304, h: 520, onPick: ({ id }) => ({
      reload: () => call('nav.reload', { id: tab.id }),
      copy: () => call('tab.duplicate', { id: tab.id }),
      pin: () => call('tab.pin', { id: tab.id, on: !tab.pinned }),
      mini: () => call('mini.open', { id: tab.id }),
      mute: () => call('tab.mute', { id: tab.id, on: !tab.muted }),
      group: () => groups.choose(tab, at, focusFirst),
      ungroup: () => groups.leave(tab),
      ...split.acts(tab, at, focusFirst),
      close: () => closeTab(tab.id),
      others: () => others.forEach((x) => call('tab.close', { id: x.id })),
      right: () => right.forEach((x) => call('tab.close', { id: x.id })),
      reopen: () => call('tab.reopen'),
    })[id]?.(),
    data: { focusFirst, items: [
      { id: 'reload', label: t('tab.reload'), icon: 'reload', off: inner },
      { id: 'copy', label: t('tab.duplicate'), icon: 'copy' },
      { id: 'pin', label: t(tab.pinned ? 'tab.unpin' : 'tab.pin'), icon: 'pin' },
      { id: 'mute', label: t(tab.muted ? 'tab.unmute' : 'tab.mute'), icon: tab.muted ? 'sound' : 'muted', off: inner },
      { id: 'mini', label: t('tab.mini'), icon: 'mini', off: inner || tab.asleep },
      { sep: true },
      ...split.items(tab),
      ...groups.items(tab),
      { sep: true },
      { id: 'close', label: t('tab.close'), icon: 'close', hint: `${t('key.ctrl')}+W` },
      { id: 'others', label: t('tab.others'), off: !others.length },
      { id: 'right', label: t('tab.right'), off: !right.length },
      { sep: true },
      { id: 'reopen', label: t('tab.reopen'), icon: 'undo', off: !state.closed, hint: `${t('key.ctrl')}+${t('key.shift')}+T` },
    ] },
  });
}
run.addEventListener('contextmenu', (e) => {
  if (e.target.closest('input')) return;
  e.preventDefault();
  const tab = tabAt(e), g = !tab && groups.at(e);
  if (!tab && !g) return;
  const key = e.button !== 2;
  const r = (tab ? els.get(tab.id) : groups.chip(g.id)).getBoundingClientRect();
  const at = key ? { x: r.left + 8, y: r.bottom } : { x: e.clientX, y: e.clientY };
  if (tab) menuFor(tab, at, key); else groups.menu(g, at, key);
});
run.addEventListener('keydown', (e) => {
  const tab = tabAt(e), g = !tab && groups.at(e);
  const me = tab ? els.get(tab.id) : g && groups.chip(g.id);
  if (!me || e.target !== me) return;
  const stops = [...run.querySelectorAll('.tab:not(.packed, .gone), .group')], i = stops.indexOf(me), n = stops.length;
  const to = { ArrowRight: (i + 1) % n, ArrowLeft: (i + n - 1) % n, Home: 0, End: n - 1 }[e.key];
  if (to !== undefined && e.ctrlKey && e.shiftKey) drag.step(tab ? { tab: tab.id } : { chip: g.id }, { ArrowRight: 1, ArrowLeft: -1, Home: -Infinity, End: Infinity }[e.key]);
  else if (to !== undefined) focus(stops[to]);
  else if (g) { if (e.key === 'Enter' || e.key === ' ') groups.fold(g.id); else if (e.key === 'F2') groups.rename(g.id); else if (e.key === 'Delete') groups.close(g); else return; }
  else if (e.key === 'Enter' || e.key === ' ') select(tab.id);
  else if (e.key === 'Delete') { focus(stops[i + 1 < n ? i + 1 : i - 1]); closeTab(tab.id); }
  else return;
  e.preventDefault();
});
/** Pfeiltasten wandern erst, Eingabe wählt: Sonst spränge die Tastatur bei jedem Schritt in die Webseite. */
function focus(el) {
  if (!el) return;
  for (const o of run.querySelectorAll('[tabindex="0"]')) o.tabIndex = -1;
  el.tabIndex = 0;
  el.focus();
}

export function start() {
  add.append(icon('plus'));
  add.title = `${t('tab.new')} (${t('key.ctrl')}+T)`;
  add.ariaLabel = t('tab.new');
  run.ariaLabel = t('tab.list');
  add.onclick = () => call('tab.new');
  all.append(icon('down'));
  all.title = all.ariaLabel = t('tab.all');
  // Der Druck auf den Knopf schließt die offene Liste schon, der Klick danach öffnet sie nicht wieder.
  let listing = false, closed = -Infinity;
  on('overlay.closed', () => { if (listing) { listing = false; closed = performance.now(); all.ariaExpanded = false; } });
  all.ariaExpanded = false;
  all.onclick = () => { if (performance.now() - closed < 250) return; listing = true; all.ariaExpanded = true; call('palette.tabs'); };
  for (const [side, pic, by] of [['l', 'back', -1], ['r', 'forward', 1]]) {
    ends[side].append(icon(pic));
    ends[side].title = ends[side].ariaLabel = t(by < 0 ? 'tab.prev' : 'tab.later');
    ends[side].onclick = () => glide(Math.max(0, Math.min(total - room(), scrolled + by * room() * .75)));
  }
  document.getElementById('grip').addEventListener('pointerdown', (e) => { if (e.button === 0) call('win.resize_top'); });
}
