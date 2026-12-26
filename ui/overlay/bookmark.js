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
  const folder = el('input', { class: 'b-input', id: 'b-folder', type: 'text', spellcheck: 'false', autocomplete: 'off', placeholder: t('bm.folder_name'), 'aria-label': t('bm.folder_name'), hidden: true });
  name.value = data.title;
  folder.value = data.folder ?? '';
  // Erst die Ordner, die es gibt. Das Textfeld kommt nur für einen neuen.
  const choose = (f) => { folder.hidden = true; folder.value = f; mark(); save(); ctx.place({}); };
  const chip = (text, f) => { const b = el('button', { type: 'button', class: 'b-folder', text, title: text, onclick: () => choose(f) }); b.folder = f; return b; };
  const fresh = el('button', { type: 'button', class: 'b-folder', text: t('bm.folder_new'), onclick: () => { folder.hidden = false; folder.value = ''; mark(); save(); folder.focus(); ctx.place({}); } });
  const chips = [chip(t('bm.folder_none'), ''), ...data.folders.map((f) => chip(f, f))];
  const where = el('p', { class: 'o-note' });
  const mark = () => {
    const now = folder.value.trim();
    for (const c of chips) c.ariaPressed = folder.hidden && c.folder === folder.value;
    fresh.ariaPressed = !folder.hidden;
    where.textContent = now ? t('bm.where_in', { folder: now }) : t('bm.where');
  };
  folder.oninput = () => { mark(); save(); ctx.place({}); };
  mark();
  // Speichert mit, während man tippt. So geht beim Danebenklicken nichts verloren.
  const save = () => put({ url: data.url, title: name.value.trim() || data.title, folder: folder.value.trim(), on: true }, ctx);
  name.oninput = save;
  const form = el('form', { class: 'o-pad', onsubmit: (e) => { e.preventDefault(); save(); ctx.hide(); } },
    el('h2', { class: 'o-title', text: t(data.known ? 'addr.starred' : 'bm.saved') }),
    where,
    el('label', { class: 'b-label', for: 'b-name', text: t('bm.name') }), name,
    el('div', { class: 'b-label', id: 'b-where', text: t('bm.folder') }),
    el('div', { class: 'b-folders', role: 'group', 'aria-labelledby': 'b-where' }, ...chips, fresh), folder,
    el('div', { class: 'o-row o-end', style: 'margin-top:16px' },
      el('button', { type: 'button', class: 'o-btn', text: t('bm.remove'), onclick: () => { put({ url: data.url, on: false }, ctx); ctx.hide(); } }),
      el('button', { class: 'o-btn main', text: t('bm.done') })));
  root.replaceChildren(form);
  name.focus();
  name.select();
  return {};
}
