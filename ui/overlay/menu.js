// Menü aus einer Liste: {id, label, icon?, image?, dot?, url?, hint?, check?, off?, sub?} (`off`: true oder der Grund), {sep}, {row: 'zoom'}, {row: 'colors', value, colors}.
// `sub` ist die Liste eines Untermenüs, sie löst die erste ab, oder ein Name aus SUBS. `fit`: so breit wie der Inhalt.
import { icon, siteIcon, hostOf } from '../bar/icons.js';
import { percent } from '../i18n.js';
import { el } from './dom.js';

/** Untermenüs, deren Einträge erst beim Öffnen geholt werden. */
const SUBS = {
  closed: async ({ call, t }) => (await call('tab.closed')).slice(0, 10).map((c) => ({
    id: `closed:${c.id}`, label: c.whole ? c.name || t('group.unnamed') : c.title || hostOf(c.url),
    ...(c.whole ? { dot: c.color, hint: c.count === 1 ? t('group.tab') : t('group.tabs', { n: c.count }) } : { url: c.url, favicon: c.favicon }),
  })),
};

export function render(root, data, ctx) {
  const size = draw(root, data, ctx, data.items);
  if (data.timing) requestAnimationFrame(() => requestAnimationFrame(() => ctx.call('overlay.seen')));
  return size;
}
/** `from`: Eintrag, zu dem dieses Untermenü gehört. */
function draw(root, data, ctx, items, from) {
  const list = el('div', { class: 'm-list', role: 'menu', tabindex: '-1', 'aria-label': from?.label });
  // Bis eine geholte Liste da ist, bleibt das Menü stehen. Ist es inzwischen zu, kommt sie zu spät.
  const again = async (entries, entry) => {
    const all = typeof entries === 'string' ? await SUBS[entries](ctx).catch(() => null) : entries;
    if (all && root.firstChild === list) ctx.place(draw(root, data, ctx, all, entry));
  };
  const up = () => { again(data.items); root.querySelectorAll('[aria-haspopup]')[from.at]?.focus(); };
  if (from) list.append(el('button', { class: 'm-item m-up', tabindex: '-1', role: 'menuitem', 'aria-label': ctx.t('menu.back', { name: from.label }), onclick: up }, icon('back'), el('span', { class: 'm-label', text: from.label })), el('div', { class: 'm-sep', role: 'separator' }));
  let subs = 0;
  const pick = (item, newTab) => { if (!item.off) ctx.pick({ id: item.id, newTab }); };
  for (const item of items) {
    if (item.sep) { list.append(el('div', { class: 'm-sep', role: 'separator' })); continue; }
    if (item.row === 'zoom') { list.append(zoom(item, ctx)); continue; }
    if (item.row === 'colors') { list.append(colors(item, ctx)); continue; }
    const at = item.sub && subs++;
    const node = el('button', {
      class: 'm-item', 'aria-haspopup': item.sub && 'menu', tabindex: '-1', role: item.check === undefined ? 'menuitem' : 'menuitemcheckbox', 'aria-checked': item.check === undefined ? undefined : String(item.check), 'aria-disabled': item.off ? 'true' : undefined, 'data-id': item.id, title: typeof item.off === 'string' ? item.off : undefined,
      onclick: (e) => (item.sub && !item.off ? again(item.sub, { label: item.label, at }) : pick(item, e.ctrlKey)), onauxclick: (e) => { if (e.button === 1 && item.url) pick(item, true); },
    }, item.url ? siteIcon(item.favicon ?? '', item.url) : item.dot ? el('i', { class: 'm-dot', style: tone(item.dot) }) : item.image ? el('img', { src: item.image, width: 16, height: 16, alt: '' }) : icon(item.icon ?? 'none'), el('span', { class: 'm-label', text: item.label }), item.sub ? icon('forward') : item.check ? icon('check') : item.hint && el('span', { class: 'm-hint', text: item.hint }));
    if (!item.url && !item.icon && !item.dot && !item.image) node.firstChild.style.visibility = 'hidden';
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
    else if (e.key === 'ArrowRight' && document.activeElement?.ariaHasPopup) document.activeElement.click();
    else if (from && (e.key === 'ArrowLeft' || e.key === 'Escape')) up();
    else if (e.key === 'Home') go(0);
    else if (e.key === 'End') go(-1);
    else if (e.key.length === 1 && e.key !== ' ' && !e.ctrlKey) {
      word = e.timeStamp - wordAt < 700 ? word + e.key.toLowerCase() : e.key.toLowerCase();
      wordAt = e.timeStamp;
      // Derselbe Buchstabe noch einmal geht zum nächsten, der so beginnt.
      const same = [...word].every((c) => c === word[0]), rest = same ? [...all.slice(i + 1), ...all.slice(0, i + 1)] : all;
      rest.find((b) => b.textContent.trim().toLowerCase().startsWith(same ? word[0] : word))?.focus();
    } else return;
    e.preventDefault();
  };
  (from ? stops()[1] ?? stops()[0] : data.focusFirst ? stops()[0] : list)?.focus();
  if (!data.fit) return { h: list.scrollHeight };
  root.style.width = 'max-content';
  const w = Math.min(340, Math.max(230, Math.ceil(list.getBoundingClientRect().width)));
  root.style.width = `${w}px`;
  return { w, h: list.scrollHeight };
}

const tone = (name) => `--group: var(--group-${name})`;
function colors(item, ctx) {
  return el('div', { class: 'm-colors', role: 'group', 'aria-label': ctx.t('group.color') }, ...item.colors.map((c) => el('button', {
    tabindex: '-1', role: 'menuitemradio', 'aria-checked': String(c === item.value), 'aria-label': ctx.t(`group.${c}`), title: ctx.t(`group.${c}`), style: tone(c), onclick: () => ctx.pick({ color: c }),
  })));
}

function zoom(item, ctx) {
  const out = el('output', { text: '' });
  const set = (delta) => ctx.call('page.zoom', { delta }).then((r) => { if (!r) return; out.textContent = percent(r.percent); ctx.pick({ percent: r.percent }, true); }, () => {});
  const button = (name, key, act) => el('button', { class: 'o-icon', tabindex: '-1', role: 'menuitem', title: ctx.t(key), 'aria-label': ctx.t(key), 'aria-disabled': item.off ? 'true' : undefined, onclick: () => { if (!item.off) act(); } }, icon(name));
  const full = button('fullscreen', 'menu.full', () => {});
  full.ariaDisabled = null;
  full.onclick = () => ctx.pick({ id: 'full' });
  out.textContent = item.percent ? percent(item.percent) : '';
  return el('div', { class: `m-zoom${item.off ? ' off' : ''}`, role: 'group', 'aria-label': ctx.t('menu.zoom'), title: typeof item.off === 'string' ? item.off : undefined }, icon('zoom'), el('span', { class: 'm-label', text: ctx.t('menu.zoom') }),
    button('minus', 'menu.out', () => set(-1)), out, button('plus', 'menu.in', () => set(1)), el('i'), full);
}
