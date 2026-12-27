// Bedienung über dem Video. Die App schickt den Stand mindestens einmal je Sekunde, dazwischen läuft die Zeit hier weiter.
import { add, t, setLanguage } from '../i18n.js';
add({
  back: 'Zurück zum Tab', close: 'Schließen und anhalten', play: 'Weiter', pause: 'Pause', again: 'Von vorn', less: '10 Sekunden zurück', more: '10 Sekunden vor',
  mute: 'Ton aus', unmute: 'Ton an', volume: 'Lautstärke', line: 'Zeitleiste', live: 'Live', tolive: 'Zur Live-Stelle', of: '{a} von {b}',
}, {
  back: 'Back to tab', close: 'Close and pause', play: 'Play', pause: 'Pause', again: 'Replay', less: 'Rewind 10 seconds', more: 'Skip forward 10 seconds',
  mute: 'Mute', unmute: 'Unmute', volume: 'Volume', line: 'Seek bar', live: 'Live', tolive: 'Go to live', of: '{a} of {b}',
});

const $ = (id) => document.getElementById(id);
const body = document.body, line = $('line'), level = $('level'), tip = $('tip');
const send = (cmd, args = {}) => chrome.webview.postMessage({ cmd, args });
const act = (what, value = null) => send('mini.do', { what, value });

const PICS = {
  back: '<path d="M8.400 15.600H5.200A1.600 1.600 0 0 1 3.600 14V6a1.600 1.600 0 0 1 1.600-1.600h9.600A1.600 1.600 0 0 1 16.400 6v3"/><path d="M16.200 15.800 10.600 10.200M10.400 14V10h4"/>',
  close: '<path d="m5.600 5.600 8.800 8.800M14.400 5.600l-8.800 8.800"/>',
  play: '<path d="M6.800 4.300v11.400a.6.6 0 0 0 .9.500l9-5.700a.6.6 0 0 0 0-1l-9-5.700a.6.6 0 0 0-.9.500Z"/>',
  pause: '<rect x="5.400" y="4.200" width="3" height="11.600" rx="1"/><rect x="11.600" y="4.200" width="3" height="11.600" rx="1"/>',
  again: '<path fill="none" stroke-width="1.800" d="M5 6.400A6.200 6.200 0 1 1 3.800 10"/><path fill="none" stroke-width="1.800" d="M4.400 3v3.800h3.800"/>',
  less: '<path d="M6 5.200A6.600 6.600 0 1 1 3.400 10.500"/><path d="M8.600 2.500 5.800 5.200l2.800 2.700"/><text x="10" y="13.100">10</text>',
  more: '<path d="M14 5.200a6.600 6.600 0 1 0 2.600 5.300"/><path d="m11.400 2.500 2.800 2.700-2.800 2.700"/><text x="10" y="13.100">10</text>',
  sound: '<path d="M9.400 5 6.400 7.600H4v4.800h2.400l3 2.600Z"/><path d="M12 7.800a3.200 3.200 0 0 1 0 4.400M14 5.800a6 6 0 0 1 0 8.400"/>',
  muted: '<path d="M9.400 5 6.400 7.600H4v4.800h2.400l3 2.600Z"/><path d="m12.200 8 4 4M16.200 8l-4 4"/>',
};
/** Setzt Bild und Namen nur, wenn sich etwas ändert. */
function face(id, pic, word = pic) {
  const el = $(id), key = `${pic}|${word}|${t(word)}`;
  if (el.dataset.key === key) return;
  el.dataset.key = key;
  el.innerHTML = `<svg viewBox="0 0 20 20" aria-hidden="true">${PICS[pic]}</svg>`;
  el.ariaLabel = el.title = t(word);
}

// ---- Stand

let s = null, at = 0;          // letzter Stand und wann er kam
let shown = 0, last = 0;       // gezeigte Stelle, gleitet kleine Abweichungen weg
let leaving = false;
let scrub = null;              // Stelle unter dem Finger
const hush = new Map();        // Was gerade geklickt wurde, gilt bis zur nächsten sicheren Meldung

