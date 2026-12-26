// Bearbeiten: markieren, Notiz, zeichnen, unterschreiben, Formulare, Seiten, Rückgängig.
// Jede Änderung ist ein Auftrag an den PDF-Prozess. Die Datei bleibt unberührt, bis jemand speichert.
import { t, add } from '/i18n.js';
import { S, on, emit, ask, post, say, button, redraw, resize, relayout, forgetTiles, mounted, unmount, goTo, soon, sheet, side } from '/pdf/pdf.js';
import { selected, undress, entry, last, save } from '/pdf/read.js';
import { icon } from '/pdf/icons.js';

add({
  'pdf.mark': 'Text markieren', 'pdf.note': 'Notiz hinzufügen', 'pdf.draw': 'Zeichnen', 'pdf.sign': 'Unterschreiben', 'pdf.undo': 'Rückgängig', 'pdf.append': 'Weiteres PDF anhängen …',
  'pdf.yellow': 'Gelb', 'pdf.green': 'Grün', 'pdf.blue': 'Blau', 'pdf.pink': 'Rosa', 'pdf.red': 'Rot', 'pdf.black': 'Schwarz', 'pdf.thin': 'Dünn', 'pdf.medium': 'Mittel', 'pdf.thick': 'Dick',
  'pdf.note.text': 'Notiz', 'pdf.delete': 'Löschen', 'pdf.cancel': 'Abbrechen', 'pdf.done': 'Fertig', 'pdf.mark.kind.highlight': 'Markierung', 'pdf.mark.kind.ink': 'Zeichnung', 'pdf.mark.kind.note': 'Notiz: {text}',
  'pdf.signed': 'Dieses PDF ist digital signiert', 'pdf.signed.t': 'Wenn du es änderst, wird die Signatur in der neuen Datei ungültig.', 'pdf.signed.go': 'Trotzdem bearbeiten',
  'pdf.wait': 'Bearbeiten geht, sobald das PDF ganz geladen ist.', 'pdf.fail': 'Diese Änderung hat nicht geklappt.', 'pdf.mark.none': 'Wähle Text aus, um ihn zu markieren.', 'pdf.place': 'Klicke dorthin, wo die Unterschrift stehen soll.',
  'pdf.sign.new': 'Neue Unterschrift', 'pdf.sign.draw': 'Unterschrift zeichnen', 'pdf.sign.t': 'Sie bleibt auf diesem PC und wird nirgends hingeschickt.', 'pdf.sign.clear': 'Leeren', 'pdf.sign.use': 'Verwenden', 'pdf.sign.saved': 'Unterschrift {n}', 'pdf.sign.drop': 'Unterschrift {n} löschen',
  'pdf.turn.pages': 'Gewählte Seiten drehen', 'pdf.delete.pages': 'Gewählte Seiten löschen', 'pdf.moved': 'Seite {a} ist jetzt Seite {b}', 'pdf.deleted.one': '1 Seite gelöscht. Rückgängig mit Strg+Z.', 'pdf.deleted': '{n} Seiten gelöscht. Rückgängig mit Strg+Z.', 'pdf.append.fail': 'Dieses PDF lässt sich nicht anhängen. Vielleicht ist es beschädigt oder mit einem Passwort geschützt.',
  'pdf.leave': 'Änderungen an „{name}“ speichern?', 'pdf.leave.t': 'Sonst gehen sie verloren.', 'pdf.leave.no': 'Nicht speichern', 'pdf.last': 'Mindestens eine Seite muss bleiben.', 'pdf.field': 'Feld',
}, {
  'pdf.mark': 'Highlight text', 'pdf.note': 'Add note', 'pdf.draw': 'Draw', 'pdf.sign': 'Sign', 'pdf.undo': 'Undo', 'pdf.append': 'Append another PDF…',
  'pdf.yellow': 'Yellow', 'pdf.green': 'Green', 'pdf.blue': 'Blue', 'pdf.pink': 'Pink', 'pdf.red': 'Red', 'pdf.black': 'Black', 'pdf.thin': 'Thin', 'pdf.medium': 'Medium', 'pdf.thick': 'Thick',
  'pdf.note.text': 'Note', 'pdf.delete': 'Delete', 'pdf.cancel': 'Cancel', 'pdf.done': 'Done', 'pdf.mark.kind.highlight': 'Highlight', 'pdf.mark.kind.ink': 'Drawing', 'pdf.mark.kind.note': 'Note: {text}',
  'pdf.signed': 'This PDF is digitally signed', 'pdf.signed.t': 'If you change it, the signature in the new file will no longer be valid.', 'pdf.signed.go': 'Edit anyway',
  'pdf.wait': 'You can edit once the PDF has loaded completely.', 'pdf.fail': 'That change did not work.', 'pdf.mark.none': 'Select text to highlight it.', 'pdf.place': 'Click where the signature should go.',
  'pdf.sign.new': 'New signature', 'pdf.sign.draw': 'Draw signature', 'pdf.sign.t': 'It stays on this PC and is not sent anywhere.', 'pdf.sign.clear': 'Clear', 'pdf.sign.use': 'Use', 'pdf.sign.saved': 'Signature {n}', 'pdf.sign.drop': 'Delete signature {n}',
  'pdf.turn.pages': 'Rotate selected pages', 'pdf.delete.pages': 'Delete selected pages', 'pdf.moved': 'Page {a} is now page {b}', 'pdf.deleted.one': '1 page deleted. Undo with Ctrl+Z.', 'pdf.deleted': '{n} pages deleted. Undo with Ctrl+Z.', 'pdf.append.fail': 'This PDF can’t be appended. It may be damaged or protected with a password.',
  'pdf.leave': 'Save changes to “{name}”?', 'pdf.leave.t': 'Otherwise they will be lost.', 'pdf.leave.no': 'Don’t save', 'pdf.last': 'At least one page has to stay.', 'pdf.field': 'Field',
});
const make = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e; };
const press = (text, cls, act) => { const b = make('button', cls, text); b.type = 'button'; b.addEventListener('click', act); return b; };

