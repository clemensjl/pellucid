// Schild: was auf dieser Seite blockiert wurde, Schalter für die Website, Verbindung.
import { icon } from '../bar/icons.js';
import { language } from '../i18n.js';
import { el } from './dom.js';
import { kinds } from './permission.js';

let count = null, total = null;
const nice = (n) => new Intl.NumberFormat(language() === 'de' ? 'de-AT' : 'en').format(n);

export function render(root, data, ctx) {
  const { t } = ctx;
  const line = (name, text, bad) => el('div', { class: `h-line${bad ? ' bad' : ''}` }, icon(name), el('span', { text }));
  count = total = null;
  if (data.inner || !data.host) {
    root.replaceChildren(el('div', { class: 'o-pad' }, el('p', { class: 'o-note', text: data.inner ? t('shield.internal', { brand: data.brand }) : t('shield.local') })));
    return {};
  }
  let on = data.all;
  count = el('strong', { text: nice(data.blocked) });
  total = el('p', { class: 'o-note', text: t('shield.total', { n: nice(data.total) }) });
  const note = el('p', { class: 'o-note' });
  const toggle = el('button', { class: 'h-switch', role: 'switch', 'aria-label': t('shield.on') });
  const body = el('div', {}, el('div', { class: 'h-count' }, count, el('span', { class: 'o-note', text: t('shield.count') })), total);
  const show = () => {
    toggle.ariaChecked = on;
    toggle.disabled = !data.all;
    body.hidden = !on;
    note.textContent = !data.all ? t('shield.all_off') : on ? '' : t('shield.off');
    note.hidden = !note.textContent;
    note.style.marginTop = '10px';
    ctx.place({});
  };
  toggle.onclick = async () => {
    on = !on;
    show();
    try { await ctx.call('shield.site', { host: data.host, on }); } catch { on = !on; show(); note.hidden = false; note.textContent = t('shield.failed'); ctx.place({}); }
  };
  const safe = data.safety === 'secure', local = !data.safety && !data.url.startsWith('https:');
  const distrust = data.safety === 'accepted' && el('div', { class: 'h-more' }, el('button', { class: 'o-link', text: t('shield.distrust') }), el('p', { class: 'o-note', text: t('shield.distrust_all') }));
  if (distrust) distrust.firstChild.onclick = async (e) => {
    e.target.disabled = true;
    try { await ctx.call('page.distrust', { id: data.id }); ctx.pick({}); } catch { e.target.disabled = false; distrust.lastChild.textContent = t('shield.failed'); ctx.place({}); }
  };
  // Was sich die Website gemerkt hat, jede Antwort einzeln zurückzunehmen.
  const kept = el('div', { class: 'h-kept', hidden: true });
  const recall = async (e, p, row) => {
    e.target.disabled = true;
    try {
      await ctx.call('permission.forget', { id: data.id, kind: p.kind });
      const next = row.nextElementSibling ?? row.previousElementSibling;
      row.remove();
      (next?.querySelector('button') ?? toggle).focus();
      kept.lastChild.textContent = t('shield.asks_again');
    } catch { e.target.disabled = false; kept.lastChild.textContent = t('shield.failed'); }
    ctx.place({});
  };
  ctx.call('permission.list', { id: data.id }).then((list) => {
    if (!list?.length || !kept.isConnected) return;
    kept.append(el('ul', {}, ...list.map((p) => {
      const what = t(kinds[p.what] ? `may.${p.what}` : 'may.other'), row = el('li', {}, icon(kinds[p.what] ?? 'settings'), el('span', { text: t(p.allow ? 'may.yes' : 'may.no', { what }) }));
      row.append(el('button', { class: 'o-link', text: t('may.recall'), 'aria-label': t('may.recall_what', { what }), onclick: (e) => recall(e, p, row) }));
      return row;
    })), el('p', { class: 'o-note', role: 'status' }));
    kept.hidden = false;
    ctx.place({});
  }, () => {});
  root.replaceChildren(el('div', { class: 'o-pad' },
    el('div', { class: 'h-top' }, el('div', { style: 'flex:1;min-width:0' }, el('h2', { class: 'o-title', text: data.host }), el('p', { class: 'o-note', text: t('shield.on') })), toggle),
    body, note,
    !data.all && el('button', { class: 'o-link', style: 'margin-top:10px', text: t('shield.settings'), onclick: () => ctx.pick({ settings: true }) }),
    line(safe ? 'lock' : local ? 'file' : data.safety ? 'lockoff' : 'globe', t(local ? 'shield.local' : `shield.${data.safety || 'unknown'}`, { host: data.host }), !safe && data.safety), distrust, kept));
  toggle.ariaChecked = on;
  toggle.disabled = !data.all;
  note.hidden = true;
  if (!data.all) { body.hidden = true; note.hidden = false; note.textContent = t('shield.all_off'); note.style.marginTop = '10px'; }
  toggle.focus({ focusVisible: false });
  ctx.call('shield.info', { id: data.id }).then((i) => {
    if (!i || !toggle.isConnected) return;
    on = i.on && data.all;
    count.textContent = nice(i.blocked);
    total.textContent = t('shield.total', { n: nice(i.total) });
    show();
    if (on && i.ready === false) { note.hidden = false; note.textContent = t('shield.loading'); ctx.place({}); }
  }, () => {});
  return {};
}
export function update(m, { t }) {
  if (!count) return;
  if (m.blocked !== undefined) count.textContent = nice(m.blocked);
  if (m.total !== undefined) total.textContent = t('shield.total', { n: nice(m.total) });
}
