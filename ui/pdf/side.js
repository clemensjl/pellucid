// Seitenspalte: Miniaturen und Inhaltsverzeichnis. Lädt erst, wenn sie aufgeht.
import { t, add } from '/i18n.js';
import { S, on, emit, ask, goTo, side, bar, extras, soon } from '/pdf/pdf.js';
import { target } from '/pdf/read.js';

add({ 'pdf.thumbs': 'Seiten', 'pdf.outline': 'Inhalt', 'pdf.outline.none': 'Dieses PDF hat kein Inhaltsverzeichnis.', 'pdf.open': 'Aufklappen' }, { 'pdf.thumbs': 'Pages', 'pdf.outline': 'Contents', 'pdf.outline.none': 'This PDF has no table of contents.', 'pdf.open': 'Expand' });
const make = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e; };

const WIDE = 132, HIGH = 176, CELL = HIGH + 34;
const tabs = make('div', 'tabs'), list = make('div', 'thumbs'), inner = make('div', 'inner'), tree = make('div', 'tree');
tabs.role = 'tablist';
const tab = (key, panel) => {
  const b = make('button', '', t(key)); b.type = 'button'; b.role = 'tab'; panel.role = panel === list ? 'listbox' : 'tabpanel'; panel.ariaLabel = t(key);
  b.addEventListener('click', () => show(panel)); b.panel = panel; tabs.append(b); return b;
};
tab('pdf.thumbs', list); tab('pdf.outline', tree);
tabs.addEventListener('keydown', (e) => { if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return; const o = document.activeElement === tabs.firstChild ? tabs.lastChild : tabs.firstChild; o.focus(); o.click(); });
list.tabIndex = 0; list.ariaMultiSelectable = 'true';
list.append(inner);
side.append(tabs, list, tree);

/** Gewählte Seiten, für das Bearbeiten. */
export const chosen = new Set();
export let focused = 0;
export { list, inner, CELL };
export const told = { done: false };

function show(panel) {
  for (const b of tabs.children) { b.ariaSelected = String(b.panel === panel); b.tabIndex = b.panel === panel ? 0 : -1; b.panel.hidden = b.panel !== panel; }
  if (panel === tree) outline(); else { follow(); cells(); }
}
export function toggle() {
  side.hidden = !side.hidden;
  bar.querySelector('[data-name=side]').ariaExpanded = String(!side.hidden);
  if (!side.hidden) { if (![...tabs.children].some((b) => b.ariaSelected === 'true')) show(list); else cells(); }
  else for (const e of extras) if (e.thumb) extras.delete(e);
}

const shown = new Map();
function cell(p) {
  const e = make('div', 'thumb'), paper = make('div', 'paper'), nr = make('span', 'nr');
  e.role = 'option'; e.page = p; e.append(paper, nr); e.paper = paper; e.nr = nr;
  shown.set(p, e);
  inner.append(e);
  emit('cell', e);
  return e;
}
export function cells() {
  if (side.hidden || list.hidden) return;
  inner.style.height = `${S.pages.length * CELL + 8}px`;
  const from = Math.max(0, Math.floor(list.scrollTop / CELL) - 1), to = Math.min(S.pages.length - 1, Math.ceil((list.scrollTop + list.clientHeight) / CELL) + 1);
  for (const [p, e] of shown) if (p.nr < from || p.nr > to || S.pages[p.nr] !== p) { e.remove(); shown.delete(p); }
  for (const x of extras) if (x.thumb && !shown.has(x.page)) extras.delete(x);
  for (let i = from; i <= to; i++) {
    const p = S.pages[i], e = shown.get(p) ?? cell(p), k = Math.min(WIDE / p.w, HIGH / p.h), w = Math.round(p.w * k), h = Math.round(p.h * k);
    e.style.transform = `translateY(${i * CELL + 8}px)`;
    e.paper.style.cssText = `width:${w}px;height:${h}px`;
    e.nr.textContent = i + 1; e.ariaLabel = t('pdf.page.n', { n: i + 1 }); e.id = `thumb-${i}`;
    e.classList.toggle('now', i === S.current); e.ariaSelected = String(chosen.has(p)); e.classList.toggle('focus', i === focused);
    if (p.thumb) { if (p.thumb.parentNode !== e.paper) e.paper.replaceChildren(p.thumb); }
    if ((!p.thumb || p.thumb.old) && ![...extras].some((x) => x.thumb && x.page === p)) {
      const d = devicePixelRatio;
      extras.add({ thumb: true, page: p, w: Math.round(w * d), h: Math.round(h * d), done(c) { p.thumb = c; e.paper.replaceChildren(c); } });
      soon();
    }
  }
  list.setAttribute('aria-activedescendant', `thumb-${focused}`);
}
function follow() {
  const y = S.current * CELL;
  if (y < list.scrollTop || y + CELL > list.scrollTop + list.clientHeight) list.scrollTop = y - list.clientHeight / 2 + CELL / 2;
}
let busy = false;
list.addEventListener('scroll', () => { if (!busy) { busy = true; requestAnimationFrame(() => { busy = false; cells(); }); } }, { passive: true });
new ResizeObserver(cells).observe(list);
on('current', () => { if (side.hidden || list.hidden) return; if (!list.contains(document.activeElement)) { focused = S.current; follow(); } cells(); });
on('opened', cells);
on('pages', () => { for (const p of chosen) if (!S.pages.includes(p)) chosen.delete(p); focused = Math.min(focused, S.pages.length - 1); cells(); });
on('moved', () => { for (const p of S.pages) if (p.thumb) p.thumb.old = true; cells(); });
on('changed', (p) => { if (p.thumb) p.thumb.old = true; cells(); });

