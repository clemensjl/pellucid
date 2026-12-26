// Lesezeichenleiste, nur wenn die Einstellung `bookmark_bar` an ist.
import { call } from '../ipc.js';
import { t } from '../i18n.js';
import { icon, siteIcon, hostOf } from './icons.js';
import { open, toggle } from './float.js';
import { chip as note } from './address.js';
import { beside } from './split.js';

const root = document.getElementById('marks');
const row = document.createElement('div');
row.className = 'row';
const more = document.createElement('button');
more.className = 'btn';
more.append(icon('down'));
more.style.cssText = 'width:28px;height:28px';

function go(e, url) {
  if (e.ctrlKey || e.button === 1) call('tab.new', { url, background: true });
  else call('nav.go', { text: url });
}
/** Kopieren darf nur, wer die Tastatur hat. Nach dem Menü kommt sie erst zurück. */
async function copy(text) {
  if (!document.hasFocus()) await new Promise((done) => { addEventListener('focus', done, { once: true }); setTimeout(done, 500); });
  await navigator.clipboard.writeText(text).catch(() => {});
}
const changed = () => dispatchEvent(new Event('bookmarks-change'));
function menu(e, el, items, acts) {
  e.preventDefault();
  const key = e.button !== 2, r = el.getBoundingClientRect();
  open('menu', { at: key ? { x: r.left, y: r.bottom + 6 } : { x: e.clientX, y: e.clientY }, w: 264, h: 400, back: 'bar', onPick: ({ id }) => acts[id]?.(), data: { focusFirst: key, items } });
}
function menuFor(e, el, m, all) {
  const folders = [...new Set(all.map((o) => o.folder).filter(Boolean))];
  menu(e, el, [
    { id: 'open', label: t('marks.open'), icon: 'tab' }, { id: 'beside', label: t('split.open'), icon: 'split' }, { sep: true },
    { id: 'copy', label: t('marks.copy'), icon: 'copy' }, { id: 'edit', label: t('marks.edit'), icon: 'pen' }, { id: 'remove', label: t('marks.remove'), icon: 'trash' },
  ], {
    open: () => call('tab.new', { url: m.url, background: true }),
    beside: () => call('tab.new', { url: m.url, background: true }).then(beside),
    copy: () => copy(m.url),
    // Erst muss das Menü ganz zu sein.
    edit: () => setTimeout(() => open('bookmark', { at: el, w: 320, h: 420, back: 'bar', data: { ...m, folders, known: true } }), 30),
    remove: async () => {
      await call('bookmark.set', { url: m.url, on: false });
      changed();
      note('undo', { icon: 'undo', text: t('marks.removed'), ttl: 8000, action: () => { note('undo'); call('bookmark.set', { ...m, on: true }).then(changed); } });
    },
  });
}
function button(pic, text, tip) {
  const b = document.createElement('button');
  b.className = 'mark';
  b.title = tip;
  const label = document.createElement('span');
  label.textContent = text;
  b.append(pic, label);
  return b;
}
const items = (list) => list.map((m) => ({ id: m.url, label: m.title || hostOf(m.url), url: m.url }));
function listMenu(at, list, align) {
  toggle('menu', { at, align, w: 280, h: 460, onPick: ({ id, newTab }) => (newTab ? call('tab.new', { url: id, background: true }) : call('nav.go', { text: id })), data: { items: items(list) } });
}

export async function refresh() {
  let all = [];
  try { all = (await call('bookmark.list')) ?? []; } catch { /* leere Leiste */ }
  more.title = more.ariaLabel = t('marks.more');
  root.ariaLabel = t('marks.label');
  const folders = Map.groupBy(all.filter((m) => m.folder), (m) => m.folder);
  const nodes = [...folders].map(([name, list]) => {
    const b = button(icon('folder'), name.split('/').pop(), name);
    b.onclick = () => listMenu(b, list);
    b.oncontextmenu = (e) => menu(e, b, [{ id: 'all', label: t('marks.all'), icon: 'tab' }], { all: () => list.forEach((m) => call('tab.new', { url: m.url, background: true })) });
    return b;
  });
  const loose = all.filter((m) => !m.folder);
  for (const m of loose) {
    const b = button(siteIcon('', m.url), m.title || hostOf(m.url), `${m.title}\n${m.url}`);
    b.onclick = b.onauxclick = (e) => { if (e.button < 2) go(e, m.url); };
    b.oncontextmenu = (e) => menuFor(e, b, m, all);
    nodes.push(b);
  }
  if (!nodes.length) {
    const p = document.createElement('span');
    p.className = 'marks-none';
    p.textContent = t('marks.none');
    nodes.push(p);
  }
  row.replaceChildren(...nodes);
  root.replaceChildren(row, more);
  const fit = () => { more.hidden = row.scrollHeight <= 34; };
  fit();
  more.onclick = () => {
    const hidden = nodes.filter((n) => n.offsetTop > row.offsetTop + 4);
    const rest = loose.filter((m, i) => hidden.includes(nodes[folders.size + i]));
    const lost = [...folders.values()].filter((_, i) => hidden.includes(nodes[i])).flat();
    listMenu(more, [...lost, ...rest], 'end');
  };
  watch.disconnect();
  watch.observe(row);
  watch.fit = fit;
}
const watch = new ResizeObserver(() => watch.fit?.());
