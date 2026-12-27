// Lesen: Text zum Auswählen und Vorlesen, Verweise, Suche, Kopieren, Drucken, letzte Stelle, Menü „Mehr“.
import { t, add } from '/i18n.js';
import { S, on, emit, ask, post, goTo, topOf, soon, scroller, sheet, mounted, held, button, say, builtin } from '/pdf/pdf.js';
import { icon } from '/pdf/icons.js';

add({
  'pdf.dark': 'Dunkle Seiten', 'pdf.copied': 'Kopiert', 'pdf.link.page': 'Zu Seite {n}', 'pdf.save.done': 'Gespeichert als „{name}“', 'pdf.save.denied': 'Dorthin darf Pellucid nicht schreiben. Wähle einen anderen Ordner oder schließe die Datei in anderen Programmen.',
  'pdf.save.full': 'Auf dem Datenträger ist zu wenig Platz.', 'pdf.save.loading': 'Das PDF wird noch geladen. Versuche es gleich noch einmal.', 'pdf.save.other': 'Das Speichern hat nicht geklappt. Die ursprüngliche Datei ist unverändert.', 'pdf.save.changed': 'Ein anderes Programm hat dieses PDF geändert. Deine Änderungen passen nicht mehr dazu und lassen sich nicht speichern. Lade das PDF neu.', 'pdf.save.raced': 'Ein anderes Programm hat die Datei gerade geändert, darum hat Pellucid sie nicht ersetzt. Speichere noch einmal.', 'pdf.print.fail': 'Das PDF lässt sich gerade nicht drucken.', 'pdf.print.wait': 'Druck wird vorbereitet …', 'pdf.save.hint': 'PDF auf diesem PC speichern (Strg+S)', 'pdf.copy.long': 'Der ganze Text wird kopiert',
}, {
  'pdf.dark': 'Dark pages', 'pdf.copied': 'Copied', 'pdf.link.page': 'Go to page {n}', 'pdf.save.done': 'Saved as “{name}”', 'pdf.save.denied': 'Pellucid can’t save to that location. Choose another folder, or close the file in other apps.',
  'pdf.save.full': 'There isn’t enough space on the drive.', 'pdf.save.loading': 'The PDF is still loading. Try again in a moment.', 'pdf.save.other': 'Couldn’t save the PDF. The original file hasn’t changed.', 'pdf.save.changed': 'Another app changed this PDF. Your changes no longer fit and can’t be saved. Reload the PDF.', 'pdf.save.raced': 'Another app just changed the file, so Pellucid didn’t replace it. Save again.', 'pdf.print.fail': 'Can’t print this PDF right now.', 'pdf.print.wait': 'Preparing to print…', 'pdf.save.hint': 'Save PDF to this PC (Ctrl+S)', 'pdf.copy.long': 'Copying all text',
});
const div = (cls, tag = 'div') => { const e = document.createElement(tag); e.className = cls; return e; };

// ---- Text und Verweise
// Alles liegt in Punkten der Seite in `over`, vergrößert wird nur die Hülle. Zoomen baut deshalb nichts neu.

const pen = document.createElement('canvas').getContext('2d');
const widths = new Map();
function widthOf(s) {
  let w = widths.get(s);
  if (w === undefined) { pen.font = '100px "Segoe UI"'; w = pen.measureText(s).width / 100; if (widths.size > 20000) widths.clear(); widths.set(s, w); }
  return w || 1;
}
function runs(list) {
  const text = div('text');
  for (const r of list) {
    const [x, y, w, h] = r.b, e = document.createElement('span'), flat = r.a % 2 === 0, len = flat ? w : h, high = flat ? h : w, size = high * .82;
    const at = [[x, y, 0], [x + w, y, 90], [x + w, y + h, 180], [x, y + h, 270]][r.a];
    e.textContent = r.s;
    e.style.cssText = `font-size:${size}px;line-height:${high}px;transform:translate(${at[0]}px,${at[1]}px) rotate(${at[2]}deg) scaleX(${len / (widthOf(r.s) * size)})`;
    e.from = r.i; e.ends = r.n;
    text.append(e);
  }
  return text;
}
function links(list) {
  return list.map((l) => {
    const a = document.createElement('a'), [x, y, w, h] = l.b;
    a.className = 'link';
    a.style.cssText = `left:${x}px;top:${y}px;width:${w}px;height:${h}px`;
    if (l.url) { a.href = l.url; a.title = a.ariaLabel = l.url; a.rel = 'noreferrer'; } else { a.href = `#page=${l.to.page + 1}`; a.title = a.ariaLabel = t('pdf.link.page', { n: l.to.page + 1 }); }
    // Nur ein echter Klick öffnet etwas, und immer Pellucid, nie die Anzeige.
    const go = (e) => {
      e.preventDefault();
      if (!e.isTrusted || (e.type === 'auxclick' && e.button !== 1)) return;
      if (l.url) post({ cmd: 'link', url: l.url, quiet: e.ctrlKey || e.button === 1 });
      else target(l.to);
    };
    a.addEventListener('click', go); a.addEventListener('auxclick', go);
    return a;
  });
}
export async function target(to) {
  if (!to) return;
  const place = to.y == null ? to : await ask('target', { page: to.page, y: to.y }).catch(() => to);
  goTo(place.page, place.y ?? null);
}

