// Leiste an markiertem Text. Gegenstelle: ui/assistant/selection_host.js
import { call, on } from '../ipc.js';
import { add, t } from '../i18n.js';
import '../assistant/texts.js';
import { el, icon, copyButton, css } from '../assistant/dom.js';
import { stream, withoutCites } from '../assistant/markdown.js';

add({
  'sel.explain': 'Erklären', 'sel.translate': 'Übersetzen', 'sel.ask': 'Fragen', 'sel.rewrite': 'Umschreiben', 'sel.shorten': 'Kürzen', 'sel.fix': 'Fehler ausbessern',
  'sel.close': 'Schließen', 'sel.hidden': 'Ausgeblendet.', 'sel.never': 'Nie mehr zeigen', 'sel.bar': 'Markierter Text',
  'sel.running': 'Einen Moment', 'sel.stop': 'Stopp', 'sel.stopped': 'Angehalten, der Text ist unvollständig.', 'sel.replace': 'Ersetzen', 'sel.again': 'Nochmal', 'sel.more': 'Weiter fragen',
  'sel.to': 'Nur der markierte Text geht an {name}.', 'sel.local': 'Bleibt auf diesem PC ({name}).',
  'sel.lost': 'Das Eingabefeld ist nicht mehr da. Kopiere den Text stattdessen.', 'sel.same': 'Keine Fehler gefunden.', 'sel.empty': 'Es kam keine Antwort zurück.',
  'sel.err.auth': 'Der Anbieter braucht eine neue Anmeldung. Öffne den Assistenten mit Strg+E.', 'sel.err.limit': 'Das Limit des Anbieters ist erreicht. Versuch es später nochmal.', 'sel.err.offline': 'Der Anbieter ist nicht erreichbar.', 'sel.err.missing': 'Der Anbieter ist nicht eingerichtet. Öffne den Assistenten mit Strg+E.', 'sel.err.other': 'Das hat nicht geklappt.',
}, {
  'sel.explain': 'Explain', 'sel.translate': 'Translate', 'sel.ask': 'Ask', 'sel.rewrite': 'Rewrite', 'sel.shorten': 'Shorten', 'sel.fix': 'Fix mistakes',
  'sel.close': 'Close', 'sel.hidden': 'Hidden.', 'sel.never': 'Never show again', 'sel.bar': 'Selected text',
  'sel.running': 'One moment', 'sel.stop': 'Stop', 'sel.stopped': 'Stopped. The text is incomplete.', 'sel.replace': 'Replace', 'sel.again': 'Try again', 'sel.more': 'Ask a follow-up',
  'sel.to': 'Only the selected text is sent to {name}.', 'sel.local': 'Stays on this PC ({name}).',
  'sel.lost': 'The text field is no longer there. Copy the text instead.', 'sel.same': 'No mistakes found.', 'sel.empty': 'No response received.',
  'sel.err.auth': 'You need to sign in to your provider again. Open the assistant with Ctrl+E.', 'sel.err.limit': 'You’ve reached your provider’s limit. Try again later.', 'sel.err.offline': 'Can’t reach your provider.', 'sel.err.missing': 'Your provider isn’t set up. Open the assistant with Ctrl+E.', 'sel.err.other': 'That didn’t work.',
});

const READ = ['explain', 'translate'], WRITE = ['rewrite', 'shorten', 'fix', 'translate'];
const KNOWN = ['auth', 'limit', 'offline', 'missing'];
const PANEL = 380;
let clean = () => {};

