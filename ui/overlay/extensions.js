// Erweiterungen: Liste hinter dem Puzzleteil, Frage vor dem Hinzufügen, Meldung danach.
import { icon } from '../bar/icons.js';
import { rightRows, problem } from '../extensions-words.js';
import sheet from './extensions.css' with { type: 'css' };
import { el } from './dom.js';
document.adoptedStyleSheets.push(sheet);

let pending = false; // Es liegt ein geprüftes Paket bereit, auf das noch niemand geantwortet hat.
let call = null;

const face = (src, big) => (src ? el('img', { class: big ? 'x-face big' : 'x-face', src, alt: '', draggable: 'false' }) : el('span', { class: big ? 'x-face big' : 'x-face' }, icon('puzzle')));

export function render(root, data, ctx) {
  call = ctx.call;
  return { list, add, done }[data.mode](root, data, ctx) ?? {};
}
export function leave() {
  if (pending) call('ext.forget');
  pending = false;
}

function list(root, data, ctx) {
  const { t } = ctx;
  const row = (e) => {
    const usable = !data.later && e.on && (e.action || e.options);
    const note = e.waiting ? t('ext.more_short') : !e.on ? t('ext.off') : data.later ? t('ext.later_short') : !e.action ? t('ext.quiet') : '';
    const pin = e.on && e.action && el('button', { class: 'o-icon x-pin', 'aria-pressed': String(e.pinned), title: t('ext.pin', { name: e.name }), 'aria-label': t('ext.pin', { name: e.name }) }, icon('pin'));
    if (pin) pin.onclick = () => { e.pinned = !e.pinned; pin.ariaPressed = String(e.pinned); ctx.call('ext.pin', { id: e.id, on: e.pinned }); };
    return el('div', { class: 'x-row' }, el('button', { class: 'x-open', 'aria-disabled': usable || e.waiting ? undefined : 'true', onclick: () => {
      if (e.waiting) ctx.pick({ manage: true }); else if (usable) ctx.pick(e.action ? { open: e.id } : { options: e.id });
    } }, face(e.icon), el('span', { class: 'x-name' }, el('span', { text: e.name, title: e.name }), note && el('small', { text: note }))), pin);
  };
  const rows = el('div', { class: 'x-list' }, ...data.list.map(row));
  root.replaceChildren(el('div', {}, el('h2', { class: 'o-title x-head', text: t('ext.title') }), rows, el('div', { class: 'm-sep' }), el('div', { class: 'x-foot' }, el('button', { class: 'm-item', onclick: () => ctx.pick({ manage: true }) }, icon('settings'), el('span', { class: 'm-label', text: t('ext.manage') })))));
  const stops = [...root.querySelectorAll('.x-open, .m-item')];
  root.firstElementChild.onkeydown = (e) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    stops.at((stops.indexOf(document.activeElement?.closest('.x-row')?.firstChild ?? document.activeElement) + step) % stops.length)?.focus();
  };
  stops[0].focus({ focusVisible: false });
}

function add(root, data, ctx) {
  const { t } = ctx, { brand } = data;
  const show = (...parts) => { root.replaceChildren(el('div', { class: 'o-pad x-add', role: 'dialog', 'aria-labelledby': 'x-title', tabindex: '-1' }, ...parts)); root.firstChild.focus({ focusVisible: false }); ctx.place({}); };
  const title = (text) => el('h2', { class: 'o-title', id: 'x-title', text });
  const button = (text, onclick, main) => el('button', { class: `o-btn${main ? ' main' : ''}`, text, onclick });
  const cancel = () => button(t('ext.no'), () => ctx.hide());
  const failed = (e) => show(title(problem(e, brand)), el('div', { class: 'o-row o-end x-act' }, button(t('ext.close'), () => ctx.hide()), button(t('ext.retry'), look, true)));

  function look() {
    show(title(t('ext.checking')), el('p', { class: 'o-note', text: t('ext.checking_note', { brand }) }), el('div', { class: 'x-wait', 'aria-hidden': 'true' }, el('i')), el('div', { class: 'o-row o-end x-act' }, cancel()));
    const here = root.firstChild;
    ctx.call('ext.look', { url: data.url }).then((found) => {
      if (!here.isConnected) return ctx.call('ext.forget');
      pending = true;
      question(found);
    }, (e) => here.isConnected && failed(e));
  }
  function question(e) {
    const yes = button(t('ext.yes'), () => {
      if (yes.ariaBusy) return;
      yes.style.minWidth = `${yes.offsetWidth}px`;
      yes.ariaBusy = 'true';
      yes.textContent = t('ext.adding');
      pending = false;
      ctx.call('ext.install', { id: e.id }).then(() => ctx.hide(), (err) => failed(err));
    }, true);
    show(
      el('div', { class: 'x-top' }, face(e.icon, true), el('div', {}, title(t(e.installed ? 'ext.replace' : 'ext.ask', { name: e.name })), el('p', { class: 'o-note', text: t('ext.version', { v: e.version }) }))),
      el('p', { class: 'x-may', text: t('ext.may') }), el('ul', { class: 'x-rights', tabindex: '0' }, ...rightRows(e.rights)),
      e.later && el('p', { class: 'o-note', text: t('ext.later', { brand }) }),
      el('div', { class: 'o-row o-end x-act' }, cancel(), yes));
    // Aufgeklappt ist die Liste höher, sonst lägen die Knöpfe außerhalb.
    root.querySelector('details')?.addEventListener('toggle', () => ctx.place({}));
  }
  look();
}

function done(root, data, ctx) {
  const { t } = ctx, { failed, later, brand } = data;
  const note = failed ? t('ext.failed_note') : later ? t('ext.later_note', { brand }) : [t(data.action ? 'ext.done_note' : 'ext.done_quiet'), data.open && t('ext.done_open')].filter(Boolean).join(' ');
  root.replaceChildren(el('div', { class: 'o-pad', role: 'status' }, el('div', { class: 'x-top' }, face(data.icon, true), el('div', {},
    el('h2', { class: 'o-title', text: t(failed ? 'ext.failed' : later ? 'ext.later_done' : 'ext.done', { name: data.name }) }), el('p', { class: 'o-note', text: note }))),
  later && el('div', { class: 'o-row o-end x-act' }, el('button', { class: 'o-btn', text: t('ext.start'), onclick: () => ctx.pick({ start: true }) }))));
}