export async function load(p) {
  if (p.loading || p.over) return;
  p.loading = true;
  const stamp = p.stamp ?? 0;
  try {
    const r = await ask('text', { page: p.nr });
    if (r.later || !mounted.has(p) || (p.stamp ?? 0) !== stamp) return;
    const over = div('over');
    over.style.transform = `scale(${S.scale})`;
    p.hits = div('hits'); p.text = runs(r.runs);
    over.append(p.hits, p.text, ...links(r.links));
    p.over = over; p.marks = r.marks;
    p.el.append(over);
    emit('dressed', p);
    lit(p);
  } catch { /* Prozess weg, kommt beim nächsten Mal */ } finally { p.loading = false; }
}
/** Nach einer Änderung an der Seite. */
/** Ein Feld, das mitsamt der Seite verschwindet, meldet seine Eingabe sonst nie. */
const finish = (p) => { if (p.over?.contains(document.activeElement)) document.activeElement.blur(); };
export function undress(p) { finish(p); p.stamp = (p.stamp ?? 0) + 1; p.over?.remove(); p.over = null; p.marks = null; quiet(); }

let pause = 0;
function quiet() {
  clearTimeout(pause);
  pause = setTimeout(() => { for (const p of mounted) if (p.nr >= S.first - 1 && p.nr <= S.last + 1) load(p); }, 60);
}
on('shown', (p) => { if (!p.over && !p.loading) quiet(); });
on('hidden', (p) => { finish(p); p.over?.remove(); p.over = null; p.marks = null; });
on('opened', quiet);
on('moved', () => { for (const p of mounted) undress(p); });

// ---- Auswahl und Kopieren

let all = false;
/** Ausgewählte Stücke: [{ page, from, count, text, ends }]. */
export function selected() {
  const s = getSelection(), out = [];
  if (!s.rangeCount || s.isCollapsed) return out;
  const r = s.getRangeAt(0);
  for (const p of [...mounted].sort((a, b) => a.nr - b.nr)) {
    if (!p.text || !r.intersectsNode(p.text)) continue;
    for (const e of p.text.children) {
      if (!r.intersectsNode(e)) continue;
      const node = e.firstChild, a = r.startContainer === node ? r.startOffset : 0, b = r.endContainer === node ? r.endOffset : node.length;
      if (r.startContainer === e && r.startOffset > 0 || b <= a) continue;
      const text = node.data.slice(a, b);
      out.push({ page: p, from: e.from + [...node.data.slice(0, a)].length, count: [...text].length, text, ends: e.ends && b === node.length });
    }
  }
  return out;
}
document.addEventListener('selectionchange', () => {
  const s = getSelection();
  held.clear();
  if (!s.isCollapsed) for (const p of mounted) if (p.text && s.containsNode(p.text, true)) held.add(p);
  if (s.isCollapsed) all = false;
});
document.addEventListener('copy', (e) => {
  if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
  const list = selected();
  if (all || !list.length) return;
  e.preventDefault();
  e.clipboardData.setData('text/plain', list.map((x, i) => x.text + (x.ends && i < list.length - 1 ? '\n' : list[i + 1] && list[i + 1].page !== x.page ? '\n\n' : '')).join('').trimEnd());
});
document.addEventListener('keydown', async (e) => {
  const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement;
  if (!e.ctrlKey || e.altKey || typing) return;
  if (e.key === 'a') {
    e.preventDefault();
    getSelection().selectAllChildren(sheet);
    all = true;
  } else if (e.key === 'c' && all) {
    e.preventDefault();
    say(t('pdf.copy.long'));
    let text = '', from = 0;
    do { const r = await ask('plain', { from, limit: 2_000_000 }); text += r.text; from = r.next; if (from >= r.count) break; } while (text.length < 50_000_000);
    await navigator.clipboard.writeText(text.trimEnd());
    say(t('pdf.copied'));
  } else if (e.key === 's') { e.preventDefault(); save(); }
});

