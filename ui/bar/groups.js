// Gruppen in der Tab-Leiste: Schild, Farbstrich, Menü, Umbenennen, Weglegen und Zurückholen.
import { call } from '../ipc.js';
import { t } from '../i18n.js';
import { state } from './state.js';
import { icon } from './icons.js';
import { open, toggle } from './float.js';
import { chip as note } from './address.js';
import { layout, select } from './tabs.js';
import { run, set } from './strip.js';

export const COLORS = ['blue', 'teal', 'green', 'amber', 'red', 'pink', 'violet', 'gray'];
const SHELF = 34, WIDEST = 148, NARROW = 92;
const chips = new Map(); // Gruppe → {el, line}
let editing = 0;         // Gruppe, deren Name gerade geändert wird
let wanted = 0;          // Gruppe, die gleich nach ihrem Erscheinen einen Namen bekommt
let pressed = null;      // letzter Druck auf ein Schild, für den Doppelklick
let shelfButton = null;

const byId = (id) => state.groups.find((g) => g.id === id);
export const of = (tab) => (tab.group ? byId(tab.group) ?? null : null);
export const nameOf = (g) => g.name || t('group.unnamed');
const members = (id) => state.tabs.filter((x) => x.group === id);
export const at = (e) => { const el = e.target.closest?.('.group'); return el && byId(+el.dataset.group); };
export const chip = (id) => chips.get(id)?.el;
export const line = (id) => chips.get(id)?.line;

function make(g) {
  const el = document.createElement('div'), dot = document.createElement('i'), name = document.createElement('span'), count = document.createElement('b');
  el.className = 'group';
  el.dataset.group = g.id;
  // Maus und Finger laufen über `drag.js`, die Tasten über `tabs.js`.
  el.role = 'button';
  el.tabIndex = -1;
  el.append(dot, name, count);
  const line = document.createElement('i');
  line.className = 'group-line';
  line.ariaHidden = 'true';
  run.append(line);
  const entry = { el, line, name, count, width: 0 };
  chips.set(g.id, entry);
  return entry;
}

/** Gleicht Schilder und Knopf mit dem Zustand ab. */
export function sync() {
  const live = new Set(state.groups.map((g) => g.id));
  for (const [id, c] of chips) if (!live.has(id)) { chips.delete(id); c.el.remove(); c.line.remove(); if (editing === id) editing = 0; }
  for (const g of state.groups) {
    const c = chips.get(g.id) ?? make(g), n = members(g.id).length;
    set(c.el, 'color', g.color, (v) => { for (const x of [c.el, c.line]) x.style.setProperty('--group', `var(--group-${COLORS.includes(v) ? v : 'gray'})`); });
    set(c.el, 'name', g.name, (v) => { c.name.textContent = v; c.width = 0; });
    set(c.el, 'count', g.collapsed ? n : 0, (v) => { c.count.textContent = v || ''; c.width = 0; });
    set(c.el, 'folded', g.collapsed, (v) => { for (const x of [c.el, c.line]) x.classList.toggle('folded', v); c.el.ariaExpanded = !v; });
    set(c.el, 'tip', `${nameOf(g)}\n${tabCount(n)}`, (v) => { c.el.title = v; c.el.ariaLabel = `${t('group.label')} ${v.replace('\n', ', ')}`; });
  }
  shelve();
  if (wanted && live.has(wanted)) { const id = wanted; wanted = 0; queueMicrotask(() => rename(id)); }
}
export const tabCount = (n) => t(n === 1 ? 'group.tab' : 'group.tabs', { n });

/** Breite des Schilds. Gemessen wird nur, wenn sich sein Text geändert hat. */
export function width(id, tight = false) {
  const c = chips.get(id);
  if (!c) return 0;
  if (!c.width) {
    const now = c.el.style.width;
    c.el.style.width = 'max-content';
    c.width = Math.ceil(c.el.getBoundingClientRect().width);
    c.el.style.width = now;
  }
  return Math.min(c.width, tight && editing !== id ? NARROW : WIDEST);
}
/** Farbstrich unter Schild und Tabs. Er wird gestreckt statt verbreitert, so bewegt ihn die Grafikkarte. */
export function lines(places) {
  for (const [id, c] of chips) {
    const p = places.get(id);
    if (!p) continue;
    c.span = Math.max(0, p.to - p.x - 8);
    if (!c.line.classList.contains('held')) shift(c.line, p.x);
  }
}
export function shift(el, x) {
  const c = [...chips.values()].find((c) => c.line === el);
  set(el, 'x', `translateX(${x + 4}px) scaleX(${c?.span ?? 0})`, (v) => { el.style.transform = v; });
}

// ---- Ein- und Ausklappen, Name

export function fold(id, on = !byId(id)?.collapsed) {
  const g = byId(id);
  if (!g || g.collapsed === on) return;
  // Sofort zeigen. Welcher Tab danach vorn ist, entscheidet die App.
  g.collapsed = on;
  dispatchEvent(new Event('tab-change'));
  call('group.set', { id, collapsed: on });
}
/** Klick auf das Schild. Der zweite kurz darauf nimmt den ersten zurück und ändert den Namen. */
export function press(id) {
  const g = byId(id);
  if (!g || editing) return;
  if (pressed?.id === id && performance.now() - pressed.time < 350) {
    const { active, collapsed, tabs } = pressed;
    pressed = null;
    fold(id, collapsed);
    if (active !== state.active && state.tabs.some((x) => x.id === active)) select(active);
    // War sonst nichts offen, hat das Einklappen eine Startseite geöffnet.
    for (const x of state.tabs) if (!tabs.has(x.id) && x.url === 'pellucid:start') call('tab.close', { id: x.id });
    return rename(id);
  }
  pressed = { id, time: performance.now(), active: state.active, collapsed: g.collapsed, tabs: new Set(state.tabs.map((x) => x.id)) };
  fold(id);
}

