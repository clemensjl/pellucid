// Bausteine für Seiten und Setup. Fremder Text landet hier immer als Textknoten, nie als HTML.
import sheet from './kit.css' with { type: 'css' };
import { svg } from './wordmark.js';
import { language } from '../i18n.js';

export function style(s) { if (!document.adoptedStyleSheets.includes(s)) document.adoptedStyleSheets.push(s); }
style(sheet);

/** h('button.pg-btn.main', {onclick}, 'Text', knoten) */
export function h(tag, props = {}, ...kids) {
  const [name, ...cls] = tag.split('.');
  const e = document.createElement(name);
  if (cls.length) e.className = cls.join(' ');
  for (const [k, v] of Object.entries(props)) {
    if (v == null) continue;
    if (k.startsWith('aria-') || k.startsWith('data-') || k === 'role' || k === 'for' || k === 'list') e.setAttribute(k, v);
    else e[k] = v;
  }
  e.append(...kids.flat().filter((k) => k != null && k !== false));
  return e;
}

const ICONS = {
  search: 'M10.8 17.1a6.3 6.3 0 1 0 0-12.6 6.3 6.3 0 0 0 0 12.6zM15.4 15.4l4.6 4.6', down: 'M7 10l5 5 5-5', go: 'M5 12h13M13 6.5l5.5 5.5-5.5 5.5',
  close: 'M6.5 6.5l11 11M17.5 6.5l-11 11', check: 'M5.5 12.5l4.2 4.2 8.8-9.2', trash: 'M5 7h14M10 7V4.8h4V7M7 7l.8 12.2h8.4L17 7M10.3 10.5v5.5M13.7 10.5v5.5',
  clock: 'M12 20a8 8 0 1 0 0-16 8 8 0 0 0 0 16zM12 7.8V12l2.8 2', star: 'M12 4.2l2.4 4.9 5.4.8-3.9 3.8.9 5.4-4.8-2.6-4.8 2.6.9-5.4-3.9-3.8 5.4-.8z',
  globe: 'M12 20a8 8 0 1 0 0-16 8 8 0 0 0 0 16zM4 12h16M12 4c2.4 2.3 3.4 5 3.4 8s-1 5.700-3.400 8c-2.400-2.300-3.400-5-3.400-8s1-5.700 3.400-8z',
  folder: 'M4 18V6.500h5.500l2 2.300H20V18z', pause: 'M9 6v12M15 6v12', play: 'M8 5.800l10 6.200-10 6.200z', file: 'M7 4h6.500L18 8.500V20H7zM13.500 4v4.500H18',
  puzzle: 'M5 9.900V8.100C5 7 5.900 6.200 6.900 6.200h2.300a2.400 2.400 0 1 1 4.800 0h2.300c1 0 1.900.8 1.900 1.900v2.300a2.400 2.400 0 1 1 0 4.800v2.300c0 1-.9 1.900-1.900 1.900H6.900c-1 0-1.900-.9-1.900-1.900v-2.800a2.400 2.400 0 1 0 0-4.800z',
  retry: 'M18.500 9.500A7 7 0 1 0 19 13M19 5v4.700h-4.700', warn: 'M12 4.500l8.500 15h-17zM12 10v4.500M12 17v.200',
};
export const icon = (name) => svg('svg', { viewBox: '0 0 24 24', class: 'pg-ic', 'aria-hidden': 'true' }, svg('path', { d: ICONS[name] }));

export const locale = () => (language() === 'de' ? 'de-DE' : 'en-US');
export const clock = (time) => new Date(time).toLocaleTimeString(locale(), { timeStyle: 'short' });
export const num = (n) => Number(n || 0).toLocaleString(locale());
export const hostOf = (url) => { try { return new URL(url).host.replace(/^www\./, ''); } catch { return url; } };
export const debounce = (f, ms) => { let id; return (...a) => { clearTimeout(id); id = setTimeout(f, ms, ...a); }; };

/** Kleines Zeichen für eine Website: ihr Symbol, sonst ihr Anfangsbuchstabe. */
export function site(url, favicon) {
  const letter = h('span.pg-site', { 'aria-hidden': 'true' }, (hostOf(url).match(/[\p{L}\p{N}]/u)?.[0] ?? '?').toUpperCase());
  if (favicon) { const img = h('img', { alt: '', onload: () => letter.replaceChildren(img), src: favicon }); }
  return letter;
}

