// Adressleiste: zeigt die Domain, wird beim Hineinklicken zur vollen Adresse, schlägt ab dem ersten Zeichen vor.
import { call, on } from '../ipc.js';
import { t } from '../i18n.js';
import { state, activeTab, internal, extensionOf } from './state.js';
import { icon, engine, hostOf, ownerOf } from './icons.js';
import { open, post, close, showing, toggle } from './float.js';
import { select, titleOf } from './tabs.js';
import { alike, continues, target } from './match.js';

const $ = (id) => document.getElementById(id);
const box = $('address'), input = $('addr'), shown = $('shown'), lead = $('lead'), site = $('site'), symbol = $('engine'), star = $('star'), chips = $('chips');
const ENGINES = { google: 'Google', duckduckgo: 'DuckDuckGo', bing: 'Bing', brave: 'Brave', ecosia: 'Ecosia', startpage: 'Startpage' };

const ROWS = 8, HEAD = 5;
let active = false;    // Feld ist gerade in Bearbeitung
let typed = '';        // was wirklich getippt wurde, ohne Vervollständigung
let results = [];      // letzte Treffer aus Verlauf, Lesezeichen und bekannten Websites
let web = [];          // letzte Vorschläge der Suchmaschine
let rows = [];         // was die Liste zeigt
let at = 0;            // gewählte Zeile
let moved = false;     // mit den Pfeilen gewählt
let grow = false;      // letzte Eingabe hat Text angehängt, also darf vervollständigt werden
let ask = 0;           // Nummer der letzten Frage; ältere Antworten fallen weg
let late = 0;
let soon = 0;

// ---- Anzeige