export function rename(id) {
  const c = chips.get(id), g = byId(id);
  if (!c || !g || editing) return;
  editing = id;
  call('app.focus', { to: 'bar' });
  const input = document.createElement('input');
  input.type = 'text';
  input.value = g.name;
  input.maxLength = 60;
  input.spellcheck = false;
  input.placeholder = input.ariaLabel = t('group.name');
  const fit = () => { c.width = 0; layout(); };
  let over = false;
  const done = (keep, back) => {
    if (over) return;
    over = true;
    editing = 0;
    const name = input.value.trim();
    input.remove();
    c.el.classList.remove('editing');
    if (keep && name !== g.name) { c.name.textContent = c.el.was.name = name; call('group.set', { id, name }); }
    fit();
    if (back) call('app.focus', { to: 'page' });
  };
  input.oninput = fit;
  // Holt `app.focus` die Tastatur in die Leiste, verliert das Fenster sie dabei kurz. Das Feld behält sie.
  const born = performance.now();
  input.onblur = () => { if (document.activeElement !== input || performance.now() - born > 300) done(true, false); };
  input.onkeydown = (e) => {
    e.stopPropagation();
    if (e.key !== 'Enter' && e.key !== 'Escape') return;
    e.preventDefault();
    done(e.key === 'Enter', true);
  };
  c.el.classList.add('editing');
  c.el.append(input);
  fit();
  input.focus();
  input.select();
}

// ---- Anlegen und Zuordnen

export async function create(ids) {
  const id = await call('group.new', { tabs: ids });
  if (byId(id)) rename(id); else wanted = id;
}
export const leave = (tab) => {
  const all = state.tabs.filter((x) => x.id !== tab.id);
  call('tab.move', { id: tab.id, group: 0, index: all.findLastIndex((x) => x.group === tab.group) + 1 || state.tabs.indexOf(tab) });
};
/** Einträge im Menü eines Tabs. */
export const items = (tab) => [
  { id: 'group', label: t(state.groups.some((g) => g.id !== tab.group) ? 'group.into' : 'group.with'), icon: 'group' },
  ...(tab.group ? [{ id: 'ungroup', label: t('group.leave') }] : []),
];
/** Zweite Stufe: welche Gruppe? Gibt es noch keine andere, entsteht sofort eine neue. */
export function choose(tab, at, focusFirst) {
  const others = state.groups.filter((g) => g.id !== tab.group);
  if (!others.length) return create([tab.id]);
  // Erst muss die erste Fläche ganz zu sein.
  setTimeout(() => open('menu', {
    at, w: 260, h: 420,
    onPick: ({ id }) => (id === 'new' ? create([tab.id]) : call('group.add', { id: +id, tabs: [tab.id] })),
    data: { focusFirst, items: [{ id: 'new', label: t('group.new'), icon: 'plus' }, { sep: true }, ...others.map((g) => ({ id: String(g.id), label: nameOf(g), dot: g.color }))] },
  }), 30);
}

export function menu(g, at, focusFirst) {
  open('menu', {
    at, w: 268, h: 420,
    onPick: ({ id, color }) => (color ? call('group.set', { id: g.id, color }) : ({
      rename: () => rename(g.id), fold: () => fold(g.id), aside: () => call('group.aside', { id: g.id }),
      ungroup: () => call('group.ungroup', { id: g.id }), close: () => close(g),
      add: () => call('tab.new').then((id) => call('group.add', { id: g.id, tabs: [id] })),
    })[id]?.()),
    data: { focusFirst, items: [
      { row: 'colors', value: g.color, colors: COLORS },
      { sep: true },
      { id: 'rename', label: t('group.rename'), icon: 'pen', hint: 'F2' },
      { id: 'add', label: t('group.add'), icon: 'plus' },
      { id: 'fold', label: t(g.collapsed ? 'group.unfold' : 'group.fold'), icon: g.collapsed ? 'down' : 'up' },
      { sep: true },
      { id: 'aside', label: t('group.aside'), icon: 'shelf' },
      { id: 'ungroup', label: t('group.ungroup') },
      { id: 'close', label: t('group.close'), icon: 'close' },
    ] },
  });
}
export function close(g) {
  const text = t('group.closed', { name: nameOf(g) });
  call('group.close', { id: g.id });
  note('undo', { icon: 'undo', text, ttl: 8000, action: () => { note('undo'); call('tab.reopen', { group: g.id }); } });
  document.getElementById('say').textContent = text;
}

// ---- Weggelegte Gruppen

/** Platz für den Knopf neben dem Plus. Ohne weggelegte Gruppe gibt es ihn nicht. */
export const shelf = () => (state.aside.length ? SHELF : 0);
function shelve() {
  if (!state.aside.length) { shelfButton?.remove(); shelfButton = null; return; }
  if (!shelfButton) {
    shelfButton = document.createElement('button');
    shelfButton.className = 'btn';
    shelfButton.id = 'shelf';
    shelfButton.append(icon('shelf'));
    shelfButton.onclick = () => shelfList(shelfButton);
    document.getElementById('newbox').append(shelfButton);
  }
  const text = `${t('group.shelf')} (${state.aside.length})`;
  set(shelfButton, 'tip', text, () => { shelfButton.title = shelfButton.ariaLabel = text; });
}
export function shelfList(at, align = 'start') {
  toggle('shelf', { at, align, w: 304, h: 420, data: { groups: state.aside }, onPick: (d) => { if (d.back) call('group.back', { id: d.back }); } });
}
