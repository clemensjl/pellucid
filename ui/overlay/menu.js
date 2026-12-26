// Menü aus einer Liste: {id, label, icon?, dot?, url?, hint?, check?, off?} (`off`: true oder der Grund), {sep}, {row: 'zoom'}, {row: 'colors', value, colors}.
// `sub`: Untermenü, das den Platz des Menüs einnimmt. Eine Liste wie oben oder ein Name aus SUBS.
import { icon, siteIcon, hostOf } from '../bar/icons.js';
import { el } from './dom.js';

const SUBS = {
  closed: async ({ call, t }) => (await call('tab.closed')).slice(0, 10).map((c) => ({
    id: `closed:${c.id}`, label: c.whole ? c.name || t('group.unnamed') : c.title || hostOf(c.url),
    ...(c.whole ? { dot: c.color, hint: c.count === 1 ? t('group.tab') : t('group.tabs', { n: c.count }) } : { url: c.url, favicon: c.favicon }),
  })),
};

export function render(root, data, ctx) {
  // Bis die Liste da ist, bleibt das Menü stehen. Ist es inzwischen zu, kommt sie zu spät.
  const open = async (item) => {
    const here = root.firstChild;
    const items = typeof item.sub === 'string' ? await SUBS[item.sub](ctx).catch(() => null) : item.sub;
    if (!items || root.firstChild !== here) return;
    draw(root, { items: [{ back: true, label: item.label }, { sep: true }, ...items], focusFirst: 1 }, ctx, open, () => { draw(root, data, ctx, open, null, item.id); ctx.place(); });
    ctx.place();
  };
  return draw(root, data, ctx, open);
}

function draw(root, data, ctx, open, up, at) {
  const list = el('div', { class: 'm-list', role: 'menu', tabindex: '-1' });
  const pick = (item, newTab) => { if (item.off) return; if (item.back) up(); else if (item.sub) open(item); else ctx.pick({ id: item.id, newTab }); };
  for (const item of data.items) {
    if (item.sep) { list.append(el('div', { class: 'm-sep', role: 'separator' })); continue; }
    if (item.row === 'zoom') { list.append(zoom(item, ctx)); continue; }
    if (item.row === 'colors') { list.append(colors(item, ctx)); continue; }
    const node = el('button', {
      class: 'm-item', tabindex: '-1', role: item.check === undefined ? 'menuitem' : 'menuitemcheckbox', 'aria-checked': item.check === undefined ? undefined : String(item.check), 'aria-disabled': item.off ? 'true' : undefined, 'aria-haspopup': item.sub ? 'menu' : undefined, 'aria-label': item.back ? ctx.t('menu.back', { name: item.label }) : undefined, 'data-id': item.id, title: typeof item.off === 'string' ? item.off : undefined,
      onclick: (e) => pick(item, e.ctrlKey), onauxclick: (e) => { if (e.button === 1 && item.url) pick(item, true); },
    }, item.back ? icon('back') : item.url ? siteIcon(item.favicon ?? '', item.url) : item.dot ? el('i', { class: 'm-dot', style: tone(item.dot) }) : icon(item.icon ?? 'none'), el('span', { class: 'm-label', text: item.label }), item.sub ? icon('forward') : item.check ? icon('check') : item.hint && el('span', { class: 'm-hint', text: item.hint }));
    if (!item.url && !item.icon && !item.dot && !item.back) node.firstChild.style.visibility = 'hidden';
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
    else if (e.key === 'ArrowRight' && document.activeElement?.ariaHasPopup === 'menu') document.activeElement.click();
    else if (e.key === 'ArrowLeft' && up) up();
    else if (e.key === 'Home') go(0);
    else if (e.key === 'End') go(-1);
    else if (e.key.length === 1 && e.key !== ' ' && !e.ctrlKey) {
      word = e.timeStamp - wordAt < 700 ? word + e.key.toLowerCase() : e.key.toLowerCase();
      wordAt = e.timeStamp;
      all.find((b) => b.textContent.trim().toLowerCase().startsWith(word))?.focus();
    } else return;
    e.preventDefault();
  };
  const first = at ? list.querySelector(`[data-id="${CSS.escape(at)}"]`) : data.focusFirst && stops()[data.focusFirst === true ? 0 : data.focusFirst];
  (first || list).focus();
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
  return el('div', { class: `m-zoom${item.off ? ' off' : ''}`, role: 'group', 'aria-label': ctx.t('menu.zoom'), title: typeof item.off === 'string' ? item.off : undefined }, icon('zoom'), el('span', { class: 'm-label', text: ctx.t('menu.zoom') }),
    button('minus', 'menu.out', () => set(-1)), out, button('plus', 'menu.in', () => set(1)), el('i'), full);
}
