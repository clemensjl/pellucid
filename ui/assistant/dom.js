// Kleine Helfer. Fremder Text kommt nur über textContent in die Seite.
const SVG = 'http://www.w3.org/2000/svg';

/** el('p', {class: 'x', text: '…', onclick: f}, kind, kind) */
export function el(tag, props = {}, ...kids) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (v === undefined || v === null || v === false) continue;
    if (k === 'text') node.textContent = v;
    else if (k.startsWith('on')) node.addEventListener(k.slice(2), v);
    else node.setAttribute(k, v === true ? '' : v);
  }
  node.append(...kids.filter((k) => k !== null && k !== undefined && k !== false));
  return node;
}

const PATHS = {
  close: 'M4 4l8 8M12 4l-8 8',
  plus: 'M8 3v10M3 8h10',
  fresh: 'M7.5 3H4.5A1.5 1.5 0 0 0 3 4.5v7A1.5 1.5 0 0 0 4.5 13h7a1.5 1.5 0 0 0 1.5-1.5v-3M12.3 2.3l1.4 1.4L8.5 8.9l-1.9.5.5-1.9z',
  up: 'M8 13V3.5M3.8 7.7L8 3.5l4.2 4.2',
  down: 'M8 3v9.5M3.8 8.3L8 12.5l4.2-4.2',
  chevron: 'M4.5 6.5L8 10l3.5-3.5',
  copy: 'M6 6V4.2A1.2 1.2 0 0 1 7.2 3h4.6A1.2 1.2 0 0 1 13 4.2v4.6A1.2 1.2 0 0 1 11.8 10H10M4.2 6h4.6A1.2 1.2 0 0 1 10 7.2v4.6A1.2 1.2 0 0 1 8.8 13H4.2A1.2 1.2 0 0 1 3 11.8V7.2A1.2 1.2 0 0 1 4.2 6z',
  check: 'M3.5 8.5l3 3 6-7',
  dash: 'M4 8h8',
  page: 'M4 2.5h5L12 5.5v8H4zM9 2.5v3h3',
  mark: 'M3 5h10M3 8h10M3 11h6',
  open: 'M10 3.5L5.5 8l4.5 4.5',
  redo: 'M12.8 8a4.8 4.8 0 1 1-1.5-3.5M12.8 2.5v2.8H10',
};
export function icon(name) {
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('viewBox', '0 0 16 16');
  svg.setAttribute('aria-hidden', 'true');
  svg.classList.add('as-icon');
  const path = document.createElementNS(SVG, 'path');
  path.setAttribute('d', PATHS[name]);
  svg.append(path);
  return svg;
}
export function stopIcon() {
  return el('span', { class: 'as-square', 'aria-hidden': 'true' });
}

/** Symbol der Website, sonst ein leeres Blatt. */
export function favicon(tab) {
  if (!/^(\/icon\/|data:image\/)/.test(tab?.favicon ?? '')) return icon('page');
  const img = el('img', { class: 'as-fav', src: tab.favicon, alt: '', width: 14, height: 14 });
  img.addEventListener('error', () => img.replaceWith(icon('page')), { once: true });
  return img;
}

export const isWeb = (url) => /^(https?|file):/i.test(url ?? '');
export function hostOf(url) {
  try { const u = new URL(url); return u.host || u.protocol.replace(':', ''); } catch { return ''; }
}
export const plain = (s) => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase();

// Steuerzeichen, Richtungswechsel und unsichtbare Zeichen, mit denen sich Text verstellen lässt.
const HIDDEN = /[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u00ad\u034f\u061c\u115f\u1160\u17b4\u17b5\u180b-\u180f\u200b-\u200f\u2028-\u202e\u2060-\u206f\u3164\ufe00-\ufe0f\ufeff\uffa0\ufff0-\ufffb]|[\u{e0000}-\u{e0fff}]/gu;

// Lücken, die den Rest aus dem Blick schieben sollen.
const GAP = /\n(?:[^\S\n]*\n){3,}|[^\S\n]{12,}/g;

/**
 * Fremder Text im Wortlaut. Unsichtbares wird als sichtbare Marke gezeigt, mit `t` auch lange Lücken.
 * `line`: Umbrüche ebenfalls, der Text bleibt in einem Absatz.
 */
export function literal(node, text, line = false, t = null) {
  node.replaceChildren();
  let s = String(text ?? '').replace(/\r\n/g, '\n');
  if (line) s = s.replace(/[\n\t]+/g, ' ⏎ ');
  const marks = [...s.matchAll(HIDDEN)].map((m) => ({ at: m.index, end: m.index + m[0].length, cls: 'as-hidden-char', text: `U+${m[0].codePointAt(0).toString(16).toUpperCase().padStart(4, '0')}` }));
  if (t) for (const m of s.matchAll(GAP)) {
    const lines = m[0].split('\n').length - 2;
    marks.push({ at: m.index, end: m.index + m[0].length, cls: 'as-gap', text: lines > 0 ? `\n${t('ask.gap_lines', { n: lines })}\n` : t('ask.gap_spaces', { n: m[0].length }) });
  }
  let last = 0;
  for (const m of marks.sort((a, b) => a.at - b.at)) {
    if (m.at < last) continue;
    if (m.at > last) node.append(s.slice(last, m.at));
    node.append(el('span', { class: m.cls, text: m.text }));
    last = m.end;
  }
  node.append(s.slice(last));
  return node;
}

export async function copyText(text) {
  try { await navigator.clipboard.writeText(text); return true; } catch {
    const area = el('textarea', { style: 'position:fixed;opacity:0' });
    area.value = text;
    const before = document.activeElement;
    document.body.append(area);
    area.select();
    const ok = document.execCommand('copy');
    area.remove();
    before?.focus?.();
    return ok;
  }
}

/** Knopf, der kurz zeigt, dass kopiert wurde. Breite bleibt gleich. */
export function copyButton(t, read, label = 'as.copy') {
  const say = el('span', { text: t(label) });
  const b = el('button', { type: 'button', class: 'as-quiet' }, icon('copy'), say);
  let timer;
  b.addEventListener('click', async () => {
    const ok = await copyText(read());
    b.replaceChild(icon(ok ? 'check' : 'close'), b.firstChild);
    say.textContent = t(ok ? 'as.copied' : 'as.copy_failed');
    clearTimeout(timer);
    timer = setTimeout(() => { b.replaceChild(icon('copy'), b.firstChild); say.textContent = t(label); }, 1600);
  });
  return b;
}

const sheets = new Set();
export function css(href) {
  if (sheets.has(href)) return;
  sheets.add(href);
  document.head.append(el('link', { rel: 'stylesheet', href }));
}