// ---- Suche. Die Leiste des Browsers fragt, hier stehen die Treffer.

const F = { text: '', nr: 0, pages: new Map(), total: 0, page: -1, i: 0, done: true, start: 0, jump: true, early: false };
const report = () => {
  let n = 0;
  if (F.page >= 0) { for (const [p, c] of F.pages) if (p < F.page) n += c; n += F.i + 1; }
  post({ cmd: 'found', current: n, total: F.total });
};
export function find({ text, next }) {
  if (text !== undefined && text !== F.text) {
    Object.assign(F, { text, nr: F.nr + 1, pages: new Map(), total: 0, page: -1, i: 0, done: !text, start: S.current, jump: true, early: S.early });
    for (const p of mounted) { p.lit = 0; p.hits?.replaceChildren(); }
    post({ cmd: 'find', text, nr: F.nr });
    if (!text) report();
    return;
  }
  if (!F.total) return report();
  move(next ?? 1);
}
// Solange das PDF lud, fehlten der Suche Seiten. Jetzt noch einmal ganz, die Stelle bleibt.
on('opened', () => {
  if (!F.text || !F.early || S.early) return;
  Object.assign(F, { nr: F.nr + 1, done: false, early: false });
  for (const p of mounted) p.lit = 0;
  post({ cmd: 'find', text: F.text, nr: F.nr });
});
function move(by) {
  const pages = [...F.pages.keys()].sort((a, b) => a - b);
  let at = pages.indexOf(F.page), i = F.i + by;
  if (i < 0) { at = (at - 1 + pages.length) % pages.length; i = F.pages.get(pages[at]) - 1; } else if (i >= F.pages.get(F.page)) { at = (at + 1) % pages.length; i = 0; }
  F.page = pages[at]; F.i = i;
  report();
  reveal();
}
on('found', (m) => {
  if (m.nr !== F.nr) return;
  for (const [p, n] of m.pages) F.pages.set(p, n);
  F.total = m.total; F.done = m.done;
  if (F.page < 0 && F.total) {
    let best = -1;
    for (const p of F.pages.keys()) if (p >= F.start && (best < 0 || p < best)) best = p;
    if (best < 0 && m.done) best = Math.min(...F.pages.keys());
    if (best >= 0) { F.page = best; F.i = 0; reveal(); }
  }
  if (F.page >= 0 || m.done) report();
  for (const p of mounted) lit(p);
});
async function reveal() {
  const { nr, page, i } = F, rects = await ask('hits', { page, text: F.text }).catch(() => []);
  if (nr !== F.nr || page !== F.page || i !== F.i) return;
  const b = rects[i]?.[0];
  if (!b) return goTo(page);
  const y = topOf(page) + b[1] * S.scale, x = b[0] * S.scale;
  if (y < scroller.scrollTop + 40 || y > scroller.scrollTop + scroller.clientHeight - 80) goTo(page, b[1] - scroller.clientHeight * .3 / S.scale);
  if (scroller.scrollWidth > scroller.clientWidth) scroller.scrollLeft = Math.max(0, x - 80);
  for (const p of mounted) { p.lit = 0; lit(p); }
  soon();
}
async function lit(p) {
  if (!p.hits || p.lit === F.nr) return;
  if (!F.pages.has(p.nr)) { p.lit = F.done ? F.nr : 0; return; }
  p.lit = F.nr;
  const { nr } = F, rects = await ask('hits', { page: p.nr, text: F.text }).catch(() => []);
  if (nr !== F.nr || !p.hits) return;
  p.hits.replaceChildren(...rects.flatMap((r, i) => r.map(([x, y, w, h]) => {
    const e = div(p.nr === F.page && i === F.i ? 'hit now' : 'hit');
    e.style.cssText = `left:${x - 1}px;top:${y - 1}px;width:${w + 2}px;height:${h + 2}px`;
    return e;
  })));
}
/** Die KI zeigt auf eine Stelle. */
export function jump(text) { F.text = ''; find({ text: text.trim().slice(0, 300) }); setTimeout(() => { if (F.text === text.trim().slice(0, 300)) find({ text: '' }); }, 6000); }

// ---- Letzte Stelle

let keep = 0, kept = '';
function remember() {
  if (!S.ready || S.early || !S.pages.length) return;
  const y = Math.round((scroller.scrollTop + 24 - topOf(S.first)) / S.scale);
  const m = { cmd: 'place', page: S.first, y, fit: S.fit, zoom: Math.round(S.zoom * 1000) / 1000, turn: S.turn, dark: S.dark };
  const text = JSON.stringify(m);
  if (text !== kept) { kept = text; post(m); }
}
const soonRemember = () => { clearTimeout(keep); keep = setTimeout(remember, 1500); };
scroller.addEventListener('scroll', soonRemember, { passive: true });
on('scaled', soonRemember); on('moved', soonRemember);