// ---- Verlauf

const steps = [];   // { ops, before?, page }, `back`: von vor einem Absturz, ohne Seiten von damals
let savedAt = 0, allowed = false, line = Promise.resolve(), typing = false, known = 0;
S.edited = () => steps.length > 0;
S.ops = () => steps.flatMap((s) => s.ops);
const dirty = () => steps.length !== savedAt || typing;
function told() {
  undo.disabled = !steps.length;
  // Pellucid hält jeden Schritt mit. Stürzt diese Seite ab, bekommt die nächste sie zurück.
  const keep = Math.min(known, steps.length);
  known = steps.length;
  post({ cmd: 'steps', keep, add: steps.slice(keep).map((s) => s.ops), kept: savedAt, dirty: dirty(), typing });
  window.onbeforeunload = dirty() ? (e) => e.preventDefault() : null;
}
/** Getipptes zählt schon als Änderung, bevor das Feld verlassen ist. */
const typed = (now) => { if (typing !== now) { typing = now; told(); } };
const pending = new Set();
const track = (p) => { pending.add(p); p.finally(() => { pending.delete(p); typed(false); }); return p; };
/** Schließt Angefangenes ab, wartet auf alle Aufträge und führt dann `job` aus. Solange kommt keine Änderung dazwischen. */
S.hold = async (job) => {
  const at = document.activeElement;
  if (at?.matches('.field')) at.blur();
  document.querySelector('.bubble')?.hidePopover();
  while (pending.size) await Promise.allSettled([...pending]);
  const r = await queue(job);
  if (at?.isConnected && document.activeElement === document.body) at.focus();
  return r;
};
/** Darf jetzt geändert werden? Bei signierten Dateien fragt das einmal. */
async function may() {
  if (!S.ready || S.early) { say(t('pdf.wait')); return false; }
  if (!S.signed || allowed) return true;
  allowed = await question(t('pdf.signed'), t('pdf.signed.t'), [[t('pdf.cancel'), false, 'quiet'], [t('pdf.signed.go'), true, 'main']]);
  return allowed;
}
/** Eine Änderung nach der anderen, sonst verrutschen Seitenzahlen. */
const queue = (job) => (line = line.then(job, job));
/** `pages`: Auftrag ändert Zahl, Folge oder Maß der Seiten. `order` rechnet die neue Folge aus. */
function apply(ops, { pages = false, order = null, page = null } = {}) {
  return queue(async () => {
    const before = pages ? S.pages.map((p) => [p, p.w, p.h]) : null, done = [];
    if (pages) forgetTiles();
    let last = null;
    for (const op of ops) {
      op.turn = S.turn;
      const r = await ask('apply', { op, sizes: pages }).catch(() => ({ ok: false }));
      if (!r.ok) break;
      done.push(op); last = r;
    }
    if (!done.length) { say(t('pdf.fail')); soon(); return false; }
    steps.push({ ops: done, before, page });
    if (pages) reorder(order?.() ?? S.pages, last); else touched(page);
    told();
    return true;
  });
}
function touched(p) { if (!p) return; redraw(p); undress(p); emit('changed', p); }
function reorder(list, { count, sizes }) {
  const stay = S.pages[S.current];
  for (const p of [...mounted]) unmount(p);
  while (list.length < count) list.push({ nr: list.length, w: 1, h: 1, el: null, layers: [] });
  S.pages = list.slice(0, count);
  resize(sizes);
  relayout();
  const at = S.pages.indexOf(stay);
  if (at >= 0 && at !== S.current) goTo(at);
  emit('pages');
}
function back() {
  return queue(async () => {
    const step = steps.pop();
    if (!step) return;
    if (step.before || step.back) forgetTiles();
    const r = await ask('rebuild', { ops: S.ops() }).catch(() => null);
    if (!r?.ok) { steps.push(step); say(t('pdf.fail')); return; }
    if (step.before) { for (const [p, w, h] of step.before) { p.w = w; p.h = h; if (p.thumb) p.thumb.old = true; } reorder(step.before.map((x) => x[0]), r); } else if (step.back) reorder([], r); else touched(step.page);
    if (savedAt > steps.length) savedAt = -1;
    told();
  });
}

