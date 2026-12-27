// Die letzten Downloads, laufende mit Fortschritt.
import { icon } from '../bar/icons.js';
import { language } from '../i18n.js';
import { el } from './dom.js';

let items = [], rows = new Map(), list = null;
const size = (bytes) => {
  const mb = bytes / 1048576;
  const [n, unit] = mb >= 1000 ? [mb / 1024, 'GB'] : mb >= 1 ? [mb, 'MB'] : bytes >= 1000 ? [bytes / 1024, 'KB'] : [bytes, 'B'];
  return `${new Intl.NumberFormat(language(), { maximumFractionDigits: mb >= 1 ? 1 : 0 }).format(n)} ${unit}`;
};
export function render(root, _, ctx) {
  list = el('div', { class: 'd-list' });
  root.replaceChildren(el('div', {}, el('div', { class: 'd-head' }, el('h2', { class: 'o-title', text: ctx.t('bar.downloads') }), el('button', { class: 'o-link', text: ctx.t('dl.all'), onclick: () => ctx.pick({ all: true }) })), list));
  const show = (found) => {
    items = found.slice(0, 6);
    draw(ctx);
    ctx.place({});
  };
  ctx.call('download.list').then((r) => show(r ?? []), () => show([]));
  return { h: 110 };
}
function draw(ctx) {
  rows = new Map();
  if (!items.length) {
    list.replaceChildren(el('div', { style: 'padding: 4px 10px 12px' }, el('p', { class: 'o-note', text: `${ctx.t('dl.none')}. ${ctx.t('dl.none_note')}` })));
    return;
  }
  list.replaceChildren(...items.map((d) => { const row = line(d, ctx); rows.set(d.id, row); return row; }));
}
function line(d, ctx) {
  const { t, call } = ctx;
  const live = d.state === 'running' || d.state === 'paused';
  const act = (name, key, cmd) => el('button', { class: 'o-icon', title: t(key), 'aria-label': `${t(key)}: ${d.name}`, onclick: () => {
    call(cmd, { id: d.id }).catch(() => {});
    if (cmd === 'download.remove') { items = items.filter((x) => x.id !== d.id); draw(ctx); ctx.place({}); }
  } }, icon(name));
  const share = d.total > 0 ? Math.min(1, d.received / d.total) : 0;
  const text = d.unknown ? t('dl.unknown') : d.state === 'failed' ? t('dl.failed') : d.state === 'done' ? (d.instead ? t('dl.instead', { dir: d.instead }) : size(d.total > 0 ? d.total : d.received))
    : `${d.state === 'paused' ? `${t('dl.paused')}, ` : ''}${d.total > 0 ? t('dl.of', { a: size(d.received), b: size(d.total) }) : size(d.received)}`;
  return el('div', { class: 'd-row' },
    el('span', { class: 'd-kind', 'aria-hidden': 'true', text: (/\.([\p{L}\d]{1,4})$/u.exec(d.name)?.[1] ?? '').toUpperCase() }),
    el('div', { class: 'd-text' },
      el('button', { class: 'd-name', text: d.name, title: d.name, 'aria-label': d.state === 'done' ? t('dl.open', { name: d.name }) : d.name, onclick: () => { if (d.state === 'done') { call('download.open', { id: d.id }).catch(() => {}); ctx.hide(); } } }),
      live && el('div', { class: 'd-bar' }, el('i', { style: `transform:scaleX(${share})` })),
      el('div', { class: 'd-state', text, title: !!d.instead && text })),
    // Erst schließen: Die Rückfrage geht wieder zu, sobald die Tastatur danach zurück an die Seite geht.
    d.unknown && el('button', { class: 'o-btn', title: t('dl.review_text'), text: t('dl.review'), onclick: () => ctx.hide().then(() => call('download.review')).catch(() => {}) }),
    d.state === 'running' && !d.unknown && act('pause', 'dl.pause', 'download.pause'), d.state === 'paused' && act('play', 'dl.resume', 'download.resume'),
    live && act('close', 'dl.cancel', 'download.cancel'), d.state === 'done' && act('folder', 'dl.folder', 'download.folder'), !live && act('trash', 'dl.remove', 'download.remove'));
}
export function update(m, ctx) {
  const d = m.download;
  if (!d || !list) return;
  const i = items.findIndex((x) => x.id === d.id);
  const old = items[i];
  if (i < 0) { items = [d, ...items].slice(0, 6); draw(ctx); return ctx.place({}); }
  items[i] = d;
  const row = rows.get(d.id);
  if (old.state === d.state && old.unknown === d.unknown && row) {
    // Nur Zahl und Balken anfassen, damit Knöpfe unter der Maus bleiben.
    const next = line(d, ctx);
    row.querySelector('.d-state').textContent = next.querySelector('.d-state').textContent;
    const bar = row.querySelector('.d-bar i');
    if (bar) bar.style.transform = next.querySelector('.d-bar i').style.transform;
  } else { draw(ctx); ctx.place({}); }
}