export function focusThumb(i, keep = false) {
  focused = Math.max(0, Math.min(S.pages.length - 1, i));
  if (!keep) { chosen.clear(); chosen.add(S.pages[focused]); }
  const y = focused * CELL;
  if (y < list.scrollTop) list.scrollTop = y; else if (y + CELL + 8 > list.scrollTop + list.clientHeight) list.scrollTop = y + CELL + 8 - list.clientHeight;
  cells(); emit('chosen');
}
list.addEventListener('click', (e) => {
  const c = e.target.closest('.thumb');
  if (!c || e.target.closest('button')) return;
  const i = c.page.nr;
  if (e.shiftKey) { const [a, b] = [Math.min(i, focused), Math.max(i, focused)]; for (let k = a; k <= b; k++) chosen.add(S.pages[k]); focusThumb(i, true); }
  else if (e.ctrlKey) { chosen.has(c.page) ? chosen.delete(c.page) : chosen.add(c.page); focusThumb(i, true); }
  else { focusThumb(i); goTo(i); }
});
list.addEventListener('keydown', (e) => {
  if (e.altKey || e.ctrlKey) return;
  const to = { ArrowDown: focused + 1, ArrowUp: focused - 1, Home: 0, End: S.pages.length - 1, PageDown: focused + 4, PageUp: focused - 4 }[e.key];
  if (to !== undefined) focusThumb(to); else if (e.key === 'Enter' || e.key === ' ') goTo(focused); else return;
  e.preventDefault(); e.stopPropagation();
});

let drawn = false;
async function outline() {
  if (drawn) return;
  drawn = true;
  const branch = (nodes, depth) => {
    const ul = make('ul');
    for (const n of nodes) {
      const li = make('li'), row = make('div', 'row'), b = make('button', 'name', n.t || '…');
      b.type = 'button'; b.title = n.t; b.disabled = !n.to; b.style.paddingLeft = `${8 + depth * 14}px`;
      b.addEventListener('click', () => target(n.to));
      row.append(b); li.append(row);
      if (n.in.length) {
        const more = make('button', 'open'); more.type = 'button'; more.ariaLabel = `${t('pdf.open')}: ${n.t}`;
        let sub = null;
        const set = (on) => { more.ariaExpanded = String(on); if (on && !sub) { sub = branch(n.in, depth + 1); li.append(sub); } if (sub) sub.hidden = !on; };
        more.addEventListener('click', () => set(more.ariaExpanded !== 'true'));
        row.append(more); set(depth === 0 && nodes.length < 12);
      }
      ul.append(li);
    }
    return ul;
  };
  try { const nodes = await ask('outline'); tree.replaceChildren(nodes.length ? branch(nodes, 0) : make('p', 'none', t('pdf.outline.none'))); } catch { drawn = false; }
}
on('opened', () => { drawn = false; if (!side.hidden && !tree.hidden) outline(); });
on('pages', () => { drawn = false; if (!side.hidden && !tree.hidden) outline(); });