const clock = (x, long = false) => {
  x = Math.max(0, Math.floor(x));
  const h = Math.floor(x / 3600), m = Math.floor(x / 60) % 60, sec = String(x % 60).padStart(2, '0');
  return h || long ? `${h}:${String(m).padStart(2, '0')}:${sec}` : `${m}:${sec}`;
};
const span = () => (s ? s.to - s.from : 0);
/** Eine Live-Übertragung, in der man zurückspringen kann. */
const seekable = () => s && (s.live ? span() > 30 : span() > 0);
const real = () => {
  if (!s) return 0;
  const gone = (performance.now() - at) / 1000;
  const x = s.paused || s.waiting || s.ended ? s.t : s.t + gone * s.rate;
  return s.live ? x : Math.min(x, s.to);
};
const edge = () => s.to + (s.live ? (performance.now() - at) / 1000 : 0);
const share = (x) => { const end = edge(); return end > s.from ? Math.min(1, Math.max(0, (x - s.from) / (end - s.from))) : 0; };
const atLive = () => s.live && edge() - real() < 12;

function local(key, value) { if (s) { s[key] = value; hush.set(key, performance.now() + 600); } }
function take(next) {
  const now = performance.now();
  for (const [k, until] of hush) { if (now < until && s) next[k] = s[k]; else hush.delete(k); }
  if (hush.has('t')) next.t = real();
  if (!s || Math.abs(next.t - real()) > .7) shown = next.t;
  s = next;
  at = now;
  if (!leaving) body.classList.add('in');
  draw();
}

function draw() {
  if (!s) return;
  body.classList.toggle('paused', s.paused);
  body.classList.toggle('waiting', s.waiting);
  body.classList.toggle('still', !seekable());
  face('play', s.ended ? 'again' : s.paused ? 'play' : 'pause');
  const quiet = s.muted || s.volume === 0;
  face('sound', quiet ? 'muted' : 'sound', quiet ? 'unmute' : 'mute');
  level.style.setProperty('--v', quiet ? 0 : s.volume);
  level.ariaValueNow = Math.round((quiet ? 0 : s.volume) * 100);
  const live = $('live');
  live.hidden = !s.live;
  live.classList.toggle('now', atLive());
  live.disabled = atLive();
  live.title = atLive() ? '' : t('tolive');
  $('buf').style.transform = `scaleX(${share(s.buffered)})`;
  moment();
}
/** Alles, was mit der Zeit läuft. */
function moment() {
  const x = scrub ?? shown, k = share(x), wide = innerWidth - 28;
  $('done').style.transform = `scaleX(${body.classList.contains('on') ? k : share(Math.min(real() + (s.paused ? 0 : s.rate), edge()))})`;
  $('knob').style.transform = `translateX(${k * wide}px)`;
  const long = s.to >= 3600;
  const text = s.live ? (seekable() && !atLive() ? `−${clock(edge() - x)}` : '') : clock(x, long);
  const now = $('time');
  if (now.dataset.v !== text) {
    now.dataset.v = text;
    now.textContent = text;
    if (!s.live && s.to) { const all = document.createElement('small'); all.textContent = ` / ${clock(s.to)}`; now.append(all); }
    line.ariaValueNow = Math.round(x);
    line.ariaValueText = s.live ? text || t('live') : t('of', { a: clock(x), b: clock(s.to) });
  }
  line.ariaValueMin = Math.round(s.from);
  line.ariaValueMax = Math.round(s.to);
}

let frame = 0;
/** Läuft nur, solange die Bedienung zu sehen ist. */
function run(now) {
  frame = 0;
  if (!body.classList.contains('on') || !s) return;
  const dt = Math.min(.1, (now - last) / 1000), goal = real();
  last = now;
  shown = Math.abs(goal - shown) > .7 || s.paused ? goal : shown + (goal - shown) * Math.min(1, dt * 12);
  moment();
  frame = requestAnimationFrame(run);
}

// ---- Zeigen und verbergen

let idle = 0, over = false;
function wake(ms = 2400) {
  clearTimeout(idle);
  idle = setTimeout(sleep, ms);
  if (body.classList.contains('on')) return;
  body.classList.add('on');
  send('mini.hover', { on: true });
  shown = real();
  last = performance.now();
  frame ||= requestAnimationFrame(run);
}
function sleep() {
  const busy = scrub !== null || body.classList.contains('dragging') || document.querySelector('.held, .edge.held') || (over && document.querySelector('.b:hover, #line:hover, #vol:hover')) || document.querySelector(':focus-visible');
  if (busy) return wake();
  body.classList.remove('on');
  send('mini.hover', { on: false });
  if (s) moment();
}
document.addEventListener('pointermove', () => { over = true; wake(); });
document.documentElement.addEventListener('pointerleave', () => { over = false; if (body.classList.contains('on')) wake(260); });