// ---- Drucken und Speichern

let rawDone = () => {};
on('raw', (m) => rawDone(m.url));
const hold = (job) => (S.hold ? S.hold(job) : job());
const raw = () => hold(() => new Promise((yes) => { rawDone = yes; post({ cmd: 'raw', edited: !!S.edited?.() }); }));
let printing = false;
export async function print() {
  if (printing) return;
  printing = true;
  printButton.ariaBusy = 'true'; printButton.ariaDisabled = 'true';
  say(t('pdf.print.wait'), true);
  const done = (text = '') => { printing = false; printButton.ariaBusy = null; printButton.ariaDisabled = null; say(text); };
  const url = await raw();
  if (!url) return done(t('pdf.print.fail'));
  document.getElementById('print')?.remove();
  const f = document.createElement('iframe');
  f.id = 'print'; f.ariaHidden = 'true'; f.tabIndex = -1;
  f.addEventListener('load', () => setTimeout(() => { try { f.contentWindow.focus(); f.contentWindow.print(); done(); } catch { done(t('pdf.print.fail')); } }, 300), { once: true });
  f.src = url;
  document.body.append(f);
}
let savedDone = null;
/** Bis die Datei fertig ist, wartet jede weitere Änderung. So steckt darin genau das, was als gespeichert gilt. */
export async function save() {
  if (savedDone) return;
  savedDone = () => {};
  await hold(() => new Promise((yes) => { savedDone = yes; post({ cmd: 'save', edited: !!S.edited?.() }); }));
  savedDone = null;
}
on('saved', (m) => { savedDone?.(); if (m.moved) { kept = ''; soonRemember(); } });
on('saved', (m) => { if (!m.cancelled) say(m.error ? t(`pdf.save.${m.error}`) : t('pdf.save.done', { name: m.name })); });

// ---- Leiste

const right = document.getElementById('right');
button('search', 'pdf.search', () => post({ cmd: 'search' }), right);
const tools = div('group'); tools.id = 'tools'; right.append(tools);
right.append(div('split'));
const printButton = button('print', 'pdf.print', () => print(), right);
const saveButton = button('save', 'pdf.save', () => save(), right);
// Mit Wort daneben, sonst sieht es aus wie „Downloads“ eine Zeile höher.
saveButton.classList.add('worded'); saveButton.title = t('pdf.save.hint'); saveButton.append(Object.assign(document.createElement('span'), { textContent: t('pdf.save') }));
const more = button('more', 'pdf.more', () => {}, right);
const menu = div('menu');
menu.id = 'more'; menu.popover = 'auto'; menu.role = 'menu';
more.setAttribute('popovertarget', 'more'); more.setAttribute('aria-haspopup', 'menu');
document.body.append(menu);
/** Eintrag im Menü „Mehr“. `checked` macht ihn zum Schalter. */
export function entry(label, act, checked, before = null) {
  const b = document.createElement('button');
  b.type = 'button'; b.role = checked ? 'menuitemcheckbox' : 'menuitem';
  const mark = document.createElement('span'); mark.className = 'mark'; mark.append(icon('check'));
  b.append(mark, label);
  b.addEventListener('click', () => { menu.hidePopover(); act(); });
  menu.insertBefore(b, before);
  b.show = () => { if (checked) { b.ariaChecked = String(checked()); } };
  return b;
}
menu.addEventListener('beforetoggle', (e) => { if (e.newState === 'open') for (const b of menu.children) b.show?.(); });
menu.addEventListener('toggle', (e) => { if (e.newState === 'open') menu.querySelector('button')?.focus(); });
menu.addEventListener('keydown', (e) => {
  const list = [...menu.querySelectorAll('button:not(:disabled)')], i = list.indexOf(document.activeElement);
  const to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: -1 }[e.key];
  if (to === undefined) return;
  e.preventDefault(); e.stopPropagation();
  list.at(to % list.length)?.focus();
});
entry(t('pdf.dark'), () => { S.dark = !S.dark; sheet.classList.toggle('dark', S.dark); document.getElementById('side').classList.toggle('dark-side', S.dark); soonRemember(); }, () => S.dark);
export const last = entry(t('pdf.builtin'), builtin);
document.getElementById('side').classList.toggle('dark-side', S.dark);
quiet();
