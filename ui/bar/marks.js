// Lesezeichenleiste, nur wenn die Einstellung `bookmark_bar` an ist.
import { call } from '../ipc.js';
import { t } from '../i18n.js';
import { icon, siteIcon, hostOf } from './icons.js';
import { toggle } from './float.js';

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
    return b;
  });
  const loose = all.filter((m) => !m.folder);
  for (const m of loose) {
    const b = button(siteIcon('', m.url), m.title || hostOf(m.url), `${m.title}\n${m.url}`);
    b.onclick = b.onauxclick = (e) => { if (e.button < 2) go(e, m.url); };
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
