// Unterschreiben: zeichnen, tippen oder ein Bild nehmen, dann auf die Seite setzen. Alles wird zu Linien, kein Bild landet im PDF.
import { t, add } from '/i18n.js';
import { S, on, ask, post, say, button, mounted, scroller, sheet, topOf } from '/pdf/pdf.js';
import { apply, may, make, press, mode, setMode, spot, pageOf, trace, round, under, RGB, tools } from '/pdf/edit.js';
import { pickNext } from '/pdf/pick.js';
import { icon } from '/pdf/icons.js';

add({
  'pdf.sign': 'Unterschreiben', 'pdf.place': 'Klicke dorthin, wo die Unterschrift stehen soll, oder drücke Enter.', 'pdf.sign.new': 'Neue Unterschrift', 'pdf.sign.t': 'Sie bleibt auf diesem PC und wird nirgends hingeschickt.',
  'pdf.sign.clear': 'Leeren', 'pdf.sign.use': 'Verwenden', 'pdf.sign.saved': 'Unterschrift {n}', 'pdf.sign.drop': 'Unterschrift {n} löschen', 'pdf.sign.draw': 'Zeichnen', 'pdf.sign.type': 'Tippen', 'pdf.sign.image': 'Bild',
  'pdf.sign.name': 'Dein Name', 'pdf.sign.file': 'Bild wählen …', 'pdf.sign.image.t': 'Ein Foto deiner Unterschrift auf hellem Papier reicht.', 'pdf.sign.image.no': 'Auf diesem Bild ist keine Unterschrift zu erkennen. Am besten geht dunkle Schrift auf hellem Papier.', 'pdf.sign.area': 'Feld zum Zeichnen',
}, {
  'pdf.sign': 'Sign', 'pdf.place': 'Click where you want the signature, or press Enter.', 'pdf.sign.new': 'New signature', 'pdf.sign.t': 'It stays on this PC and isn’t sent anywhere.',
  'pdf.sign.clear': 'Clear', 'pdf.sign.use': 'Use', 'pdf.sign.saved': 'Signature {n}', 'pdf.sign.drop': 'Delete signature {n}', 'pdf.sign.draw': 'Draw', 'pdf.sign.type': 'Type', 'pdf.sign.image': 'Image',
  'pdf.sign.name': 'Your name', 'pdf.sign.file': 'Choose image…', 'pdf.sign.image.t': 'A photo of your signature on light paper works fine.', 'pdf.sign.image.no': 'Couldn’t find a signature in this image. Dark ink on light paper works best.', 'pdf.sign.area': 'Drawing area',
});

// Eine Unterschrift ist eine Einheit breit: { strokes, high, line? }. `line` ist die Strichbreite, wenn sie nicht gezeichnet wurde.

let list = [], ghost = null, chosen = null;
const signMenu = make('div', 'menu signs');
signMenu.popover = 'auto';
document.body.append(signMenu);
export const signButton = button('sign', 'pdf.sign', () => signs(), tools);

function picture(s) {
  // `trace` rundet auf Hundertstel, darum tausendfach.
  const v = trace(s.strokes, (s.line ?? .012) * 1000, RGB.navy, 1000);
  v.setAttribute('class', 'ink name'); v.setAttribute('viewBox', `-20 -20 1040 ${s.high * 1000 + 40}`);
  return v;
}
async function signs() {
  if (mode === 'place') return setMode(null);
  if (!await may()) return;
  // Nur bei Bedarf geholt, die Seite hält sie sonst nicht bereit.
  list = await ask('signs').catch(() => null) || [];
  if (!list.length) return create();
  signMenu.replaceChildren(...list.map((s, i) => {
    const row = make('div', 'one'), b = press('', 'pick', () => { signMenu.hidePopover(); place(s); }), x = press('', 'drop', () => { keepSigns(list.filter((o) => o !== s)); signMenu.hidePopover(); });
    b.ariaLabel = t('pdf.sign.saved', { n: i + 1 }); x.title = x.ariaLabel = t('pdf.sign.drop', { n: i + 1 }); x.append(icon('trash'));
    b.append(picture(s)); row.append(b, x);
    return row;
  }), press(t('pdf.sign.new'), '', () => { signMenu.hidePopover(); create(); }));
  under(signMenu, signButton);
}
function keepSigns(l) { list = l; post({ cmd: 'sign', list: l }); }

