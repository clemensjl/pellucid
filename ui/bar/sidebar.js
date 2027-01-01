// Dieselben Tabs wie oben, ohne weitere WebViews oder externe Anfragen für Symbole.
import { call } from '../ipc.js';
import { t } from '../i18n.js';
import { state } from './state.js';
import { icon, siteIcon } from './icons.js';
import { titleOf, select, closeTab, menuFor } from './tabs.js';

const rail = document.getElementById('sidebar');
const list = document.getElementById('side-tabs');
const toggle = document.getElementById('side-toggle');
const buttons = new Map();
let current = 0;

function label(el, text, glyph) {
  el.title = el.ariaLabel = text;
  el.replaceChildren(icon(glyph));
}

export function init(layout) {
  rail.ariaLabel = t('tab.list');
  const add = document.getElementById('side-new'), settings = document.getElementById('side-settings');
  label(add, t('tab.new'), 'plus');
  label(settings, t('tab.settings'), 'settings');
  add.onclick = () => call('tab.new');
  settings.onclick = () => call('tab.new', { url: 'pellucid:settings' });
  label(toggle, t('side.expand'), 'forward');
  toggle.onclick = () => {
    const wide = rail.classList.toggle('expanded');
    toggle.ariaExpanded = String(wide);
    label(toggle, t(wide ? 'side.collapse' : 'side.expand'), wide ? 'back' : 'forward');
    layout();
  };
}

function button(id) {
  const b = document.createElement('button');
  b.append(document.createElement('span'), document.createElement('span'));
  b.onclick = () => select(id);
  b.onauxclick = (e) => { if (e.button === 1) closeTab(id); };
  b.oncontextmenu = (e) => {
    e.preventDefault();
    const tab = state.tabs.find((x) => x.id === id);
    const r = b.getBoundingClientRect(), key = e.button !== 2;
    if (tab) menuFor(tab, key ? { x: r.right, y: r.top } : { x: e.clientX, y: e.clientY }, key);
  };
  buttons.set(id, b);
  return b;
}

list.onkeydown = (e) => {
  const i = Array.prototype.indexOf.call(list.children, e.target), n = list.childElementCount;
  if (i < 0 || e.altKey || e.ctrlKey || e.metaKey) return;
  const to = { ArrowDown: (i + 1) % n, ArrowUp: (i + n - 1) % n, Home: 0, End: n - 1 }[e.key];
  if (to === undefined) return;
  e.preventDefault();
  list.children[to].focus();
};

export function update(tab) {
  const b = buttons.get(tab.id);
  if (!b || rail.hidden) return;
  const name = titleOf(tab);
  if (b.lastChild.textContent !== name) b.lastChild.textContent = name;
  const title = tab.asleep ? `${name} · ${t('tab.asleep')}` : name;
  if (b.title !== title) b.title = b.ariaLabel = title;
  if (b.srcKey !== tab.favicon || b.urlKey !== tab.url) {
    b.firstChild.replaceChildren(siteIcon(tab.favicon, tab.url));
    b.srcKey = tab.favicon;
    b.urlKey = tab.url;
  }
}

export function draw() {
  if (rail.hidden) return;
  const ids = new Set(state.tabs.map((tab) => tab.id));
  const focused = list.contains(document.activeElement);
  for (const [id, b] of buttons) if (!ids.has(id)) { b.remove(); buttons.delete(id); }
  state.tabs.forEach((tab, i) => {
    const b = buttons.get(tab.id) ?? button(tab.id);
    if (list.children[i] !== b) list.insertBefore(b, list.children[i] ?? null);
    b.tabIndex = tab.id === state.active ? 0 : -1;
    b.ariaCurrent = tab.id === state.active ? 'page' : null;
    update(tab);
  });
  const active = buttons.get(state.active);
  if (focused && !list.contains(document.activeElement)) active?.focus();
  if (current !== state.active) active?.scrollIntoView({ block: 'nearest' });
  current = state.active;
}

export function width(show) {
  if (rail.hidden === show) {
    rail.hidden = !show;
    if (show) draw();
    else { list.replaceChildren(); buttons.clear(); current = 0; }
  }
  return show ? rail.offsetWidth : 0;
}
