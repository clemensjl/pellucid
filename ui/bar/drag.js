// Ziehen in der Tab-Leiste: Das Gezogene hängt 1:1 an der Maus, die anderen machen Platz. Losgelassen wird erst am Ende
// etwas gemeldet, darum ist Esc jederzeit folgenlos.
import { call } from '../ipc.js';
import { state } from './state.js';
import * as groups from './groups.js';
import * as split from './split.js';
import * as tabs from './tabs.js';
import { strip, run, lit, bar, els } from './strip.js';

/** So lange muss ein Tab auf einem anderen ruhen, bis Loslassen daraus eine Gruppe macht. */
const DWELL = 220;
let held = null; // {tab | chip, el, moves: [{el, dx}], px, now, live, list, me, slot, into, since, armed}

export const pieces = () => (held?.live ? flat(held.list) : null);
/** Tab, mit dem die helle Scheibe unterwegs ist. Die Vorschau am Rand macht zwischendurch einen anderen aktiv. */
export const carries = () => (held?.live ? held.lit : 0);
export const holds = (p) => !!held?.live && (p === held.me || !!held.me.parts?.includes(p));

/** Stücke für diesen Zug. Zieht man eine Gruppe, sind auch die anderen je ein Block. */
function plan(what) {
  const all = tabs.pieces(), single = [];
  tabs.measure(all);
  // Zwei Tabs, die nebeneinander offen sind, bewegen sich zusammen.
  for (const p of all) if (p.join === 'r') single.push({ parts: [single.pop(), p] }); else single.push(p);
  if (what.tab) return { list: single, me: single.find((p) => p.tab === what.tab || p.parts?.some((x) => x.tab === what.tab)) };
  const list = [];
  let block = null;
  for (const p of single) {
    if (p.chip) list.push(block = { group: p.chip, parts: [p] });
    else if (block) block.parts.push(...(p.parts ?? [p]));
    else list.push(p.parts ? p : { parts: [p], pinned: p.pinned });
    if (p.end || p.packed) block = null;
  }
  return { list, me: list.find((b) => b.group === what.chip) };
}
const flat = (list) => list.flatMap((p) => p.parts ?? p);
const edge = (p) => { const a = p.parts?.[0] ?? p, z = p.parts?.at(-1) ?? p; return { x: a.x, to: z.x + z.w, mid: (a.x + z.x + z.w) / 2, w: z.x + z.w - a.x }; };

/** Rückt `me` ein Stück weiter, wenn dort jemand Platz machen darf. */
function swap(list, me, by) {
  const i = list.indexOf(me), other = list[i + by];
  if (!other || !!other.pinned !== !!me.pinned) return false;
  list.splice(i, 1);
  list.splice(i + by, 0, me);
  return true;
}

/** Hat das Gezogene mit dieser Lage seinen Nachbarn überholt? `share`: wie weit seine Mitte dafür über die des Nachbarn muss. */
function beyond(p, by, x, w, share) {
  const o = edge(p), front = by > 0 ? x + w : x;
  // Aus einer Gruppe heraus und wieder hinein genügt ein Viertel, sonst müsste man dafür den nächsten Tab überholen.
  if (p.end) return by > 0 ? front > o.x + w / 4 : front < o.to - w / 4;
  // In eine offene Gruppe hinein, und alles, was selbst ein Block ist.
  if (p.chip && !p.packed || held?.chip) return by > 0 ? front > o.mid : front < o.mid;
  return (x + w / 2 - o.mid) * by > share * Math.min(o.w, w);
}

function find(x, w, share) {
  const { list, me } = held;
  for (let n = list.length; n--;) {
    const i = list.indexOf(me);
    const by = [1, -1].find((d) => list[i + d] && beyond(list[i + d], d, x, w, share) && swap(list, me, d));
    if (!by) return n < list.length - 1;
    tabs.measure(flat(list));
  }
  return true;
}