/** Öffnen wie ein Link: Klick hier, Mitteltaste oder Strg im neuen Tab. */
export const opens = (ctx, url) => ({
  onclick: (e) => (e.ctrlKey || e.metaKey ? ctx.call('tab.new', { url, background: true }) : ctx.go(url)),
  onauxclick: (e) => { if (e.button === 1) { e.preventDefault(); ctx.call('tab.new', { url, background: true }); } },
  onmousedown: (e) => { if (e.button === 1) e.preventDefault(); },
});

/** Knopf, der während seiner Arbeit gesperrt ist und das auch sagt. Ein zweiter Druck bleibt folgenlos, sein Versprechen offen. */
export function busy(btn, label, work) {
  if (btn.ariaBusy === 'true') return new Promise(() => {});
  const before = [...btn.childNodes];
  btn.style.minWidth = `${btn.offsetWidth}px`;
  btn.ariaBusy = 'true';
  btn.replaceChildren(label);
  return Promise.resolve().then(work).finally(() => { btn.ariaBusy = null; btn.replaceChildren(...before); });
}

let box, current;
/** Meldung unten. Was sie meldet, ist schon passiert, `undo` macht es rückgängig. */
export function toast(ctx, text, { undo } = {}) {
  flush();
  box ??= h('div.pg-toasts', { role: 'status' });
  if (!box.isConnected) document.body.append(box);
  const life = undo ? 7000 : 4000;
  const end = (f) => { if (current !== me) return; current = null; clearTimeout(me.timer); el.classList.add('out'); setTimeout(() => el.remove(), 160); return f?.(); };
  const el = h('div.pg-toast', { onmouseenter: () => { clearTimeout(me.timer); el.classList.add('hold'); }, onmouseleave: () => { el.classList.remove('hold'); start(); } }, h('span', {}, text),
    undo && h('button.pg-link', { onclick: () => end(undo) }, ctx.t('pg.undo')));
  if (undo) el.append(h('i.pg-toast-time', { 'aria-hidden': 'true' }));
  const me = { flush: () => end(), timer: 0 };
  const start = () => { me.timer = setTimeout(me.flush, life); };
  current = me; start();
  box.append(el);
}
/** Nimmt die Meldung weg, z. B. beim Verlassen der Seite. */
export function flush() { current?.flush(); }

/** Rückfrage nur für Endgültiges. Löst mit true auf, wenn bestätigt wurde. */
export function ask({ title, body, yes, no, danger = true }) {
  return new Promise((done) => {
    const d = h('dialog.pg-dialog', { onclose: () => { d.remove(); done(d.returnValue === 'yes'); }, onclick: (e) => { if (e.target === d) d.close(); } },
      h('form', { method: 'dialog' }, h('h2', { id: 'pg-ask' }, title), body,
        h('div.pg-dialog-act', {}, h('button.pg-btn', { value: 'no' }, no), h(`button.pg-btn.main${danger ? '.danger' : ''}`, { value: 'yes' }, yes))));
    d.setAttribute('aria-labelledby', 'pg-ask');
    document.body.append(d);
    d.showModal();
  });
}

export function choice(name, options, value, change) {
  return h('div.pg-seg', { role: 'radiogroup', 'aria-label': name }, options.map(([v, label]) => h('label', {},
    h('input', { type: 'radio', name: `pg-${name}`, value: v, checked: v === value, onchange: () => change(v) }), h('span', {}, label))));
}
export const toggle = (label, value, change) => h('input.pg-switch', { type: 'checkbox', role: 'switch', checked: value, 'aria-label': label, onchange: (e) => change(e.target.checked, e.target) });
export const select = (label, options, value, change) => h('span.pg-select', {}, h('select', { 'aria-label': label, onchange: (e) => change(e.target.value) },
  options.map(([v, text]) => h('option', { value: v, selected: v === value }, text))), icon('down'));
export const empty = (ic, title, text) => h('div.pg-empty', {}, icon(ic), h('h2', {}, title), h('p', {}, text));