// ---- Dialoge

function question(title, text, answers) {
  return new Promise((yes) => {
    const d = make('dialog', 'sheet-dialog'), row = make('div', 'row'), h = make('h2', '', title);
    let result = answers[0][1];
    h.id = 'ask-title'; d.setAttribute('aria-labelledby', 'ask-title');
    for (const [label, value, cls] of answers) row.append(press(label, cls, () => { result = value; d.close(); }));
    d.append(h, make('p', '', text), row);
    d.addEventListener('close', () => { d.remove(); yes(result); });
    document.body.append(d);
    d.showModal();
    row.lastChild.focus();
  });
}
let leaving = null;
export async function leave(why) {
  if (leaving) return;
  leaving = why;
  const a = await question(t('pdf.leave', { name: S.boot.name }), t('pdf.leave.t'), [[t('pdf.cancel'), 'stay', 'quiet'], [t('pdf.leave.no'), 'drop', 'quiet'], [t('pdf.save'), 'save', 'main']]);
  if (a === 'save') return save();
  if (a === 'drop') go(); else stay();
}
function stay() { leaving = null; post({ cmd: 'stay' }); }
function go() { window.onbeforeunload = null; const why = leaving; leaving = null; post({ cmd: 'leave', why }); }
on('saved', (m) => {
  if (m.cancelled || m.error) { if (leaving) stay(); return; }
  savedAt = steps.length;
  // Was währenddessen dazukam, wartet noch in der Schlange und ist nicht in der Datei.
  if (pending.size) typing = true;
  told();
  // Beim Speichern schon weitergetippt: dann bleibt der Tab.
  if (leaving) { if (dirty()) stay(); else go(); }
});

// ---- Werkzeuge

const tools = document.getElementById('tools');
let mode = null;
const modes = { highlight: 'mark', note: 'note', draw: 'draw' };
function setMode(to) {
  if (mode === 'place') ghost?.remove();
  mode = to;
  for (const m of ['highlight', 'note', 'draw', 'place']) document.body.classList.toggle(`mode-${m}`, m === to);
  for (const b of tools.children) if (modes[b.dataset.name]) b.ariaPressed = String(b.dataset.name === to);
}
const RGB = { yellow: [255, 226, 86], green: [150, 230, 150], blue: [140, 200, 255], pink: [255, 170, 205], red: [214, 48, 49], black: [24, 28, 34], navy: [26, 54, 140] };
const look = { highlight: 'yellow', draw: 'red', width: 2 };
function palette(name, colors, widths) {
  const m = make('div', 'menu palette');
  m.popover = 'auto'; m.role = 'menu'; m.ariaLabel = t(`pdf.${modes[name]}`);
  const all = [];
  const option = (cls, label, style, isOn, act) => {
    const b = press('', cls, () => { act(); all.forEach((x) => x()); m.hidePopover(); });
    b.role = 'menuitemradio'; b.title = b.ariaLabel = label; b.style.cssText = style;
    all.push(() => { b.ariaChecked = String(isOn()); });
    m.append(b);
  };
  for (const c of colors) option('color', t(`pdf.${c}`), `--c:rgb(${RGB[c].join()})`, () => look[name] === c, () => { look[name] = c; });
  for (const [w, k] of widths) option('color thick', t(`pdf.${k}`), `--w:${w * 1.6}px`, () => look.width === w, () => { look.width = w; });
  all.forEach((x) => x());
  m.addEventListener('keydown', (e) => { const l = [...m.children], i = l.indexOf(document.activeElement), to = { ArrowRight: i + 1, ArrowLeft: i - 1 }[e.key]; if (to !== undefined) { e.preventDefault(); l.at(to % l.length).focus(); } });
  document.body.append(m);
  return m;
}
const colors = { highlight: palette('highlight', ['yellow', 'green', 'blue', 'pink'], []), draw: palette('draw', ['red', 'black', 'blue', 'green'], [[1, 'thin'], [2, 'medium'], [5, 'thick']]) };
function under(m, b) { const r = b.getBoundingClientRect(); m.style.right = 'auto'; m.style.left = `${Math.max(8, Math.min(r.left, innerWidth - 270))}px`; m.showPopover(); }