// ---- Knöpfe

function toggle() {
  if (!s) return;
  if (s.ended) { local('ended', false); jump(s.from); }
  const go = s.paused || s.ended;
  s.t = real(); at = performance.now();
  local('paused', !go);
  act(go ? 'play' : 'pause');
  draw();
}
function jump(x) {
  if (!seekable()) return;
  x = Math.min(Math.max(x, s.from), s.live ? edge() - 1 : s.to);
  s.t = shown = x; at = performance.now();
  local('t', x); local('ended', false);
  act('seek', x);
  draw();
}
const skip = (by) => jump(real() + by);
function mute() { if (!s) return; const on = !(s.muted || s.volume === 0); local('muted', on); if (!on && s.volume === 0) loud(.5); else act('mute', on); draw(); }
function loud(v) { if (!s) return; v = Math.min(1, Math.max(0, v)); local('volume', v); local('muted', v === 0); act('volume', v); draw(); }

$('back').onclick = () => send('mini.back');
$('close').onclick = () => send('mini.close');
$('play').onclick = toggle;
$('less').onclick = () => skip(-10);
$('more').onclick = () => skip(10);
$('sound').onclick = mute;
$('live').onclick = () => jump(edge());

/** Ziehen auf einer Leiste, Anteil 0 bis 1. */
function slide(el, inset, move, end) {
  const part = (e) => { const r = el.getBoundingClientRect(); return Math.min(1, Math.max(0, (e.clientX - r.left - inset[0]) / (r.width - inset[0] - inset[1]))); };
  el.addEventListener('pointerdown', (e) => {
    if (e.button) return;
    el.setPointerCapture(e.pointerId);
    el.classList.add('held'); el.parentElement.classList.toggle('held', el === level);
    move(part(e));
    const go = (e) => move(part(e));
    el.addEventListener('pointermove', go);
    el.addEventListener('lostpointercapture', (e) => {
      el.removeEventListener('pointermove', go);
      el.classList.remove('held'); el.parentElement.classList.remove('held');
      end?.(part(e));
    }, { once: true });
  });
  return part;
}
let asked = 0;
const spot = (k) => s.from + k * (edge() - s.from);
const say = (k) => {
  const x = spot(k);
  tip.textContent = s.live ? `−${clock(edge() - x)}` : clock(x);
  const half = tip.offsetWidth / 2 + 6;
  tip.style.transform = `translateX(calc(${Math.min(innerWidth - half, Math.max(half, 14 + k * (innerWidth - 28)))}px - 50%))`;
};
const over_line = slide(line, [14, 14], (k) => {
  if (!s) return;
  scrub = spot(k);
  say(k); moment();
  // Das Bild folgt beim Ziehen, aber nicht bei jedem Pixel.
  if (performance.now() - asked > 180) { asked = performance.now(); act('seek', scrub); }
}, () => { if (scrub === null) return; const x = scrub; scrub = null; jump(x); });
line.addEventListener('pointermove', (e) => { if (s) say(over_line(e)); });
slide(level, [4, 8], loud);
$('vol').addEventListener('wheel', (e) => { if (!e.ctrlKey && s) loud((s.muted ? 0 : s.volume) - Math.sign(e.deltaY) * .05); }, { passive: true });

// ---- Verschieben und Größe

