// Lesezeichen benennen und einordnen. Gespeichert ist es da schon.
import { el } from './dom.js';

/** Genau eine Anfrage zugleich, danach der neueste Stand. So überholt nie ein älterer einen neueren. */
let next = null, busy = false;
async function put(entry, ctx) {
  next = entry;
  if (busy) return;
  busy = true;
  while (next) {
    const now = next;
    next = null;
    // Ohne `nr`, damit die Leisten es auch erfahren, wenn die Fläche schon zu ist.
    await ctx.call('bookmark.set', now).then(() => ctx.call('overlay.pick', { from: 'bookmark', url: now.url, on: now.on })).catch(() => {});
    // Beim schnellen Tippen nicht jeden Buchstaben einzeln schreiben.
    await new Promise((r) => { setTimeout(r, 250); });
  }
  busy = false;
}
export function render(root, data, ctx) {
  const { t } = ctx;
  const name = el('input', { class: 'b-input', id: 'b-name', type: 'text', spellcheck: 'false', autocomplete: 'off' });
  const folder = el('input', { class: 'b-input', id: 'b-folder', type: 'text', spellcheck: 'false', autocomplete: 'off', placeholder: t('bm.folder_none') });
  name.value = data.title;
  folder.value = data.folder ?? '';
  const chips = data.folders.map((f) => el('button', { type: 'button', class: 'b-folder', text: f, title: f, onclick: () => { folder.value = folder.value === f ? '' : f; mark(); save(); } }));
  const mark = () => chips.forEach((c, i) => { c.ariaPressed = data.folders[i] === folder.value; });
  folder.oninput = () => { mark(); save(); };
  mark();
  // Speichert mit, während man tippt. So geht beim Danebenklicken nichts verloren.
  const save = () => put({ url: data.url, title: name.value.trim() || data.title, folder: folder.value.trim(), on: true }, ctx);
  name.oninput = save;
  const form = el('form', { class: 'o-pad', onsubmit: (e) => { e.preventDefault(); save(); ctx.hide(); } },
    el('h2', { class: 'o-title', text: t(data.known ? 'addr.starred' : 'bm.saved') }),
    el('label', { class: 'b-label', for: 'b-name', text: t('bm.name') }), name,
    el('label', { class: 'b-label', for: 'b-folder', text: t('bm.folder') }), folder,
    chips.length > 0 && el('div', { class: 'b-folders' }, ...chips),
    el('div', { class: 'o-row o-end', style: 'margin-top:16px' },
      el('button', { type: 'button', class: 'o-btn', text: t('bm.remove'), onclick: () => { put({ url: data.url, on: false }, ctx); ctx.hide(); } }),
      el('button', { class: 'o-btn main', text: t('bm.done') })));
  root.replaceChildren(form);
  name.focus();
  name.select();
  return {};
}