const pick = async (name, b) => {
  if (mode === name) return setMode(null);
  if (!await may()) return;
  if (name === 'highlight' && selected().length) return highlight();
  setMode(name);
  if (name === 'highlight') say(t('pdf.mark.none'));
  if (colors[name]) under(colors[name], b);
};
for (const name of ['highlight', 'note', 'draw']) { const b = button(name, `pdf.${modes[name]}`, () => pick(name, b), tools); b.ariaPressed = 'false'; }
const signButton = button('sign', 'pdf.sign', () => signs(), tools);
const undo = button('undo', 'pdf.undo', () => back(), tools);
undo.disabled = true;

async function highlight() {
  const by = new Map();
  for (const x of selected()) { const o = by.get(x.page); if (!o) by.set(x.page, [x.from, x.from + x.count]); else o[1] = Math.max(o[1], x.from + x.count); }
  getSelection().removeAllRanges();
  for (const [page, [from, to]] of by) {
    const rects = await ask('rects', { page: page.nr, from, count: to - from }).catch(() => []);
    if (rects.length) await apply([{ do: 'highlight', page: page.nr, rects, color: RGB[look.highlight] }], { page });
  }
}
document.addEventListener('pointerup', (e) => { if (mode === 'highlight' && !e.target.closest('#bar, .menu')) setTimeout(() => { if (selected().length) highlight(); }, 0); });

/** Punkt der Seite in Punkten. */
function spot(e, p) { const r = p.el.getBoundingClientRect(); return [(e.clientX - r.left) / S.scale, (e.clientY - r.top) / S.scale]; }
const pageOf = (e) => { const el = e.target.closest?.('.page'); return el ? [...mounted].find((p) => p.el === el) : null; };
const NS = 'http://www.w3.org/2000/svg';
const round = (v) => Math.round(v * 100) / 100;
function trace(strokes, width, color, scale = 1, x = 0, y = 0) {
  const g = document.createElementNS(NS, 'svg');
  g.setAttribute('class', 'ink');
  for (const s of strokes) {
    const path = document.createElementNS(NS, 'path');
    path.setAttribute('d', way(s, scale, x, y)); path.setAttribute('stroke', `rgb(${color.join()})`); path.setAttribute('stroke-width', width);
    g.append(path);
  }
  return g;
}
function way(s, k = 1, x = 0, y = 0) {
  let d = `M${s[0] * k + x} ${s[1] * k + y}`;
  if (s.length === 2) d += 'l.1 0';
  for (let i = 2; i < s.length; i += 2) d += `L${round(s[i] * k + x)} ${round(s[i + 1] * k + y)}`;
  return d;
}

let stroke = null;
sheet.addEventListener('pointerdown', (e) => {
  if (e.button || mode !== 'draw') return;
  const p = pageOf(e);
  if (!p) return;
  e.preventDefault();
  const at = spot(e, p).map(round), color = RGB[look.draw], svg = trace([at], look.width, color);
  svg.style.cssText = `position:absolute;transform:scale(${S.scale});transform-origin:0 0;width:1px;height:1px`;
  p.el.append(svg);
  stroke = { p, points: at, svg, color, width: look.width };
  sheet.setPointerCapture(e.pointerId);
});
sheet.addEventListener('pointermove', (e) => {
  if (!stroke) return;
  const s = stroke.points;
  for (const c of e.getCoalescedEvents?.() ?? [e]) {
    const [x, y] = spot(c, stroke.p).map(round);
    if (Math.hypot(x - s.at(-2), y - s.at(-1)) > .6) s.push(x, y);
  }
  stroke.svg.firstChild.setAttribute('d', way(s));
}, { passive: true });
const lift = async () => {
  if (!stroke) return;
  const { p, points, svg, color, width } = stroke;
  stroke = null;
  (p.wet ??= []).push(svg);
  if (!await apply([{ do: 'ink', page: p.nr, strokes: [points], color, width }], { page: p })) svg.remove();
};
sheet.addEventListener('pointerup', lift); sheet.addEventListener('pointercancel', lift);
// Der Strich bleibt stehen, bis ihn das neue Bild der Seite enthält.
on('clean', (p) => { for (const s of p.wet ?? []) s.remove(); p.wet = null; });