export function render(root, data) {
  clean();
  css(new URL('../assistant/assistant.css', import.meta.url).href);
  css(new URL('./selection.css', import.meta.url).href);
  const send = (what, more = {}) => call('overlay.pick', { from: 'selection', nr: data.nr, do: what, ...more });
  const off = [];
  let id = 0, text = '', name = '', settle = 0;

  const bar = el('div', { class: 'sel-bar', role: 'toolbar', 'aria-label': t('sel.bar') });
  const view = el('div', { class: 'sel-view', hidden: true });
  const shell = el('div', { class: 'sel' }, bar, view);
  root.style.width = '';
  root.replaceChildren(shell);

  const x = () => el('button', { type: 'button', class: 'sel-x', 'aria-label': t('sel.close'), title: t('sel.close'), onclick: dismiss }, icon('close'));
  bar.append(...(data.editable ? WRITE : READ).map((n) => el('button', { type: 'button', text: t(`sel.${n}`), onclick: () => start(n) })),
    ...(data.editable ? [] : [el('button', { type: 'button', text: t('sel.ask'), onclick: () => send('ask') })]), x());

  function dismiss() {
    if (!view.hidden) return send('close');
    bar.replaceChildren(el('span', { class: 'sel-gone', text: t('sel.hidden') }), el('button', { type: 'button', text: t('sel.never'), onclick: () => send('off') }));
    place();
    settle = setTimeout(() => send('close'), 3500);
  }

  /** Größe nach Inhalt, unter der Markierung oder darüber, wenn unten kein Platz ist. */
  function size() {
    const wide = !view.hidden;
    shell.style.width = wide ? `${Math.min(PANEL, data.bounds.w - 16)}px` : 'max-content';
    const w = Math.ceil(shell.offsetWidth), h = Math.ceil(shell.offsetHeight);
    const left = Math.max(8, Math.min(data.x - 12, data.bounds.w - w - 8));
    const over = data.y - h - 36;
    return { x: left, y: data.y + h > data.bounds.h - 8 && over > 8 ? over : data.y, w, h };
  }
  let last = '';
  function place() {
    const at = size(), key = Object.values(at).join();
    if (key !== last) { last = key; call('overlay.place', { nr: data.nr, ...at }); }
    return at;
  }

  function start(n) {
    name = n;
    text = '';
    id++;
    clearTimeout(settle);
    const editing = data.editable;
    const status = el('span', { class: 'sel-status' }, el('span', { class: 'as-ring', 'aria-hidden': 'true' }), el('span', { text: t('sel.running') }));
    const out = el('div', { class: 'as-md sel-out', tabindex: 0, 'aria-live': 'polite' });
    const note = el('p', { class: 'sel-note', text: data.target ? t(data.target.local ? 'sel.local' : 'sel.to', { name: data.target.name }) : '' });
    const buttons = el('div', { class: 'sel-buttons' }, el('button', { type: 'button', class: 'as-line', text: t('sel.stop'), onclick: () => { send('stop'); finish(null, true); } }));
    // Ersatztext wird wortwörtlich gezeigt, Erklärungen als gegliederter Text.
    const draw = stream(out, { t, link: (url) => call('tab.new', { url }), cite: () => el('span') });
    const paint = (live) => {
      if (editing) out.textContent = text.trimStart(); else draw(text.trimStart(), live);
      if (live) out.scrollTop = out.scrollHeight;
      place();
    };
    view.replaceChildren(el('div', { class: 'sel-head' }, el('strong', { text: t(`sel.${n}`) }), status, x()), out, note, buttons);
    view.hidden = false;
    bar.hidden = true;
    place();
    let frame = 0;
    view.onText = (piece) => { text += piece; frame ||= requestAnimationFrame(() => { frame = 0; paint(true); }); };
    view.onDone = finish;
    view.onLost = () => { note.textContent = t('sel.lost'); note.toggleAttribute('data-bad', true); place(); };
    function finish(error, stopped = false) {
      cancelAnimationFrame(frame);
      view.onText = view.onDone = () => {};
      status.remove();
      paint(false);
      out.scrollTop = 0;
      const result = text.trim();
      const again = el('button', { type: 'button', class: 'as-line', text: t('sel.again'), onclick: () => start(n) });
      if (error) { note.textContent = t(`sel.err.${KNOWN.includes(error.kind) ? error.kind : 'other'}`); note.toggleAttribute('data-bad', true); }
      else if (stopped) note.textContent = t('sel.stopped');
      else if (!result) note.textContent = t('sel.empty');
      else if (n === 'fix' && result === data.text.trim()) note.textContent = t('sel.same');
      const usable = result && !error;
      // Leerraum am Rand der Markierung gehört zum Text darum herum und bleibt.
      const whole = /^\s*/.exec(data.text)[0] + result + /\s*$/.exec(data.text)[0];
      // Ein abgebrochener Text darf nie den ganzen ersetzen.
      buttons.replaceChildren(
        ...(usable && editing && !stopped ? [el('button', { type: 'button', class: 'as-solid', text: t('sel.replace'), onclick: () => send('replace', { id, text: whole }) })] : []),
        ...(usable && editing ? [again] : []),
        ...(usable ? [copyButton(t, () => (editing ? result : withoutCites(result)))] : []),
        ...(usable && !editing && !stopped ? [el('button', { type: 'button', class: 'as-quiet', text: t('sel.more'), onclick: () => send('ask') })] : editing && usable ? [] : [again]));
      out.hidden = !result;
      place();
    }
    send('run', { id, name });
  }

  off.push(on('overlay.post', (p) => {
    if (p?.to !== 'selection' || p.id !== id) return;
    if (p.type === 'text') view.onText?.(p.text);
    if (p.type === 'done') view.onDone?.(p.error);
    if (p.type === 'lost') view.onLost?.();
  }));
  const gone = () => { clean(); send('gone'); };
  off.push(on('overlay.hidden', gone), on('overlay.show', (d) => { if (d.kind !== 'selection') gone(); }));
  const key = (e) => { if (e.key === 'Escape') { e.preventDefault(); send('close'); } };
  document.addEventListener('keydown', key);
  clean = () => { off.forEach((f) => f()); document.removeEventListener('keydown', key); clearTimeout(settle); clean = () => {}; };

  // Die Schrift und das eigene Stylesheet sind beim ersten Mal noch unterwegs.
  requestAnimationFrame(place);
  document.head.querySelector('link[href$="selection.css"]')?.addEventListener('load', place);
  if ((data.editable ? WRITE : READ).includes(data.start)) start(data.start);
  const { w, h } = size();
  last = '';
  return { w, h };
}