/** Tab oder eingeklappte Gruppe genau unter dem Gezogenen. */
function under(x, w) {
  if (held.me.parts || held.me.pinned) return null;
  const { list, me } = held, i = list.indexOf(me);
  if (inGroup(list, me)) return null;
  return [list[i + 1], list[i - 1]].find((p) => p && !p.pinned && (p.tab || p.packed) && Math.abs(x + w / 2 - edge(p).mid) < .3 * Math.min(p.w, w)) ?? null;
}
/** Gruppe, in der dieses Stück jetzt steht. */
function inGroup(list, me) {
  let g = 0;
  for (const p of list) {
    if (p === me) return g;
    if (p.chip && !p.packed) g = p.chip; else if (p.end) g = 0;
  }
  return 0;
}
const before = (list, me) => flat(list.slice(0, list.indexOf(me))).reduce((n, p) => n + (p.tab ? 1 : p.inside?.length ?? 0), 0);

run.addEventListener('pointerdown', (e) => {
  if (e.button !== 0 || held || e.target.closest('.tab-btn, input')) return;
  const tab = tabs.tabAt(e), g = !tab && groups.at(e);
  if (!tab && !g) return;
  const before = state.active;
  if (tab) tabs.select(tab.id);
  held = { tab: tab?.id, chip: g?.id, el: tab ? els.get(tab.id) : groups.chip(g.id), px: e.clientX, py: e.clientY, now: e.clientX, y: e.clientY, before, live: false };
  run.setPointerCapture(e.pointerId);
});
run.addEventListener('pointermove', (e) => {
  if (!held) return;
  held.now = e.clientX;
  held.y = e.clientY;
  if (held.live || (Math.abs(e.clientX - held.px) < 5 && Math.abs(e.clientY - held.py) < 14)) return;
  const { list, me } = plan(held);
  if (!me || list.length < 2) return;
  Object.assign(held, { list, me, live: true, start: edge(me).x, scroll: strip.scrollLeft });
  held.moves = (me.parts ?? [me]).filter((p) => !p.end).flatMap((p) => [{ el: p.chip ? groups.chip(p.chip) : els.get(p.tab), dx: p.x - held.start }, ...(p.inside ?? []).map((id) => ({ el: els.get(id), dx: 0 }))]).filter((m) => m.el);
  if ((me.parts ?? [me]).some((p) => p.tab === state.active)) held.lit = state.active;
  if (held.lit) held.moves.push({ el: lit, dx: held.moves.find((m) => m.el === els.get(state.active))?.dx ?? 0 });
  if (held.chip) held.moves.push({ el: groups.line(held.chip), dx: 0, line: true });
  bar.classList.remove('settling');
  bar.classList.add('dragging');
  for (const m of held.moves) m.el.classList.add('held');
  // Damit Esc hier ankommt und nicht in der Webseite.
  call('app.focus', { to: 'bar' });
  follow();
});

function follow() {
  if (!held?.live) return;
  const { me, list } = held;
  if (strip.classList.contains('over')) {
    const r = strip.getBoundingClientRect();
    if (held.now < r.left + 36) strip.scrollLeft -= 9;
    else if (held.now > r.right - 36) strip.scrollLeft += 9;
  }
  const raw = held.start + held.now - held.px + strip.scrollLeft - held.scroll;
  const w = edge(me).w;
  if (find(raw, w, .3)) tabs.layout(flat(list));
  // Über den Rand hinaus gibt es nur zäh nach.
  const all = flat(list).filter((p) => !!p.pinned === !!me.pinned);
  const min = Math.min(...all.map((p) => p.x)), max = Math.max(...all.map((p) => p.x + p.w)) - w;
  const over = raw < min ? raw - min : raw > max ? raw - max : 0;
  const x = over ? (over < 0 ? min : max) + (over * 40 * .55) / (40 + .55 * Math.abs(over)) : raw;
  for (const m of held.moves) {
    const to = x + m.dx;
    if (m.line) { groups.shift(m.el, to); continue; }
    m.el.style.transform = `translateX(${to}px)`;
    m.el.was.x = to;
  }
  dock();
  aim(held.side ? null : under(raw, w));
  held.frame = requestAnimationFrame(follow);
}