sheet.addEventListener('click', (e) => {
  const p = pageOf(e);
  if (!p) return;
  if (mode === 'note') { const [x, y] = spot(e, p); setMode(null); return note(p, null, x, y, e.clientX, e.clientY); }
  if (mode === 'place') return put(p, e);
  if (mode || !getSelection().isCollapsed || !p.marks || e.target.closest('.link, .field, .mark-at')) return;
  const [x, y] = spot(e, p), m = p.marks.findLast((k) => (k.kind === 'ink' || k.kind === 'highlight') && x >= k.b[0] && x <= k.b[0] + k.b[2] && y >= k.b[1] && y <= k.b[1] + k.b[3]);
  if (m) mark(p, m, e.clientX, e.clientY);
});

// ---- Notizen und vorhandene Anmerkungen

function bubble(x, y, ...inside) {
  document.querySelector('.bubble')?.remove();
  const b = make('div', 'bubble');
  b.popover = 'auto'; b.append(...inside);
  document.body.append(b);
  b.addEventListener('toggle', (e) => { if (e.newState === 'closed') b.remove(); });
  b.showPopover();
  const r = b.getBoundingClientRect();
  b.style.left = `${Math.max(8, Math.min(x, innerWidth - r.width - 8))}px`; b.style.top = `${Math.max(52, Math.min(y + 10, innerHeight - r.height - 8))}px`;
  return b;
}
function note(p, m, x, y, cx, cy) {
  const label = make('label', '', t('pdf.note.text')), area = make('textarea'), row = make('div', 'row');
  area.id = 'note-text'; label.htmlFor = area.id; area.value = m?.text ?? ''; area.readOnly = !!m?.cut;
  area.addEventListener('input', () => typed(true));
  const old = area.value;
  const b = bubble(cx, cy, label, area, row);
  if (m) row.append(press(t('pdf.delete'), 'quiet', () => { area.value = old; b.hidePopover(); erase(p, m); }));
  else row.append(press(t('pdf.cancel'), 'quiet', () => { area.value = ''; b.hidePopover(); }));
  row.append(press(t('pdf.done'), 'main', () => b.hidePopover()));
  // Daneben klicken heißt fertig, nicht verwerfen.
  const keep = async () => {
    const text = area.value.trim();
    if (!text || text === old || !await may()) return;
    if (m) await apply([{ do: 'reword', page: p.nr, index: m.n, text }], { page: p }); else await apply([{ do: 'note', page: p.nr, x, y, text }], { page: p });
  };
  b.addEventListener('beforetoggle', (e) => { if (e.newState === 'closed') track(keep()); });
  area.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.ctrlKey) b.hidePopover(); });
  area.focus();
}
const erase = async (p, m) => { if (await may()) apply([{ do: 'erase', page: p.nr, index: m.n }], { page: p }); };
function mark(p, m, x, y) {
  const b = bubble(x, y, make('label', '', t(`pdf.mark.kind.${m.kind}`)), press(t('pdf.delete'), 'quiet', () => { b.hidePopover(); erase(p, m); }));
  b.style.width = 'auto';
  b.querySelector('button').focus();
}

// ---- Formulare

