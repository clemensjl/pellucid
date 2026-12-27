// Knöpfe der Erweiterungen in der Leiste und das Angebot auf den Seiten der Stores.
import { call, on } from '../ipc.js';
import { t } from '../i18n.js';
import '../extensions-words.js';
import { state, activeTab } from './state.js';
import { icon } from './icons.js';
import * as float from './float.js';
import { chip } from './address.js';

const STORE = /^https:\/\/(?:chromewebstore\.google|microsoftedge\.microsoft)\.com\/(?:[^?#]*\/)?detail\/(?:[^/?#]+\/)?([a-p]{32})(?=[/?#]|$)/;
const SHOWN = 8;
const box = document.getElementById('exts');
let ctx, drawn = '', open = null;

/** Die Fläche öffnet die App selbst, sie gehört der Erweiterung. Hier wird nur gesagt, unter welchem Knopf. */
function click(id, at) {
  const r = at.getBoundingClientRect();
  call('ext.click', { id, x: r.right, y: r.bottom + 6 });
}
const start = () => call('ext.start').catch(manage);
const manage = () => ctx.newTab('pellucid:extensions');
const face = (e) => {
  if (!e.icon) return icon('puzzle');
  const img = new Image(20, 20);
  img.alt = '';
  img.draggable = false;
  img.src = e.icon;
  return img;
};
function menu(e, at) {
  const act = { options: () => call('ext.options', { id: e.id }), unpin: () => call('ext.pin', { id: e.id, on: false }), manage };
  float.open('menu', { at, align: 'end', w: 250, h: 200, onPick: ({ id }) => act[id]?.(), data: { items: [
    { id: 'options', label: t('ext.options'), icon: 'settings', off: !e.options },
    { id: 'unpin', label: t('ext.unpin'), icon: 'close' },
    { sep: true },
    { id: 'manage', label: t('ext.manage'), icon: 'puzzle' },
  ] } });
}
function button(e) {
  const b = document.createElement('button');
  b.className = 'btn pin';
  b.dataset.id = e.id;
  b.title = b.ariaLabel = e.name;
  b.append(face(e));
  b.onclick = () => click(e.id, b);
  b.oncontextmenu = (ev) => { ev.preventDefault(); menu(e, b); };
  return b;
}
function puzzle(asks) {
  const b = document.createElement('button');
  b.id = 'puzzle';
  b.className = `btn${asks ? ' asks' : ''}`;
  b.title = b.ariaLabel = t(asks ? 'bar.extensions_ask' : 'bar.extensions');
  b.append(icon('puzzle'));
  b.onclick = () => float.toggle('extensions', {
    at: b, align: 'end', w: 320, h: 460, data: { mode: 'list', list: state.extensions.list, later: state.extensions.later, brand: state.brand },
    onPick: (d) => (d.start ? start() : d.open ? click(d.open, b) : d.options ? call('ext.options', { id: d.options }) : manage()),
  });
  return b;
}
const mark = () => { for (const b of box.children) b.setAttribute('aria-expanded', String(b.dataset.id === open || (b.id === 'puzzle' && !!open && !box.querySelector(`[data-id="${open}"]`)))); };
on('ext.popup', (d) => { open = d.id; mark(); });

const dialog = (at, url) => ({ at, align: 'end', w: 372, h: 560, data: { mode: 'add', url, brand: state.brand } });
const corner = () => box.lastElementChild ?? document.getElementById('menu');
/** Jemand hat im Chrome Web Store auf „Hinzufügen“ geklickt. */
export function ask(context, url) { ctx = context; float.open('extensions', dialog(corner(), url)); }

/** Im Chrome Web Store reicht der Knopf der Seite. Einen eigenen gibt es nur, wo der nicht geht. */
function offer() {
  const url = activeTab()?.url ?? '', id = STORE.exec(url)?.[1];
  const known = id && state.extensions.list.some((e) => e.id === id);
  chip('store', id && (known || state.extensions.plain || !url.startsWith('https://chromewebstore.')) && {
    icon: known ? 'check' : 'puzzle', main: !known, text: known ? t('ext.added_chip') : t('ext.add', { brand: state.brand }),
    action: (el) => (known ? manage() : float.toggle('extensions', dialog(el, url))),
  });
}

/** Zeichnet, was sich geändert hat. */
export function draw(context) {
  ctx = context;
  const { list, news, later } = state.extensions;
  const pinned = list.filter((e) => !later && e.pinned && e.on && e.action).slice(0, SHOWN), asks = list.some((e) => e.waiting);
  const key = JSON.stringify([pinned.map((e) => [e.id, e.name, e.icon.length, e.options]), asks, list.length > 0]);
  if (key !== drawn) {
    drawn = key;
    box.style.minWidth = '';
    box.replaceChildren(...pinned.map(button), ...(list.length ? [puzzle(asks)] : []));
    mark();
  }
  offer();
  if (!news) return;
  if (float.showing('extensions')) return setTimeout(() => draw(ctx), 150);
  state.extensions.news = null;
  call('ext.seen');
  const e = list.find((x) => x.id === news.id), failed = news.kind === 'failed';
  if (news.kind === 'updated') return;
  float.open('extensions', { at: corner(), align: 'end', w: 320, h: 260, data: { mode: 'done', failed, later: news.kind === 'later', open: !news.anew && !!(e?.rights.all || e?.rights.sites?.length), name: news.name, icon: e?.icon ?? '', action: !!e?.action, brand: state.brand }, onPick: (d) => d.start && start() });
}