/** Macht aus einem Bild Linien: je Zeile ein Strich, wo Farbe ist. So lässt es sich setzen wie eine gezeichnete Unterschrift. */
function lines(from) {
  const g = from.getContext('2d'), { data } = g.getImageData(0, 0, from.width, from.height);
  let l = from.width, r = -1, o = from.height, u = -1;
  for (let y = 0, i = 3; y < from.height; y++) for (let x = 0; x < from.width; x++, i += 4) if (data[i] > 90) { if (x < l) l = x; if (x > r) r = x; if (y < o) o = y; if (y > u) u = y; }
  if (r - l < 8 || u - o < 4) return null;
  const w = r - l + 1, h = u - o + 1, k = Math.min(84 / h, 700 / w), c = make('canvas'), q = c.getContext('2d');
  c.width = Math.ceil(w * k); c.height = Math.ceil(h * k);
  q.imageSmoothingQuality = 'high';
  q.drawImage(from, l, o, w, h, 0, 0, w * k, h * k);
  const a = q.getImageData(0, 0, c.width, c.height).data, at = (x, y) => a[(y * c.width + x) * 4 + 3] / 255, unit = (v) => Math.round(v / c.width * 1e4) / 1e4, strokes = [];
  let ink = 0;
  for (let y = 0; y < c.height; y++) for (let x = 0; x < c.width; x++) {
    if (at(x, y) < .3) continue;
    const start = x;
    while (x + 1 < c.width && at(x + 1, y) >= .3) x++;
    ink += x - start + 1;
    // Halb gedeckte Ränder zählen halb, die Enden sind rund.
    const a0 = start + 1 - at(start, y) + .5, a1 = x + at(x, y) - .5, mid = (a0 + a1) / 2;
    strokes.push(a1 > a0 ? [unit(a0), unit(y + .5), unit(a1), unit(y + .5)] : [unit(mid), unit(y + .5)]);
  }
  if (!strokes.length || strokes.length > 2600 || ink > c.width * c.height * .6) return null;
  return { strokes, high: unit(c.height), line: unit(1.25) };
}
function written(text) {
  const c = make('canvas'), g = c.getContext('2d'), font = (px) => `${px}px "Segoe Script", "Segoe Print", cursive`;
  g.font = font(160);
  // Ein langer Name wird kleiner geschrieben, abgeschnitten nie.
  const wide = g.measureText(text).width, k = Math.min(1, 3840 / wide);
  c.width = Math.ceil(wide * k) + 160; c.height = 420;
  g.font = font(160 * k); g.textBaseline = 'middle'; g.fillText(text, 80, 210);
  return lines(c);
}
async function photo(file) {
  const bitmap = await createImageBitmap(file), k = Math.min(1, 1400 / Math.max(bitmap.width, bitmap.height)), c = make('canvas'), g = c.getContext('2d');
  c.width = Math.max(1, bitmap.width * k); c.height = Math.max(1, bitmap.height * k);
  g.drawImage(bitmap, 0, 0, c.width, c.height);
  bitmap.close();
  const all = g.getImageData(0, 0, c.width, c.height), d = all.data, count = new Uint32Array(256);
  // Was durchsichtig ist, gilt als Papier.
  for (let i = 0; i < d.length; i += 4) { const a = d[i + 3] / 255, v = Math.round((d[i] * .3 + d[i + 1] * .59 + d[i + 2] * .11) * a + 255 * (1 - a)); d[i] = v; count[v]++; }
  const level = (part) => { let n = d.length / 4 * part; for (let v = 0; v < 256; v++) if ((n -= count[v]) <= 0) return v; return 255; };
  const dark = level(.002), paper = level(.6);
  if (paper - dark < 50) return null;
  for (let i = 0; i < d.length; i += 4) { d[i + 3] = Math.max(0, Math.min(255, (((paper - d[i]) / (paper - dark)) - .3) * 3 * 255)); }
  g.putImageData(all, 0, 0);
  return lines(c);
}