const box = (e, [x, y, w, h]) => { e.style.left = `${x}px`; e.style.top = `${y}px`; e.style.width = `${w}px`; e.style.height = `${h}px`; };
async function fill(p, m, change) {
  if (!await may()) return values(p);
  if (await apply([{ do: 'field', page: p.nr, index: m.n, ...change }], { page: null })) { steps.at(-1).page = p; redraw(p); emit('changed', p); values(p); }
}
/** Andere Felder können sich mitändern, etwa Optionsfelder einer Gruppe. Die Eingabe behält den Fokus. */
async function values(p) {
  const r = await ask('text', { page: p.nr }).catch(() => null);
  if (!r || !p.over) return;
  p.marks = r.marks;
  for (const m of r.marks) { const e = p.over.querySelector(`[data-n="${m.n}"]`); if (e && e !== document.activeElement) set(e, m); else if (e?.role) set(e, m); }
}
function set(e, m) { if (e.role) e.ariaChecked = String(m.on); else if (e instanceof HTMLSelectElement) e.value = m.chosen ?? ''; else e.value = m.text; }
on('dressed', (p) => {
  for (const m of p.marks) {
    let e;
    if (['highlight', 'ink', 'note'].includes(m.kind)) {
      e = make('button', `mark-at ${m.kind}`); e.type = 'button';
      e.ariaLabel = t(`pdf.mark.kind.${m.kind}`, { text: m.text }); if (m.text) e.title = m.text;
      e.addEventListener('click', () => { const r = e.getBoundingClientRect(); m.kind === 'note' ? note(p, m, 0, 0, r.left, r.bottom) : mark(p, m, r.left, r.bottom); });
    } else {
      if (m.kind === 'check' || m.kind === 'radio') {
        e = make('button', 'field'); e.type = 'button'; e.role = m.kind === 'check' ? 'checkbox' : 'radio';
        e.addEventListener('click', () => track(fill(p, m, { on: m.kind === 'radio' ? true : e.ariaChecked !== 'true' })));
      } else if (m.kind === 'choice' || m.kind === 'list') {
        e = make('select', 'field');
        if (m.chosen == null) { const o = make('option', '', ''); o.value = ''; e.append(o); }
        m.options.forEach((label, i) => { const o = make('option', '', label); o.value = i; e.append(o); });
        e.addEventListener('change', () => { if (e.value !== '') track(fill(p, m, { option: Number(e.value) })); });
      } else {
        e = make(m.lines ? 'textarea' : 'input', 'field');
        if (!m.lines) e.type = m.secret ? 'password' : 'text';
        e.autocomplete = 'off'; e.spellcheck = false;
        e.addEventListener('input', () => typed(true));
        e.addEventListener('change', () => track(fill(p, m, { text: e.value })));
        e.addEventListener('blur', () => { if (!pending.size) typed(false); });
        if (!m.lines) e.addEventListener('keydown', (k) => { if (k.key === 'Enter') e.blur(); });
        e.style.fontSize = `${m.lines ? 10 : Math.max(5, Math.min(14, m.b[3] * .66))}px`;
      }
      e.ariaLabel = (m.label || t('pdf.field')) + (m.kind === 'radio' && m.text ? `: ${m.text}` : ''); e.disabled = m.locked; e.dataset.n = m.n;
      set(e, m);
    }
    box(e, m.b);
    p.over.append(e);
  }
});

// ---- Unterschrift

