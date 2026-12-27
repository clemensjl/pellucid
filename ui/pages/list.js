// Gemeinsames Gerüst für Verlauf, Lesezeichen und Downloads.
import sheet from './settings.css' with { type: 'css' };
import { h, icon, style, site, opens, hostOf, locale } from './kit.js';
style(sheet);

export function frame(root, ctx, { title, find, oninput, act }) {
  root.classList.add('pg-doc');
  const input = h('input.pg-input', { type: 'search', placeholder: find, 'aria-label': find, oninput: () => oninput(input.value.trim()), onkeydown: (e) => { if (e.key === 'Escape' && input.value) { input.value = ''; oninput(''); } } });
  const body = h('div', { 'aria-live': 'off' });
  root.append(h('div.pg-doc-in', {}, h('header.pg-head', {}, h('h1', {}, title), h('div.pg-head-act', {}, h('div.pg-find', {}, icon('search'), input), act)), body));
  // Auf diesen Seiten will man fast immer suchen.
  if (document.activeElement === document.body) input.focus({ preventScroll: true });
  return body;
}
export const group = (name) => { const rows = h('div'); const el = h('section.pg-group.pg-day', {}, h('h2', {}, name), rows); return { el, rows }; };

export function dayName(time, t) {
  const d = new Date(time), now = new Date(), days = Math.round((new Date(now.getFullYear(), now.getMonth(), now.getDate()) - new Date(d.getFullYear(), d.getMonth(), d.getDate())) / 864e5);
  if (days === 0) return t('pg.today');
  if (days === 1) return t('pg.yesterday');
  return d.toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'long', ...(d.getFullYear() !== now.getFullYear() && { year: 'numeric' }) });
}

/** Zeile für eine Website mit Löschknopf. */
export function pageRow(ctx, e, label, drop) {
  const el = h('div.pg-item', {}, h('button.pg-item-main', { title: e.url, ...opens(ctx, e.url) }, e.time && h('time', {}, new Date(e.time).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' })), site(e.url, e.favicon), h('span.pg-item-title', {}, e.title || e.url), h('span.pg-item-host', {}, hostOf(e.url))),
    h('button.pg-round', { 'aria-label': label, title: ctx.t('pg.delete'), onclick: () => drop(el) }, icon('close')));
  return el;
}

/** Zeile für einen geschlossenen Tab oder eine geschlossene Gruppe. Ein Klick holt genau das zurück. */
export function closedRow({ call, t }, c) {
  const tabs = c.count === 1 ? t('group.tab') : t('group.tabs', { n: c.count });
  return h('div.pg-item', {}, h('button.pg-item-main', { title: c.whole ? tabs : c.url, onclick: () => call('tab.reopen', { closed: c.id }) },
    h('time', {}, new Date(c.time).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' })),
    c.whole ? h('span.pg-dot', { style: `--group: var(--group-${c.color})` }) : site(c.url, c.favicon),
    h('span.pg-item-title', {}, c.whole ? c.name || t('group.unnamed') : c.title || c.url), h('span.pg-item-host', {}, c.whole ? tabs : hostOf(c.url))));
}

/** Nimmt eine Zeile heraus und gibt zurück, wie sie wieder hineinkommt. Leere Gruppen verschwinden mit. */
export function lift(el) {
  const day = el.closest('.pg-group'), next = el.nextElementSibling ?? el.previousElementSibling;
  const near = next ?? (day.nextElementSibling ?? day.previousElementSibling)?.querySelector('.pg-item');
  el.hidden = true;
  day.hidden = ![...day.querySelectorAll('.pg-item')].some((r) => !r.hidden);
  near?.querySelector('.pg-round:last-child')?.focus();
  return () => { el.hidden = false; day.hidden = false; el.querySelector('.pg-round:last-child')?.focus(); };
}