const place = (e) => ({ x: Math.round(e.screenX * devicePixelRatio), y: Math.round(e.screenY * devicePixelRatio) });
function follow(el, e) {
  let next = null;
  const move = (e) => { if (!next) requestAnimationFrame(() => { send('mini.at', next); next = null; }); next = place(e); };
  el.addEventListener('pointermove', move);
  el.addEventListener('lostpointercapture', () => {
    el.removeEventListener('pointermove', move);
    body.classList.remove('dragging'); el.classList.remove('held');
    send('mini.drop', next ?? {});
  }, { once: true });
  send('mini.grab', { edge: el.dataset.edge ?? '', ...place(e) });
}
const stage = $('stage');
// Auch wer auf einem Knopf ansetzt, darf ziehen. Klein ist sonst kaum freie Fläche übrig.
for (const el of [stage, ...document.querySelectorAll('#top .b, #mid .b')]) el.addEventListener('pointerdown', (e) => {
  if (e.button) return;
  const from = e;
  el.setPointerCapture(e.pointerId);
  const start = (e) => {
    if (Math.hypot(e.screenX - from.screenX, e.screenY - from.screenY) < 4) return;
    quit();
    body.classList.add('dragging');
    follow(el, from);
    // Das Loslassen zählt dann nicht als Klick auf den Knopf.
    const swallow = (e) => { e.stopPropagation(); e.preventDefault(); };
    el.addEventListener('click', swallow, { capture: true, once: true });
    el.addEventListener('lostpointercapture', () => setTimeout(() => el.removeEventListener('click', swallow, true), 0), { once: true });
  };
  // Ein Klick ohne Ziehen holt die Tastatur her, Knöpfe tun das nie.
  const up = () => { quit(); if (el === stage) { document.activeElement?.blur(); send('mini.focus'); } };
  const quit = () => { el.removeEventListener('pointermove', start); el.removeEventListener('pointerup', up); };
  el.addEventListener('pointermove', start);
  el.addEventListener('pointerup', up);
});
stage.addEventListener('dblclick', () => send('mini.back'));
for (const side of ['n', 'e', 's', 'w', 'nw', 'ne', 'sw', 'se']) {
  const el = document.createElement('div');
  el.className = 'edge';
  el.dataset.edge = side;
  el.addEventListener('pointerdown', (e) => { if (!e.button) { el.setPointerCapture(e.pointerId); el.classList.add('held'); follow(el, e); } });
  body.append(el);
}
addEventListener('wheel', (e) => { if (e.ctrlKey) { e.preventDefault(); send('mini.zoom', { by: e.deltaY < 0 ? 1.08 : 1 / 1.08 }); } }, { passive: false });
addEventListener('resize', () => { if (s) moment(); });

// ---- Tastatur

addEventListener('keydown', (e) => {
  const on = document.activeElement, button = on instanceof HTMLButtonElement;
  if ((e.key === ' ' || e.key === 'Enter') && button) return wake();
  const vol = s ? (s.muted ? 0 : s.volume) : 0;
  const keys = {
    ' ': toggle, k: toggle, Escape: () => send('mini.close'), m: mute,
    ArrowLeft: () => (on === level ? loud(vol - .05) : skip(-10)), ArrowRight: () => (on === level ? loud(vol + .05) : skip(10)),
    ArrowUp: () => loud(vol + .05), ArrowDown: () => loud(vol - .05), Home: () => s && jump(s.from), End: () => s && jump(edge()),
  };
  const f = !e.ctrlKey && !e.altKey && keys[e.key];
  if (e.key !== 'Escape') wake();
  if (f) { e.preventDefault(); f(); }
});
addEventListener('contextmenu', (e) => e.preventDefault());

// ---- Von der App

const hear = {
  'mini.look'(d) {
    setLanguage(d.language ?? 'auto', d.system ?? 'de');
    if (/^#[0-9a-f]{6}$/i.test(d.site ?? '')) document.documentElement.style.setProperty('--site', d.site); else document.documentElement.style.removeProperty('--site');
    face('back', 'back'); face('close', 'close'); face('less', 'less'); face('more', 'more');
    $('live').textContent = t('live');
    line.ariaLabel = t('line');
    level.ariaLabel = t('volume');
    draw();
  },
  'mini.state': take,
  'mini.focus'(on) { body.classList.toggle('keys', on); if (on) wake(); else document.activeElement?.blur(); },
  'mini.leave'() { leaving = true; body.classList.remove('in', 'on'); },
  'mini.hidden'() { s = null; leaving = false; scrub = null; hush.clear(); clearTimeout(idle); body.className = ''; document.activeElement?.blur(); },
};
chrome.webview.addEventListener('message', ({ data }) => hear[data.event]?.(data.data));
send('mini.ready');