function create() {
  const d = make('dialog', 'sheet-dialog sign-new'), row = make('div', 'row'), h = make('h2', '', t('pdf.sign.new')), tabs = make('div', 'tabs'), clear = press(t('pdf.sign.clear'), 'quiet', () => { strokes.length = 0; draw(); });
  h.id = 'sign-title'; d.setAttribute('aria-labelledby', h.id); tabs.role = 'tablist';
  const found = { draw: null, type: null, image: null };
  let kind = 'draw';
  const use = press(t('pdf.sign.use'), 'main', () => { const s = kind === 'draw' ? drawn() : found[kind]; if (!s) return; keepSigns([s, ...list].slice(0, 5)); d.close(); place(s); });
  const ready = () => { use.disabled = !(kind === 'draw' ? strokes.length : found[kind]); clear.hidden = kind !== 'draw'; };

  // Zeichnen
  const c = make('canvas'), g = c.getContext('2d'), strokes = [];
  c.ariaLabel = t('pdf.sign.area'); c.role = 'img';
  let now = null;
  const drawn = () => {
    const all = strokes.flat(), xs = all.filter((_, i) => i % 2 === 0), ys = all.filter((_, i) => i % 2), x = Math.min(...xs), y = Math.min(...ys), w = Math.max(...xs) - x || 1;
    return { strokes: strokes.map((l) => l.map((v, i) => Math.round((v - (i % 2 ? y : x)) / w * 1e4) / 1e4)), high: Math.round((Math.max(...ys) - y) / w * 1e4) / 1e4 };
  };
  const draw = () => { g.clearRect(0, 0, c.width, c.height); ready(); };
  const at = (e) => { const r = c.getBoundingClientRect(); return [e.clientX - r.left - 1, e.clientY - r.top - 1]; };
  c.addEventListener('pointerdown', (e) => { const k = devicePixelRatio; c.setPointerCapture(e.pointerId); now = at(e); strokes.push(now); ready(); g.beginPath(); g.moveTo(now[0] * k, now[1] * k); g.lineTo(now[0] * k + .1, now[1] * k); g.stroke(); });
  c.addEventListener('pointermove', (e) => {
    if (!now) return;
    const k = devicePixelRatio;
    for (const x of e.getCoalescedEvents()) { const [a, b] = at(x); if (Math.hypot(a - now.at(-2), b - now.at(-1)) < .8) continue; g.beginPath(); g.moveTo(now.at(-2) * k, now.at(-1) * k); g.lineTo(a * k, b * k); g.stroke(); now.push(a, b); }
  });
  const end = () => { now = null; };
  c.addEventListener('pointerup', end); c.addEventListener('pointercancel', end);

  // Tippen
  const typing = make('div', 'panel'), label = make('label', '', t('pdf.sign.name')), name = make('input'), shown = make('div', 'paper-look');
  name.id = 'sign-name'; label.htmlFor = name.id; name.autocomplete = 'off'; name.spellcheck = false; name.maxLength = 60;
  name.addEventListener('input', () => { const s = found.type = name.value.trim() ? written(name.value.trim()) : null; shown.replaceChildren(...(s ? [picture(s)] : [])); ready(); });
  name.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !use.disabled) { e.preventDefault(); use.click(); } });
  typing.append(label, name, shown);

  // Bild
  const image = make('div', 'panel'), file = make('input'), why = make('p', '', t('pdf.sign.image.t')), seen = make('div', 'paper-look');
  file.type = 'file'; file.accept = 'image/png,image/jpeg,image/webp,image/bmp,image/gif'; file.hidden = true; why.role = 'status';
  file.addEventListener('change', async () => {
    if (!file.files[0]) return;
    const s = found.image = await photo(file.files[0]).catch(() => null);
    file.value = '';
    seen.replaceChildren(...(s ? [picture(s)] : [])); why.textContent = t(s ? 'pdf.sign.image.t' : 'pdf.sign.image.no');
    ready();
  });
  image.append(why, press(t('pdf.sign.file'), 'quiet', () => file.click()), file, seen);

  const panels = { draw: c, type: typing, image };
  const show = (to) => {
    kind = to;
    for (const b of tabs.children) { b.ariaSelected = String(b.dataset.kind === to); b.tabIndex = b.dataset.kind === to ? 0 : -1; }
    for (const [k, e] of Object.entries(panels)) e.hidden = k !== to;
    ready();
  };
  for (const k of Object.keys(panels)) { const b = press(t(`pdf.sign.${k}`), '', () => { show(k); if (k === 'type') name.focus(); }); b.role = 'tab'; b.dataset.kind = k; tabs.append(b); }
  tabs.addEventListener('keydown', (e) => { const l = [...tabs.children], to = { ArrowRight: 1, ArrowLeft: -1 }[e.key]; if (!to) return; const b = l.at((l.indexOf(document.activeElement) + to) % l.length); show(b.dataset.kind); b.focus(); e.preventDefault(); });
  row.append(clear, press(t('pdf.cancel'), 'quiet', () => d.close()), use);
  d.append(h, make('p', '', t('pdf.sign.t')), tabs, c, typing, image, row);
  d.addEventListener('close', () => d.remove());
  document.body.append(d);
  show('draw');
  d.showModal();
  const k = devicePixelRatio;
  c.width = c.clientWidth * k; c.height = c.clientHeight * k;
  g.lineWidth = 2.6 * k; g.lineCap = g.lineJoin = 'round'; g.strokeStyle = `rgb(${RGB.navy.join()})`;
}

