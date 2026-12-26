// Weggelegte Gruppen: ansehen, zurückholen, löschen.
import '../bar/groups-words.js';
import { language } from '../i18n.js';
import { icon } from '../bar/icons.js';
import { el } from './dom.js';

const DAY = 864e5;
function when(time, t) {
  const days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(time).setHours(0, 0, 0, 0)) / DAY);
  if (days < 1) return t('group.today');
  const [n, unit] = days < 14 ? [days, 'day'] : days < 60 ? [Math.round(days / 7), 'week'] : [Math.round(days / 30), 'month'];
  return t('group.when', { when: new Intl.RelativeTimeFormat(language(), { numeric: 'auto' }).format(-n, unit) });
}

export function render(root, data, ctx) {
  const { t } = ctx;
  const list = el('div', { class: 'g-list' });
  const row = (g) => {
    const name = g.name || g.title || t('group.unnamed');
    const back = el('button', { class: 'g-row', title: name, onclick: () => ctx.pick({ back: g.id }) },
      el('i', { style: `--group: var(--group-${/^[a-z]+$/.test(g.color) ? g.color : 'gray'})` }),
      el('span', { class: 'd-text' }, el('span', { class: 'd-name', text: name }), el('span', { class: 'd-state', text: `${t(g.count === 1 ? 'group.tab' : 'group.tabs', { n: g.count })}, ${when(g.time, t)}` })));
    const label = `${t('group.forget')}: ${name}`;
    const line = el('div', { class: 'g-line' }, back, el('button', { class: 'o-icon', title: t('group.forget'), 'aria-label': label, onclick: () => forget() }, icon('trash')));
    // Der Platz bleibt stehen, damit niemand im selben Zug die nächste Gruppe trifft.
    const forget = () => {
      ctx.call('group.forget', { id: g.id });
      const undo = el('button', { class: 'o-link', text: t('group.undo'), onclick: () => { ctx.call('group.keep', { id: g.id }); const again = row(g); gone.replaceWith(again); again.firstChild.focus(); } });
      const gone = el('div', { class: 'g-line g-gone', role: 'status' }, el('span', { class: 'd-text d-name', text: t('group.forgotten', { name }) }), undo);
      // Rückgängig geht nur für die letzte.
      list.querySelectorAll('.g-gone .o-link').forEach((b) => b.remove());
      line.replaceWith(gone);
      undo.focus();
    };
    return line;
  };
  list.append(...data.groups.map(row));
  if (!data.groups.length) list.append(el('p', { class: 'o-note', text: t('group.none') }));
  list.onkeydown = (e) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const all = [...list.querySelectorAll('.g-line > :first-child:is(button), .g-gone > button')], i = all.findIndex((b) => b.parentElement.contains(document.activeElement));
    all.at((i + step) % all.length)?.focus();
  };
  root.replaceChildren(el('div', {}, el('div', { class: 'd-head' }, el('h2', { class: 'o-title', text: t('group.shelf') })), list));
  list.querySelector('button')?.focus({ focusVisible: false });
  return {};
}
