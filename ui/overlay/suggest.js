// Vorschläge. Die Tastatur bleibt in der Leiste; hier gibt es nur Zeichnen und Maus.
import { icon, engine } from '../bar/icons.js';
import { el } from './dom.js';

let list = null;
/** Fett ist, was dazukommt; das Getippte bleibt normal. So springt der Unterschied ins Auge. */
function title(text, typed) {
  const span = el('span', { class: 's-title' });
  if (text.length < 34) span.classList.add('short');
  const i = typed ? text.toLowerCase().indexOf(typed.toLowerCase()) : -1;
  if (i < 0) span.append(el('b', { text }));
  else span.append(...[[text.slice(0, i), 1], [text.slice(i, i + typed.length), 0], [text.slice(i + typed.length), 1]].filter(([s]) => s).map(([s, bold]) => (bold ? el('b', { text: s }) : s)));
  return span;
}
export function render(root, data, ctx) {
  list = el('div', { class: 's-list', role: 'listbox', 'aria-label': ctx.t('sug.list') }, ...data.rows.map((r, i) => {
    const row = el('div', { class: `s-row${i === data.at ? ' at' : ''}`, role: 'option', 'aria-selected': String(i === data.at) },
      r.icon === 'engine' ? engine(data.engine) : icon(r.icon),
      el('span', { class: 's-text' }, title(r.title, r.kind === 'go' ? '' : data.typed), r.note && el('span', { class: 's-note', text: r.note })),
      r.kind === 'history' && el('button', { class: 'o-icon', tabindex: '-1', title: ctx.t('sug.remove'), 'aria-label': ctx.t('sug.remove'), onclick: (e) => { e.stopPropagation(); ctx.pick({ index: i, remove: true }, true); } }, icon('close')));
    row.onclick = (e) => ctx.pick({ index: i, newTab: e.ctrlKey });
    row.onauxclick = (e) => { if (e.button === 1) ctx.pick({ index: i, newTab: true }); };
    return row;
  }));
  // Der Druck auf eine Zeile soll der Leiste die Tastatur nicht wegnehmen.
  list.onmousedown = (e) => { e.preventDefault(); ctx.pick({ hold: true }, true); };
  root.replaceChildren(list);
  return { h: data.rows.length * 36 + 10 };
}
export function update(m) {
  if (m.at === undefined) return;
  [...(list?.children ?? [])].forEach((row, i) => { row.classList.toggle('at', i === m.at); row.ariaSelected = i === m.at; });
}