/** Hängt der Tab über dem linken oder rechten Rand der Seite, macht sie dort schon Platz. */
function dock() {
  if (!held.tab || held.me.parts) return;
  const { tab, before } = held;
  let side = split.side(held.now, held.y);
  const beside = side && split.neighbour(tab, before, side);
  if (!beside) side = null;
  if (side === (held.side ?? null)) return;
  held.side = side;
  held.beside = beside;
  held.el.classList.toggle('joining', !!side);
  split.preview(state.tabs.find((x) => x.id === tab), side);
  call('split.preview', side ? { beside, side } : { beside: tab });
}
function aim(into) {
  if (into !== held.into) { mark(false); held.into = into; held.since = performance.now(); }
  if (into && !held.armed && performance.now() - held.since > DWELL) mark(true);
}
function mark(on) {
  if (!!held.armed === on) return;
  held.armed = on;
  const { into } = held;
  (into.tab ? els.get(into.tab) : groups.chip(into.chip))?.classList.toggle('into', on);
  held.el.classList.toggle('joining', on);
}

function finish(cancel) {
  const h = held;
  if (!h) return;
  if (!h.live) {
    held = null;
    if (h.chip && !cancel) groups.press(h.chip);
    return;
  }
  cancelAnimationFrame(h.frame);
  const { armed, into, list, me } = h;
  if (h.side) {
    h.el.classList.remove('joining');
    split.preview(null, null);
    if (cancel) call('split.preview', { beside: h.tab });
    else call('split.open', { tab: h.tab, beside: h.beside, side: h.side });
    cancel = true;
  }
  if (armed) mark(false);
  else if (!cancel) { find(h.start + h.now - h.px + strip.scrollLeft - h.scroll, edge(me).w, 0); }
  held = null;
  for (const m of h.moves) if (m.line) m.el.classList.remove('held');
  bar.classList.replace('dragging', 'settling');
  setTimeout(() => { for (const m of h.moves) m.el.classList.remove('held'); if (!held) bar.classList.remove('settling'); }, 360);
  if (!cancel) {
    if (armed) { if (into.tab) groups.create([into.tab, h.tab]); else call('group.add', { id: into.chip, tabs: [h.tab] }); }
    else send(list, me);
  }
  tabs.draw();
  call('app.focus', { to: 'page' });
}
/** Meldet die neue Stelle und zeigt sie sofort. */
function send(list, me) {
  const index = before(list, me), whole = !!me.group, group = whole ? 0 : inGroup(list, me);
  const ids = whole ? state.tabs.filter((x) => x.group === me.group).map((x) => x.id) : (me.parts ?? [me]).map((p) => p.tab);
  const moved = state.tabs.filter((x) => ids.includes(x.id)), rest = state.tabs.filter((x) => !ids.includes(x.id));
  const first = moved[0];
  if (!first || (state.tabs.indexOf(first) === index && (whole || first.group === group))) return;
  if (!whole) for (const x of moved) x.group = group;
  state.tabs = rest.toSpliced(index, 0, ...moved);
  if (!whole) call('tab.move', { id: first.id, index, group }); else call('group.move', { id: me.group, index });
}
run.addEventListener('pointerup', () => finish(false));
run.addEventListener('pointercancel', () => finish(true));
run.addEventListener('lostpointercapture', () => finish(true));
addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || !held?.live) return;
  e.preventDefault();
  e.stopPropagation();
  finish(true);
}, true);

/** Tabs kommen und gehen auch während des Ziehens. Dann gilt weiter die Reihenfolge unter der Maus. */
export function refresh() {
  if (!held?.live) return;
  const fresh = tabs.pieces(), known = new Set(flat(held.list).flatMap((p) => [p.tab, ...(p.inside ?? [])]));
  const same = state.tabs.length === [...known].filter(Boolean).length && state.tabs.every((x) => known.has(x.id));
  if (same && fresh.length === flat(held.list).length) return;
  finish(true);
}

/** Dasselbe mit der Tastatur: ein Stück weiter oder ganz ans Ende. */
export function step(what, by) {
  const { list, me } = plan(what);
  if (!me) return;
  while (swap(list, me, Math.sign(by)) && !Number.isFinite(by));
  send(list, me);
  tabs.draw();
}