// ---- Setzen

function place(s) {
  chosen = s;
  setMode('place');
  scroller.focus({ preventScroll: true });
  say(t('pdf.place'), true);
}
on('mode', (to, from) => { if (from === 'place') { ghost?.remove(); ghost = null; }
  if (from === 'place' || from === 'note') say(''); });
/** Größe und Mitte: in ein Feld hinein so groß wie das Feld, sonst wie eine Unterschrift auf Papier. */
function fit(p, x, y) {
  const s = chosen, f = p.marks?.find(({ kind, lines, locked, b }) => (kind === 'place' || kind === 'text' && !lines && !locked) && x >= b[0] - 3 && x <= b[0] + b[2] + 3 && y >= b[1] - 3 && y <= b[1] + b[3] + 3);
  let k = Math.min(130, p.w * .3, 32 / Math.max(s.high, .01));
  if (f) {
    k = Math.min(k * 1.3, f.b[2] * .94, Math.max(16, f.b[3] * .96) / Math.max(s.high, .01));
    y = f.b[1] + f.b[3] / 2;
    x = Math.max(f.b[0] + k / 2 + 2, Math.min(f.b[0] + f.b[2] - k / 2 - 2, x));
  }
  const half = s.high * k / 2;
  return [k, Math.max(k / 2 + 1, Math.min(p.w - k / 2 - 1, x)), Math.max(half + 1, Math.min(p.h - half - 1, y))];
}
const width = (k) => round(chosen.line ? chosen.line * k : Math.max(.6, k * .0093));
async function put(p, x, y) {
  const [k, mx, my] = fit(p, x, y), s = chosen;
  const op = { do: 'ink', page: p.nr, strokes: s.strokes.map((l) => l.map((v, i) => round(v * k + (i % 2 ? my - s.high * k / 2 : mx - k / 2)))), color: RGB.navy, width: width(k), sign: true };
  setMode(null);
  pickNext(p, 'sign');
  if (!await apply([op], { page: p })) pickNext(null);
}
sheet.addEventListener('click', (e) => { const p = mode === 'place' && pageOf(e); if (p) { e.stopImmediatePropagation(); put(p, ...spot(e, p)); } }, true);
/** Ohne Maus: ins erste sichtbare Unterschriftsfeld, sonst in die Mitte des Bildes. Danach rücken die Pfeiltasten sie zurecht. */
document.addEventListener('keydown', (e) => {
  if (mode !== 'place' || e.key !== 'Enter' || e.target.closest?.('button, input, textarea, dialog')) return;
  e.preventDefault();
  const top = scroller.scrollTop, high = scroller.clientHeight;
  for (const p of [...mounted].sort((a, b) => a.nr - b.nr)) for (const { kind, b } of p.marks ?? []) { const y = topOf(p.nr) + b[1] * S.scale; if (kind === 'place' && y > top && y < top + high) return put(p, b[0] + b[2] / 2, b[1] + b[3] / 2); }
  const p = S.pages[S.current];
  put(p, p.w / 2, Math.max(20, Math.min(p.h - 20, (top + high * .4 - topOf(p.nr)) / S.scale)));
});
sheet.addEventListener('pointermove', (e) => {
  if (mode !== 'place') return;
  const p = pageOf(e);
  if (!p) return ghost?.remove();
  const [k, x, y] = fit(p, ...spot(e, p));
  if (ghost?.of !== chosen || ghost.k !== k) { ghost?.remove(); ghost = trace(chosen.strokes, width(k), RGB.navy, k, -k / 2, -chosen.high * k / 2); ghost.of = chosen; ghost.k = k; }
  ghost.style.cssText = `position:absolute;width:1px;height:1px;transform-origin:0 0;transform:scale(${S.scale}) translate(${x}px,${y}px)`;
  if (ghost.parentNode !== p.el) p.el.append(ghost);
}, { passive: true });