let list = [], ghost = null, chosen = null;
const signMenu = make('div', 'menu signs');
signMenu.popover = 'auto';
document.body.append(signMenu);
async function signs() {
  if (mode === 'place') return setMode(null);
  if (!await may()) return;
  // Nur bei Bedarf geholt, die Seite hält sie sonst nicht bereit.
  list = await ask('signs').catch(() => null) || [];
  if (!list.length) return drawSign();
  signMenu.replaceChildren(...list.map((s, i) => {
    const row = make('div', 'one'), b = press('', 'pick', () => { signMenu.hidePopover(); place(s); }), x = press('', 'drop', () => { keepSigns(list.filter((o) => o !== s)); signMenu.hidePopover(); });
    b.ariaLabel = t('pdf.sign.saved', { n: i + 1 }); x.title = x.ariaLabel = t('pdf.sign.drop', { n: i + 1 }); x.append(icon('trash'));
    const v = trace(s.strokes, .012, RGB.navy); v.setAttribute('class', 'ink name'); v.setAttribute('viewBox', `-.02 -.02 1.04 ${s.high + .04}`);
    b.append(v); row.append(b, x);
    return row;
  }), press(t('pdf.sign.new'), '', () => { signMenu.hidePopover(); drawSign(); }));
  under(signMenu, signButton);
}
function keepSigns(l) { list = l; post({ cmd: 'sign', list: l }); }
function drawSign() {
  const d = make('dialog', 'sheet-dialog'), c = make('canvas'), row = make('div', 'row'), h = make('h2', '', t('pdf.sign.draw'));
  h.id = 'sign-title'; d.setAttribute('aria-labelledby', h.id); c.ariaLabel = t('pdf.sign.draw'); c.role = 'img';
  const strokes = [], g = c.getContext('2d');
  let now = null;
  const use = press(t('pdf.sign.use'), 'main', () => {
    const all = strokes.flat(), ys = all.filter((_, i) => i % 2);
    const x = Math.min(...all.filter((_, i) => i % 2 === 0)), y = Math.min(...ys), w = Math.max(...all.filter((_, i) => i % 2 === 0)) - x || 1, tall = Math.max(...ys) - y;
    const s = { strokes: strokes.map((l) => l.map((v, i) => Math.round((v - (i % 2 ? y : x)) / w * 1e4) / 1e4)), high: Math.round(tall / w * 1e4) / 1e4 };
    keepSigns([s, ...list].slice(0, 5));
    d.close();
    place(s);
  });
  use.disabled = true;
  row.append(press(t('pdf.cancel'), 'quiet', () => d.close()), press(t('pdf.sign.clear'), 'quiet', () => { strokes.length = 0; use.disabled = true; g.clearRect(0, 0, c.width, c.height); }), use);
  d.append(h, make('p', '', t('pdf.sign.t')), c, row);
  d.addEventListener('close', () => d.remove());
  document.body.append(d);
  d.showModal();
  const k = devicePixelRatio;
  c.width = c.clientWidth * k; c.height = c.clientHeight * k;
  g.lineWidth = 2.6 * k; g.lineCap = g.lineJoin = 'round'; g.strokeStyle = `rgb(${RGB.navy.join()})`;
  const at = (e) => { const r = c.getBoundingClientRect(); return [e.clientX - r.left - 1, e.clientY - r.top - 1]; };
  c.addEventListener('pointerdown', (e) => { c.setPointerCapture(e.pointerId); now = at(e); strokes.push(now); use.disabled = false; g.beginPath(); g.moveTo(now[0] * k, now[1] * k); g.lineTo(now[0] * k + .1, now[1] * k); g.stroke(); });
  c.addEventListener('pointermove', (e) => {
    if (!now) return;
    for (const x of e.getCoalescedEvents()) { const [a, b] = at(x); if (Math.hypot(a - now.at(-2), b - now.at(-1)) < .8) continue; g.beginPath(); g.moveTo(now.at(-2) * k, now.at(-1) * k); g.lineTo(a * k, b * k); g.stroke(); now.push(a, b); }
  });
  const end = () => { now = null; };
  c.addEventListener('pointerup', end); c.addEventListener('pointercancel', end);
}
const SIGN = 150;   // Punkte breit
function place(s) {
  chosen = s;
  setMode('place');
  say(t('pdf.place'));
}
function put(p, e) {
  const [x, y] = spot(e, p), k = Math.min(SIGN, p.w * .4), s = chosen;
  setMode(null); say('');
  apply([{ do: 'ink', page: p.nr, strokes: s.strokes.map((l) => l.map((v, i) => round(v * k + (i % 2 ? y - s.high * k / 2 : x - k / 2)))), color: RGB.navy, width: 1.4 }], { page: p });
}
sheet.addEventListener('pointermove', (e) => {
  if (mode !== 'place') return;
  const p = pageOf(e);
  if (!p) return ghost?.remove();
  const [x, y] = spot(e, p), k = Math.min(SIGN, p.w * .4);
  if (ghost?.of !== chosen) { ghost?.remove(); ghost = trace(chosen.strokes, 1.4, RGB.navy, k, -k / 2, -chosen.high * k / 2); ghost.of = chosen; }
  ghost.style.cssText = `position:absolute;width:1px;height:1px;transform-origin:0 0;transform:scale(${S.scale}) translate(${x}px,${y}px)`;
  if (ghost.parentNode !== p.el) p.el.append(ghost);
}, { passive: true });

// ---- Seiten ordnen, in der Seitenspalte

