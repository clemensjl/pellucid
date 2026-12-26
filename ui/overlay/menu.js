// Menü aus einer Liste: {id, label, icon?, dot?, url?, hint?, check?, off?}, {sep}, {row: 'zoom'}, {row: 'colors', value, colors}.
import { icon, siteIcon } from '../bar/icons.js';
import { el } from './dom.js';

export function render(root, data, ctx) {
  const list = el('div', { class: 'm-list', role: 'menu', tabindex: '-1' });
  const pick = (item, newTab) => { if (!item.off) ctx.pick({ id: item.id, newTab }); };
  for (const item of data.items) {
    if (item.sep) { list.append(el('div', { class: 'm-sep', role: 'separator' })); continue; }
    if (item.row === 'zoom') { list.append(zoom(item, ctx)); continue; }
    if (item.row === 'colors') { list.append(colors(item, ctx)); continue; }
    const node = el('button', {
      class: 'm-item', tabindex: '-1', role: item.check === undefined ? 'menuitem' : 'menuitemcheckbox', 'aria-checked': item.check === undefined ? undefined : String(item.check), 'aria-disabled': item.off ? 'true' : undefined,
      onclick: (e) => pick(item, e.ctrlKey), onauxclick: (e) => { if (e.button === 1 && item.url) pick(item, true); },
    }, item.url ? siteIcon('', item.url) : item.dot ? el('i', { class: 'm-dot', style: tone(item.dot) }) : icon(item.icon ?? 'none'), el('span', { class: 'm-label', text: item.label }), item.check ? icon('check') : item.hint && el('span', { class: 'm-hint', text: item.hint }));
    if (!item.url && !item.icon && !item.dot) node.firstChild.style.visibility = 'hidden';
    list.append(node);
  }
  root.replaceChildren(list);
  const stops = () => [...list.querySelectorAll('button:not([aria-disabled="true"])')];
  list.onpointermove = (e) => { const b = e.target.closest('button'); if (b && b.ariaDisabled !== 'true' && document.activeElement !== b) b.focus(); };
  list.onpointerleave = () => list.focus();
  let word = '', wordAt = 0;
  list.onkeydown = (e) => {
    const all = stops(), i = all.indexOf(document.activeElement);
    const go = (n) => all.at(n % all.length)?.focus();
    const side = document.activeElement?.closest('.m-zoom, .m-colors');
    if (e.key === 'ArrowDown' || (e.key === 'Tab' && !e.shiftKey)) go(side ? all.findLastIndex((b) => side.contains(b)) + 1 : i + 1);
    else if (e.key === 'ArrowUp' || e.key === 'Tab') go(side ? all.findIndex((b) => side.contains(b)) - 1 : i < 0 ? -1 : i - 1);
    else if (e.key === 'ArrowRight' && side) go(i + 1);
    else if (e.key === 'ArrowLeft' && side) go(i - 1);
    else if (e.key === 'Home') go(0);
    else if (e.key === 'End') go(-1);
    else if (e.key.length === 1 && e.key !== ' ' && !e.ctrlKey) {
      word = e.timeStamp - wordAt < 700 ? word + e.key.toLowerCase() : e.key.toLowerCase();
      wordAt = e.timeStamp;
      all.find((b) => b.textContent.trim().toLowerCase().startsWith(word))?.focus();
    } else return;
    e.preventDefault();
  };
  (data.focusFirst ? stops()[0] : list).focus();
  return { h: list.scrollHeight };
}

const tone = (name) => `--group: var(--group-${name})`;
function colors(item, ctx) {
  return el('div', { class: 'm-colors', role: 'group', 'aria-label': ctx.t('group.color') }, ...item.colors.map((c) => el('button', {
    tabindex: '-1', role: 'menuitemradio', 'aria-checked': String(c === item.value), 'aria-label': ctx.t(`group.${c}`), title: ctx.t(`group.${c}`), style: tone(c), onclick: () => ctx.pick({ color: c }),
  })));
}

function zoom(item, ctx) {
  const out = el('output', { text: '' });
  const set = (delta) => ctx.call('page.zoom', { delta }).then((r) => { if (!r) return; out.textContent = `${r.percent} %`; ctx.pick({ percent: r.percent }, true); }, () => {});
  const button = (name, key, act) => el('button', { class: 'o-icon', tabindex: '-1', role: 'menuitem', title: ctx.t(key), 'aria-label': ctx.t(key), 'aria-disabled': item.off ? 'true' : undefined, onclick: () => { if (!item.off) act(); } }, icon(name));
  const full = button('fullscreen', 'menu.full', () => {});
  full.ariaDisabled = null;
  full.onclick = () => ctx.pick({ id: 'full' });
  out.textContent = item.percent ? `${item.percent} %` : '';
  return el('div', { class: `m-zoom${item.off ? ' off' : ''}`, role: 'group', 'aria-label': ctx.t('menu.zoom') }, icon('zoom'), el('span', { class: 'm-label', text: ctx.t('menu.zoom') }),
    button('minus', 'menu.out', () => set(-1)), out, button('plus', 'menu.in', () => set(1)), el('i'), full);
}
