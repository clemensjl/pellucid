// Kleiner Markdown-Leser für KI-Antworten. Baut nur Knoten aus einer festen Auswahl,
// lädt keine Bilder und kennt kein HTML: `<b>` bleibt der Text `<b>`.
import { el, icon, copyButton, hostOf } from './dom.js';

const DEPTH = 6;
const FENCE = /^ {0,3}(`{3,}|~{3,}) *([^`\s]*)[^`]*$/;
const HEAD = /^ {0,3}(#{1,6}) +(.+?)[ #]*$/;
const RULE = /^ {0,3}([-*_])( *\1){2,} *$/;
const ITEM = /^( *)([-*+]|\d{1,9}[.)])( +|$)(.*)$/;
const TABLE = /^ *\|?[ :|-]*-[ :|-]*$/;
const blank = (l) => l.trim() === '';
const indent = (l) => l.length - l.trimStart().length;

/** Text → Blöcke. `start` ist die Stelle im Text, `open`: es kommt noch mehr. */
export function blocks(text, open = false, depth = 0) {
  const lines = text.replace(/\t/g, '    ').split('\n');
  const out = [];
  let at = 0;
  const starts = lines.map((l) => { const s = at; at += l.length + 1; return s; });
  const isTable = (i) => lines[i].includes('|') && i + 1 < lines.length && lines[i + 1].includes('|') && TABLE.test(lines[i + 1]);
  const breaks = (i) => {
    const m = ITEM.exec(lines[i]);
    return FENCE.test(lines[i]) || HEAD.test(lines[i]) || RULE.test(lines[i]) || /^ {0,3}>/.test(lines[i]) || (m && m[4] && (!/\d/.test(m[2]) || parseInt(m[2]) === 1)) || isTable(i);
  };
  let i = 0;
  while (i < lines.length) {
    const line = lines[i], start = starts[i];
    let m;
    if (blank(line)) { i++; continue; }
    if ((m = FENCE.exec(line))) {
      const body = [];
      const pad = indent(line);
      let closed = false;
      for (i++; i < lines.length; i++) {
        const l = lines[i].trim();
        if (l.length >= m[1].length && l === m[1][0].repeat(l.length)) { closed = true; i++; break; }
        body.push(lines[i].slice(Math.min(pad, indent(lines[i]))));
      }
      // Die schließende Zeile kommt oft in Teilen an.
      if (!closed && open && /^\s*[`~]{1,2}$/.test(body.at(-1) ?? '')) body.pop();
      out.push({ type: 'code', start, lang: m[2].slice(0, 24), text: body.join('\n') });
      continue;
    }
    if ((m = HEAD.exec(line))) { out.push({ type: 'head', start, level: m[1].length, text: m[2] }); i++; continue; }
    if (RULE.test(line)) { out.push({ type: 'rule', start }); i++; continue; }
    if (isTable(i)) {
      const head = cells(line);
      const align = cells(lines[i + 1]).map((c) => (/^:-+:$/.test(c) ? 'center' : /-:$/.test(c) ? 'right' : ''));
      const rows = [];
      for (i += 2; i < lines.length && lines[i].includes('|') && !blank(lines[i]); i++) rows.push(cells(lines[i]));
      out.push({ type: 'table', start, head, align, rows });
      continue;
    }
    if (depth < DEPTH && /^ {0,3}>/.test(line)) {
      const body = [];
      for (; i < lines.length && !blank(lines[i]) && (/^ {0,3}>/.test(lines[i]) || !breaks(i)); i++) body.push(lines[i].replace(/^ {0,3}> ?/, ''));
      out.push({ type: 'quote', start, kids: blocks(body.join('\n'), open && i >= lines.length, depth + 1) });
      continue;
    }
    if (depth < DEPTH && (m = ITEM.exec(line))) {
      const ordered = /\d/.test(m[2]), base = m[1].length;
      const items = [];
      let item = null, inner = 0;
      while (i < lines.length) {
        const l = lines[i], n = ITEM.exec(l);
        if (n && n[1].length < base + 2 && /\d/.test(n[2]) === ordered && !RULE.test(l)) {
          inner = n[1].length + n[2].length + 1;
          items.push(item = [n[4]]);
        } else if (blank(l)) {
          let k = i + 1;
          while (k < lines.length && blank(lines[k])) k++;
          const next = lines[k], o = next && ITEM.exec(next);
          if (!next || !(indent(next) >= Math.min(inner, base + 2) || (o && /\d/.test(o[2]) === ordered))) break;
          item.push('');
        } else if (indent(l) >= Math.min(inner, base + 2)) item.push(l.slice(Math.min(inner, indent(l))));
        else if (!blank(lines[i - 1]) && !n && !breaks(i)) item.push(l);
        else break;
        i++;
      }
      const last = i >= lines.length || lines.slice(i).every(blank);
      out.push({ type: 'list', start, ordered, from: ordered ? parseInt(m[2]) : 1, items: items.map((x, k) => blocks(x.join('\n'), open && last && k === items.length - 1, depth + 1)) });
      continue;
    }
    const body = [line];
    for (i++; i < lines.length && !blank(lines[i]) && !breaks(i); i++) body.push(lines[i]);
    if (open && i >= lines.length) {
      // Angefangene Zeichen am Ende (Aufzählung, Überschrift, Tabellenkopf) noch nicht zeigen.
      while (body.length && (/^\s*(#{1,6}|[-*+>]|\d{1,3}[.)]?|[`~]{1,3}\S*)\s*$/.test(body.at(-1)) || /^\s*\|/.test(body.at(-1)))) body.pop();
      if (!body.length) { out.push({ type: 'para', start, text: '' }); continue; }
    }
    out.push({ type: 'para', start, text: body.map((l) => l.trim()).join('\n') });
  }
  return out;
}

/** Tabellenzeile in Zellen. Senkrechte Striche in Zitaten und Code trennen nicht. */
function cells(line) {
  const out = [];
  let cell = '', s = line.trim();
  if (s.startsWith('|')) s = s.slice(1);
  for (let i = 0; i < s.length; i++) {
    if (s[i] === '\\' && s[i + 1] === '|') { cell += '|'; i++; continue; }
    const pair = s.startsWith('[[tab:', i) ? ']]' : s[i] === '`' ? '`' : '';
    if (pair) {
      const end = s.indexOf(pair, i + 1);
      if (end > 0) { cell += s.slice(i, end + pair.length); i = end + pair.length - 1; continue; }
      if (pair === ']]') { cell += s.slice(i); break; }
    }
    if (s[i] === '|') { out.push(cell.trim()); cell = ''; } else cell += s[i];
  }
  if (cell.trim() || !out.length) out.push(cell.trim());
  return out;
}

const CITE = /\[\[tab:(\d{1,9})\|/y;
const PARTIAL_CITE = /\[(\[(t(a(b(:(\d{0,9}(\|[^]*)?)?)?)?)?)?)?$/y;
const URL_RUN = /https?:\/\/[^\s<>"'`|\\^{}]+/iy;

/** Zeilentext → Teile: {type: text|code|strong|em|del|link|cite|br} */
export function inline(s, open = false, depth = 0) {
  const out = [];
  const dead = new Set();
  let buffer = '';
  const flush = () => { if (buffer) out.push({ type: 'text', text: buffer }); buffer = ''; };
  const add = (node) => { flush(); out.push(node); };
  const at = (re, i) => { re.lastIndex = i; return re.exec(s); };
  for (let i = 0; i < s.length;) {
    const c = s[i];
    if (c === '\n') { add({ type: 'br' }); i++; continue; }
    if (c === '\\' && /[!-/:-@[-`{-~]/.test(s[i + 1] ?? '')) { buffer += s[i + 1]; i += 2; continue; }
    if (c === '`') {
      let n = 1;
      while (s[i + n] === '`') n++;
      const mark = '`'.repeat(n);
      const end = dead.has(mark) ? -1 : s.indexOf(mark, i + n);
      if (end >= 0) { add({ type: 'code', text: s.slice(i + n, end).replace(/^ (.+) $/, '$1') }); i = end + n; continue; }
      if (open) { if (s.length > i + n) add({ type: 'code', text: s.slice(i + n) }); break; }
      dead.add(mark); buffer += mark; i += n; continue;
    }
    if (c === '[' || (c === '!' && s[i + 1] === '[')) {
      const cite = c === '[' && at(CITE, i);
      if (cite) {
        const from = i + cite[0].length;
        let end = s.indexOf(']]', from);
        while (end >= 0 && s[end + 2] === ']') end++;
        if (end < 0) {
          // Während des Stroms kommt der Rest noch. Ein Zitat, das nie zugeht, bleibt als Text stehen.
          if (open && s.length - from < 1500) break;
          i = from;
          continue;
        }
        const quote = s.slice(from, end).trim();
        if (quote) add({ type: 'cite', tab: Number(cite[1]), quote });
        i = end + 2;
        continue;
      }
      if (open && c === '[' && at(PARTIAL_CITE, i)) break;
      const image = c === '!', from = i + (image ? 2 : 1);
      const link = readLink(s, from);
      if (link) {
        const url = safeUrl(link.url);
        if (url) add({ type: 'link', url, image, text: link.label.trim() });
        else buffer += s.slice(i, link.end);
        i = link.end;
        continue;
      }
      // Adresse noch nicht ganz da: vorerst nur die Beschriftung zeigen.
      const half = open && /^([^\][\n]*)\]\([^)\s]*$/.exec(s.slice(from, from + 2400));
      if (half) { buffer += half[1]; break; }
    }
    if (c === '<') {
      const end = s.indexOf('>', i);
      const url = end > 0 && end - i < 2000 && /^https?:\/\/\S+$/i.test(s.slice(i + 1, end)) && safeUrl(s.slice(i + 1, end));
      if (url) { add({ type: 'link', url, text: '' }); i = end + 1; continue; }
    }
    if ((c === 'h' || c === 'H') && !/[\p{L}\p{N}]/u.test(s[i - 1] ?? '')) {
      const m = at(URL_RUN, i);
      if (m) {
        let raw = m[0].replace(/[.,;:!?*_~\]]+$/, '');
        while (raw.endsWith(')') && raw.split(')').length > raw.split('(').length) raw = raw.slice(0, -1);
        const url = safeUrl(raw);
        if (url) { add({ type: 'link', url, text: '' }); i += raw.length; continue; }
      }
    }
    if (c === '*' || c === '_' || c === '~') {
      const two = s[i + 1] === c, mark = two ? c + c : c;
      const after = s[i + mark.length] ?? '';
      const word = c === '_' && /[\p{L}\p{N}]/u.test(s[i - 1] ?? '');
      if (open && !after) break;
      if (depth < DEPTH && !word && !(c === '~' && !two) && /\S/.test(after) && !dead.has(mark)) {
        const end = closing(s, i + mark.length, mark);
        const type = c === '~' ? 'del' : two ? 'strong' : 'em';
        if (end > 0) { add({ type, kids: inline(s.slice(i + mark.length, end), false, depth + 1) }); i = end + mark.length; continue; }
        if (open && two) { add({ type, kids: inline(s.slice(i + 2), true, depth + 1) }); break; }
        dead.add(mark);
      }
      buffer += mark; i += mark.length; continue;
    }
    buffer += c; i++;
  }
  flush();
  return out;
}

function closing(s, from, mark) {
  for (let k = s.indexOf(mark, from + 1); k > 0; k = s.indexOf(mark, k + 1)) {
    if (/\s/.test(s[k - 1]) || s[k - 1] === '\\') continue;
    if (mark.length === 1 && (s[k + 1] === mark || s[k - 1] === mark)) { if (s[k + 1] === mark) k++; continue; }
    if (mark === '_' && /[\p{L}\p{N}]/u.test(s[k + 1] ?? '')) continue;
    return k;
  }
  return -1;
}

function readLink(s, from) {
  let depth = 1, k = from;
  const stop = Math.min(s.length, from + 600);
  for (; k < stop; k++) {
    if (s[k] === '\\') { k++; continue; }
    if (s[k] === '[') depth++;
    if (s[k] === ']' && --depth === 0) break;
  }
  // Andere Adressen als http(s) sind kein Link, die Klammern bleiben als Text stehen.
  if (s[k] !== ']' || s[k + 1] !== '(' || !/^https?:/i.test(s.slice(k + 2, k + 8))) return null;
  const label = s.slice(from, k);
  let p = k + 2, open = 0;
  const max = Math.min(s.length, p + 2000);
  for (; p < max && !/\s/.test(s[p]); p++) {
    if (s[p] === '(') open++;
    if (s[p] === ')' && open-- === 0) return { label, url: s.slice(k + 2, p), end: p + 1 };
  }
  const title = /^\s+("[^"\n]*"|'[^'\n]*')\)/.exec(s.slice(p, p + 400));
  return title ? { label, url: s.slice(k + 2, p), end: p + title[0].length } : null;
}

/** Nur http und https, normalisiert. Alles andere ist kein Link. */
export function safeUrl(raw) {
  if (!/^https?:\/\//i.test(raw)) return '';
  try { const u = new URL(raw); return u.protocol === 'http:' || u.protocol === 'https:' ? u.href : ''; } catch { return ''; }
}

// ---- Zeichnen. `hooks`: {t, link(url), cite(tab, quote) → Knoten}

function drawInline(parent, parts, hooks) {
  for (const p of parts) {
    if (p.type === 'text') parent.append(p.text);
    else if (p.type === 'br') parent.append(el('br'));
    else if (p.type === 'code') parent.append(el('code', { text: p.text }));
    else if (p.type === 'cite') parent.append(hooks.cite(p.tab, p.quote));
    else if (p.type === 'link') parent.append(drawLink(p, hooks));
    else drawInline(parent.appendChild(el(p.type)), p.kids, hooks);
  }
}

/** Kein href: Die Oberfläche selbst darf nie woanders hin. Das Ziel steht immer daneben. */
function drawLink({ url, text, image }, hooks) {
  const host = hostOf(url);
  const short = url.replace(/^https?:\/\/(www\.)?/, '').replace(/\/$/, '');
  const bare = !text || safeUrl(text) === url;
  const label = image ? hooks.t('as.image', { name: text || host }) : bare ? (short.length > 48 ? `${short.slice(0, 47)}…` : short) : text;
  const go = (e) => { e.preventDefault(); hooks.link(url); };
  const a = el('a', { role: 'link', tabindex: 0, title: url, onclick: go, onkeydown: (e) => e.key === 'Enter' && go(e) }, el('span', { text: label }));
  // Steckt etwas in der Adresse, steht sie ganz da: Ein Klick schickt es mit.
  const more = /[?#]/.test(url) || url.length > 120;
  if (more && (!bare || short.length > 48)) a.append(' ', el('span', { class: 'as-host as-whole', text: url }));
  else if (image || !bare) a.append(' ', el('span', { class: 'as-host', text: host }));
  return a;
}

function drawBlock(b, hooks, open) {
  if (b.type === 'rule') return el('hr');
  if (b.type === 'code') {
    const code = el('code', { text: b.text });
    const node = el('div', { class: 'as-code' },
      el('div', { class: 'as-code-head' }, el('span', { text: b.lang || hooks.t('as.code') }), copyButton(hooks.t, () => code.textContent)),
      el('pre', { tabindex: 0 }, code));
    node.update = (next) => { if (next.type !== 'code' || next.lang !== b.lang) return false; code.textContent = next.text; return true; };
    return node;
  }
  if (b.type === 'quote') return el('blockquote', {}, ...b.kids.map((k, i) => drawBlock(k, hooks, open && i === b.kids.length - 1)));
  if (b.type === 'list') {
    return el(b.ordered ? 'ol' : 'ul', { start: b.ordered && b.from !== 1 ? b.from : null }, ...b.items.map((kids, n) => {
      const li = el('li');
      kids.forEach((k, i) => {
        const last = open && n === b.items.length - 1 && i === kids.length - 1;
        if (k.type === 'para' && kids.filter((x) => x.type === 'para').length === 1) drawInline(li, inline(k.text, last), hooks);
        else li.append(drawBlock(k, hooks, last));
      });
      return li;
    }));
  }
  if (b.type === 'table') {
    const row = (list, tag, live) => el('tr', {}, ...b.head.map((_, n) => {
      const cell = el(tag, { class: b.align[n] ? `as-${b.align[n]}` : null });
      drawInline(cell, inline(list[n] ?? '', live && n === list.length - 1), hooks);
      return cell;
    }));
    return el('div', { class: 'as-table', tabindex: 0 }, el('table', {},
      el('thead', {}, row(b.head, 'th')), el('tbody', {}, ...b.rows.map((r, n) => row(r, 'td', open && n === b.rows.length - 1)))));
  }
  const node = el(b.type === 'head' ? `h${Math.min(6, b.level + 2)}` : 'p', { dir: 'auto' });
  drawInline(node, inline(b.text, open), hooks);
  return node;
}

/** Zeichnet einen wachsenden Text. Fertige Blöcke bleiben stehen, nur das Ende wird neu gebaut. */
export function stream(root, hooks) {
  let from = 0;       // Textstelle, ab der noch etwas dazukommen kann
  let live = [];      // Knoten ab dieser Stelle
  return function draw(raw, open) {
    const text = raw.replace(/\r/g, '').replace(/\t/g, '    ');
    const list = blocks(text.slice(from), open);
    if (!(live.length === 1 && list.length && live[0].update?.(list[0]))) {
      for (const node of live) node.remove();
      live = list.slice(0, 1).map((b) => drawBlock(b, hooks, open && list.length === 1));
      root.append(...live);
    }
    for (const b of list.slice(1)) live.push(root.appendChild(drawBlock(b, hooks, open && b === list.at(-1))));
    // Nach einer Liste kann ein kurzer Rest („2.“) noch zu ihr gehören.
    const tail = list.at(-1);
    const keep = list.at(-2)?.type === 'list' && tail.type === 'para' && tail.text.length < 12 ? 2 : 1;
    if (list.length > keep) {
      from += list.at(-keep).start;
      live = live.slice(-keep);
    }
  };
}

/** Text ohne Zitatmarken, zum Kopieren. */
export const withoutCites = (text) => text.replace(/ ?\[\[tab:\d{1,9}\|[^]*?\]\]+/g, '');