export async function pagesTool(m) {
  const { list: thumbs, inner, chosen: picked, CELL, focusThumb } = m;
  const actions = make('div', 'actions');
  const which = () => S.pages.filter((p) => picked.has(p));
  const turnPages = async () => { const l = which(); if (l.length && await may()) { await apply(l.map((p) => ({ do: 'turn', page: p.nr, by: 1 })), { pages: true }); for (const p of l) if (p.thumb) p.thumb.old = true; m.cells(); } };
  const drop = async () => {
    const l = which();
    if (!l.length || !await may()) return;
    if (l.length >= S.pages.length) return say(t('pdf.last'));
    const at = l[0].nr;
    if (await apply([{ do: 'delete', pages: l.map((p) => p.nr) }], { pages: true, order: () => S.pages.filter((p) => !l.includes(p)) })) { focusThumb(at); say(l.length === 1 ? t('pdf.deleted.one') : t('pdf.deleted', { n: l.length })); }
  };
  /** Bringt die gewählten Seiten als Block an die Lücke `gap`. */
  const move = async (gap) => {
    const l = which();
    if (!l.length || !await may()) return;
    const rest = S.pages.filter((p) => !picked.has(p)), at = S.pages.slice(0, gap).filter((p) => !picked.has(p)).length, goal = [...rest.slice(0, at), ...l, ...rest.slice(at)];
    const now = [...S.pages], ops = [], put = (to) => { const from = now.indexOf(goal[to]); if (from !== to) { now.splice(to, 0, now.splice(from, 1)[0]); ops.push({ do: 'move', page: from, to }); } };
    const from = l[0].nr;
    // Von der Seite her, die weniger bewegt: sonst rückt eine nach unten gezogene Seite alle anderen einzeln.
    if (at > from) for (let i = goal.length - 1; i >= 0; i--) put(i); else for (let i = 0; i < goal.length; i++) put(i);
    if (!ops.length) return;
    if (await apply(ops, { pages: true, order: () => goal })) { focusThumb(l[0].nr, true); say(t('pdf.moved', { a: from + 1, b: l[0].nr + 1 })); }
  };
  const a = button('turn', 'pdf.turn.pages', turnPages, actions), b = button('trash', 'pdf.delete.pages', drop, actions);
  button('plus', 'pdf.append', append, actions);
  m.list.after(actions);
  const state = () => { a.disabled = b.disabled = !picked.size; };
  on('chosen', state); on('pages', state); state();
  thumbs.addEventListener('keydown', (e) => {
    if (e.key === 'Delete') drop();
    else if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) { const l = which(); if (l.length) move(e.key === 'ArrowUp' ? Math.max(0, l[0].nr - 1) : Math.min(S.pages.length, l.at(-1).nr + 2)); } else return;
    e.preventDefault(); e.stopPropagation();
  });
  let drag = null;
  thumbs.addEventListener('pointerdown', (e) => { const c = e.target.closest('.thumb'); if (c && !e.button && e.pointerType !== 'touch') drag = { c, y: e.clientY, on: false }; });
  thumbs.addEventListener('pointermove', (e) => {
    if (!drag) return;
    if (!drag.on) {
      if (Math.abs(e.clientY - drag.y) < 6) return;
      drag.on = true; thumbs.setPointerCapture(e.pointerId);
      if (!picked.has(drag.c.page)) focusThumb(drag.c.page.nr);
      drag.line = make('div', 'drop-line'); inner.append(drag.line); drag.c.classList.add('moving');
    }
    const r = thumbs.getBoundingClientRect(), y = e.clientY - r.top;
    if (y < 40) thumbs.scrollTop -= 14; else if (y > r.height - 40) thumbs.scrollTop += 14;
    drag.gap = Math.max(0, Math.min(S.pages.length, Math.round((y + thumbs.scrollTop - 8) / CELL)));
    drag.line.style.top = `${drag.gap * CELL + 3}px`;
  });
  const end = (e) => {
    if (!drag) return;
    const d = drag; drag = null;
    d.line?.remove(); d.c.classList.remove('moving');
    if (!d.on) return;
    if (e.type === 'pointerup') { const eat = (k) => k.stopPropagation(); addEventListener('click', eat, true); setTimeout(() => removeEventListener('click', eat, true), 60); move(d.gap); }
  };
  thumbs.addEventListener('pointerup', end); thumbs.addEventListener('pointercancel', end);
}
async function append() { if (await may()) post({ cmd: 'append' }); }
on('file', async (m) => {
  if (!m.file) return say(t('pdf.append.fail'));
  const from = S.pages.length;
  if (await apply([{ do: 'append', file: m.file }], { pages: true })) goTo(from); else say(t('pdf.append.fail'));
});
entry(t('pdf.append'), append, null, last);

document.addEventListener('keydown', (e) => {
  const inside = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement;
  if (e.key === 'Escape' && mode && !document.querySelector(':popover-open, dialog[open]')) setMode(null);
  else if (e.ctrlKey && e.key === 'z' && !inside) { e.preventDefault(); back(); }
});

if (S.boot.steps?.length) { for (const ops of S.boot.steps) steps.push({ ops, back: true }); savedAt = S.boot.kept; known = steps.length; told(); }