// Ein Name vor dem @ sieht aus wie die Website, ist aber nur eine Anmeldung.
const urlOf = (tab) => (!tab || tab.url.startsWith('pellucid:start') ? '' : (tab?.url ?? '').replace(/^(https?:\/\/)[^/?#]*@/, '$1'));
let drawn = '';
export function draw() {
  const tab = activeTab();
  if (!tab) return;
  const url = urlOf(tab);
  const key = `${tab.id}|${url}|${tab.failed ?? ''}|${tab.safety ?? ''}`;
  if (key === drawn) return;
  drawn = key;
  if (!active) input.value = url;
  const inner = internal(tab);
  shown.classList.toggle('empty', !url);
  shown.textContent = !url ? t('addr.empty') : inner ? titleOf(tab) : extensionOf(url)?.name ?? ownerOf(url);
  // Das Schloss kommt nur, wenn die Verbindung wirklich in Ordnung ist. `https://` allein reicht nicht.
  const safe = !inner && tab.safety === 'secure', bad = !inner && !safe && !!tab.safety;
  lead.classList.toggle('bad', bad);
  const pic = icon(!url ? 'search' : bad ? 'lockoff' : inner ? { history: 'history', bookmarks: 'bookmarks', downloads: 'download', extensions: 'puzzle', licenses: 'file' }[url.slice(9)] ?? 'settings' : extensionOf(url) ? 'puzzle' : safe ? 'lock' : /^https?:/.test(url) ? 'globe' : 'file');
  site.replaceChildren(pic);
  if (bad) {
    const s = document.createElement('span');
    s.textContent = t('addr.insecure');
    site.append(s);
  }
  lead.title = lead.ariaLabel = t(bad ? 'addr.insecure' : safe ? 'addr.secure' : 'addr.info');
  box.classList.toggle('inner', inner);
  marked(false);
  const whole = tab.url;
  if (!inner) call('bookmark.has', { url: whole }).then((yes) => { if (activeTab()?.url === whole) marked(yes); }, () => {});
}
function marked(yes) {
  if (star.set === yes) return;
  star.set = yes;
  star.classList.toggle('set', yes);
  star.replaceChildren(icon(yes ? 'staron' : 'star'));
  star.title = `${t(yes ? 'addr.starred' : 'addr.star')} (${t('key.ctrl')}+D)`;
  star.ariaLabel = t(yes ? 'addr.starred' : 'addr.star');
}
/** Zeigt, wohin die Eingabetaste führt: Suchmaschine, Website, Verlauf. */
let face = '';
function showFace() {
  const row = rows[at];
  const next = !typed || !row || row.icon === 'engine' ? `engine-${state.settings.search}` : row.icon;
  if (next === face) return;
  const first = !face;
  face = next;
  const pic = next.startsWith('engine-') ? engine(next.slice(7)) : icon(next);
  if (!first) pic.classList.add('swap');
  symbol.replaceChildren(pic);
}

// ---- Hinweise im Feld (Zoom, Pop-up, Frage)

export function chip(name, { icon: pic, text, action, ttl, main } = {}) {
  let el = [...chips.children].find((c) => c.name === name);
  if (el) clearTimeout(el.timer);
  if (!action) return el?.remove();
  if (!el) {
    el = document.createElement('button');
    el.className = 'chip';
    el.name = name;
    chips.append(el);
  }
  el.classList.toggle('bare', !pic);
  el.classList.toggle('main', !!main);
  const label = document.createElement('span');
  label.textContent = text;
  el.replaceChildren(...(pic ? [icon(pic)] : []), label);
  el.title = el.ariaLabel = name === 'zoom' ? `${text}, ${t('addr.zoom')}` : text;
  el.onclick = () => action(el);
  if (ttl) el.timer = setTimeout(() => el.remove(), ttl);
  return el;
}

// ---- Bearbeiten

function enter() {
  if (active) return;
  active = true;
  typed = '';
  rows = [];
  face = '';
  showFace();
  input.value = urlOf(activeTab());
  input.placeholder = t('addr.empty');
  box.classList.add('on');
}
function leave() {
  if (!active) return;
  active = false;
  hideList();
  box.classList.remove('on');
  if (document.activeElement === input) input.blur();
  input.value = urlOf(activeTab());
  dispatchEvent(new Event('address-left'));
}
export function focus() {
  input.focus();
  enter();
  input.select();
}
export const editing = () => active;

input.addEventListener('focus', () => { if (!active) { enter(); if (!press) input.select(); } });
// Klick markiert alles, Ziehen markiert nur das Gezogene.
let press = false, wasActive = false;
let holding = false; // Maustaste liegt auf einem Vorschlag
box.addEventListener('pointerdown', (e) => {
  if (e.target.closest('button') || e.button !== 0) return;
  wasActive = active;
  press = true;
  if (e.target !== input) { e.preventDefault(); focus(); }
});
addEventListener('pointerup', () => {
  if (press && !wasActive && active && input.selectionStart === input.selectionEnd) input.select();
  press = false;
});
input.addEventListener('blur', () => {
  if (document.hasFocus()) return leave();
  // Entweder ging die Tastatur an die Webseite (fertig) oder das ganze Fenster ist im Hintergrund (Text behalten).
  setTimeout(() => { if (state.focused && !document.hasFocus() && !holding) leave(); }, 80);
});

const isAddress = (text) => {
  const s = text.trim();
  if (/^(https?:\/\/|file:\/\/|pellucid:|about:blank|view-source:)/i.test(s)) return true;
  if (/\s/.test(s)) return false;
  const host = s.split(/[/?#]/)[0];
  if (host.includes('@')) return false;
  const [, name, port] = /^(.*?)(?::([^:]*))?$/.exec(host);
  if (port !== undefined && !/^\d+$/.test(port)) return false;
  return /^localhost$/i.test(name) || /^\d{1,3}(\.\d{1,3}){3}$/.test(name) || /^.*[^.]\.\p{L}{2,}$/u.test(name);
};
const bare = (url) => url.replace(/^https?:\/\/(www\.)?/, '').replace(/\/$/, '');

function build() {
  const text = typed.trim(), low = typed.trimStart().toLowerCase();
  if (!text) { rows = []; at = 0; return; }
  const address = isAddress(text);
  const own = address
    ? { kind: 'go', icon: 'globe', title: text, note: t('sug.go'), text }
    : { kind: 'go', icon: 'engine', title: text, note: t('sug.search', { engine: ENGINES[state.settings.search] ?? 'Google' }), text };
  const open = low.length < 2 ? [] : state.tabs
    .filter((x) => x.id !== state.active && !internal(x) && (hostOf(x.url).startsWith(low) || titleOf(x).toLowerCase().includes(low)))
    .slice(0, 2).map((x) => ({ kind: 'tab', icon: 'tab', title: titleOf(x), note: t('sug.tab'), url: x.url, tab: x.id }));
  const found = results
    .filter((r) => r.kind !== 'search' && matches(r, low))
    .map((r) => ({ kind: r.kind, icon: { history: 'history', bookmark: 'star' }[r.kind] ?? 'globe', title: r.title || bare(r.url), note: bare(r.url), url: r.url, fill: r.fill }));
  // Der eigene Text steht nicht doppelt da, wenn er genau ein Treffer ist.
  const same = found.find((r) => r.url && alike(r.url, text));
  // War genau diese Adresse schon offen, ist sie gemeint und keine längere.
  const best = grow && !(same && address) ? found.find((r) => r.fill && continues(typed, r.fill, r.url)) : null;
  const rest = found.filter((r) => r !== best && r !== same);
  const head = [...(best ? [best, own] : [same && address ? { ...same, text, fill: '', go: target(text, same.url) } : own]), ...open, ...(same && !address && same !== best ? [same] : []), ...rest];
  // Unten bleibt Platz für die Suchmaschine. So schiebt ihre spätere Antwort nie etwas beiseite.
  rows = [...head.slice(0, state.settings.search_suggest ? HEAD : ROWS), ...tail(low)].slice(0, ROWS);
  at = 0;
  moved = false;
}
const tail = (low) => web
  .filter((s) => s.for === low || s.title.toLowerCase().startsWith(low))
  .filter((s) => s.title.toLowerCase() !== low.trim())
  .map((s) => ({ kind: 'search', icon: 'search', title: s.title, text: s.title }));
/** Neue Suchvorschläge tauschen nur das Ende der Liste aus. Steht die Auswahl dort, bleibt alles, wie es ist. */
function arrive() {
  if (moved && rows[at]?.kind === 'search') return;
  rows = [...rows.filter((r) => r.kind !== 'search'), ...tail(typed.trimStart().toLowerCase())].slice(0, ROWS);
  show();
}
const matches = (r, low) => r.for === low || `${r.title} ${r.url} ${r.fill}`.toLowerCase().includes(low);

/** Hängt den Rest des besten Treffers markiert an, ohne auf die App zu warten. */
function complete() {
  const fill = rows[0]?.fill;
  if (!grow || !fill || input.selectionEnd !== input.value.length) return;
  const lead = typed.length - typed.trimStart().length;
  const text = typed + fill.slice(typed.length - lead);
  if (input.value !== text) input.value = text;
  input.setSelectionRange(typed.length, text.length);
  likely(rows[0].url);
}
/** Dieser Vorschlag steht schon fertig im Feld. Bleibt er kurz stehen, baut die App die Verbindung zu ihm auf. */
let steady = 0;
function likely(url) {
  clearTimeout(steady);
  if (state.settings.preload === false || typed.trim().length < 2) return;
  steady = setTimeout(() => { if (active && rows[0]?.url === url) call('preload.address', { url }).catch(() => {}); }, 90);
}
function show() {
  if (!active || !rows.length) return hideList();
  clearTimeout(late);
  input.ariaExpanded = 'true';
  open('suggest', {
    at: box, w: box.offsetWidth, h: 380, focus: false,
    onPick: (d) => {
      holding = !!d.hold;
      if (d.remove) call('app.focus', { to: 'bar' }).then(() => remove(d.index));
      else if (!d.hold) choose(d.index, d.newTab);
    },
    onClose: () => { input.ariaExpanded = 'false'; if (holding) { holding = false; setTimeout(() => { if (!document.hasFocus()) leave(); }, 80); } },
    data: { typed: typed.trim(), at, engine: state.settings.search, rows: rows.map(({ kind, icon, title, note }) => ({ kind, icon, title, note })) },
  });
}
function hideList() {
  ask++;
  clearTimeout(late);
  clearTimeout(soon);
  if (showing('suggest')) close();
}
function query() {
  const my = ++ask, text = typed.trimStart();
  build();
  complete();
  showFace();
  clearTimeout(late);
  if (!rows.length) return hideList();
  // Meist ist die Antwort schneller als das nächste Bild. Sonst erscheint sofort, was schon da ist.
  late = setTimeout(show, 25);
  call('suggest.query', { text }).then((found) => {
    if (my !== ask || !active) return;
    results = (found ?? []).map((r) => ({ ...r, for: text.toLowerCase() }));
    if (moved) return;
    build();
    complete();
    showFace();
    show();
  }, () => {});
  clearTimeout(soon);
  if (!state.settings.search_suggest) return;
  soon = setTimeout(() => call('suggest.search', { text }).then((found) => {
    if (my !== ask || !active) return;
    web = (found ?? []).map((r) => ({ ...r, for: text.toLowerCase() }));
    arrive();
  }, () => {}), 120);
}
input.addEventListener('input', (e) => {
  typed = input.value;
  if (e.isComposing) return;
  // Eine eingefügte Adresse ist fertig, da gehört nichts dahinter.
  grow = !/^delete|^insertFrom(Paste|Drop)/.test(e.inputType);
  query();
});
input.addEventListener('compositionend', () => { typed = input.value; grow = false; query(); });

function step(by) {
  if (!rows.length) { if (typed) query(); return; }
  at = (at + by + rows.length) % rows.length;
  moved = true;
  const row = rows[at];
  input.value = row.text ?? (row.url ? bare(row.url) : row.title);
  input.setSelectionRange(input.value.length, input.value.length);
  post({ at });
  showFace();
  $('say').textContent = [row.title, row.note].filter(Boolean).join(', ');
}
function choose(index, newTab = false) {
  const row = rows[index];
  const text = row ? row.go || row.url || row.text || row.title : input.value;
  if (!text.trim()) return;
  if (row?.kind === 'tab' && !newTab) { leave(); return select(row.tab); }
  const tab = activeTab();
  leave();
  if (newTab) return call('tab.new', { url: text });
  if (tab && !internal(tab)) {
    shown.textContent = hostOf(isAddress(text) && !/^\w+:/.test(text) ? `https://${text}` : text) || text;
    // Das Schloss gehört noch zur alten Seite.
    lead.classList.remove('bad');
    site.replaceChildren(icon('globe'));
    lead.title = lead.ariaLabel = t('addr.info');
    drawn = '';
  }
  call('nav.go', { text });
}
async function remove(index) {
  const row = rows[index];
  if (row?.kind !== 'history') return;
  rows.splice(index, 1);
  results = results.filter((r) => r.url !== row.url);
  at = Math.min(at, rows.length - 1);
  if (moved) step(0);
  show();
  try {
    await call('history.delete', { url: row.url });
  } catch { /* Der Eintrag taucht dann beim nächsten Tippen wieder auf. */ }
}

input.addEventListener('keydown', (e) => {
  if (e.isComposing) return;
  if (e.key === 'ArrowDown') step(1);
  else if (e.key === 'ArrowUp') step(-1);
  else if (e.key === 'Enter') choose(rows.length ? at : -1, e.altKey);
  else if (e.key === 'Delete' && moved && rows[at]?.kind === 'history') remove(at);
  else if (e.key === 'Escape') {
    if (showing('suggest') || (rows.length && moved)) {
      // Erste Stufe: Liste weg, eigener Text bleibt.
      input.value = typed;
      rows = [];
      moved = false;
      hideList();
      showFace();
    } else {
      const start = internal(activeTab());
      leave();
      if (!start) call('app.focus', { to: 'page' });
    }
  } else return;
  e.preventDefault();
});

// ---- Lesezeichen

export async function bookmark() {
  const tab = activeTab();
  if (internal(tab)) return;
  const { url } = tab;
  const known = star.set;
  marked(true);
  let entry = { url, title: titleOf(tab), folder: '' };
  let all = [];
  try {
    if (!known) await call('bookmark.set', { url, title: entry.title, on: true });
    all = await call('bookmark.list');
    entry = all.find((b) => b.url === url) ?? entry;
  } catch { return marked(known); }
  dispatchEvent(new Event('bookmarks-change'));
  toggle('bookmark', {
    at: star, align: 'end', w: 320, h: 520,
    data: { ...entry, folders: [...new Set(all.map((b) => b.folder).filter(Boolean))], known },
  });
}
// Die Fläche speichert selbst und meldet es nur.
on('overlay.pick', (d) => {
  if (d?.from !== 'bookmark') return;
  if (activeTab()?.url === d.url) marked(d.on);
  dispatchEvent(new Event('bookmarks-change'));
});
export function refreshStar() { drawn = ''; draw(); }

export function start() {
  input.ariaLabel = t('addr.label');
  star.onclick = bookmark;
  showFace();
}
on('focus.address', () => { dispatchEvent(new Event('address-wanted')); focus(); });
// Verlauf, Einstellungen und Ähnliches: Die Tasten gehören der Seite.
on('focus.page', () => input.blur());
