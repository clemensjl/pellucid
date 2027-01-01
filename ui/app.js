// Zustand, Start und Zusammenbau. Alles, was nicht für das erste Bild nötig ist, lädt danach.
import { call, on } from './ipc.js';
import { t, percent as share, setLanguage } from './i18n.js';
import './bar/words.js';
import './bar/groups-words.js';
import { state, activeTab, internal, extensionOf } from './bar/state.js';
import { icon, hostOf } from './bar/icons.js';
import * as float from './bar/float.js';
import * as tabs from './bar/tabs.js';
import * as sidebar from './bar/sidebar.js';
import * as groups from './bar/groups.js';
import * as split from './bar/split.js';
import * as address from './bar/address.js';

const $ = (id) => document.getElementById(id);
const root = document.documentElement, body = document.body;
const main = $('main'), aside = $('assistant');
const ctx = { state, call, on, t, go: (url) => call('nav.go', { text: url }), newTab: (url) => call('tab.new', { url }) };

/** Module anderer Pakete dürfen fehlen. */
const load = (path) => import(path).catch((e) => { console.warn(`${path} fehlt:`, e.message); return null; });
const quiet = () => {};

// ---- Aussehen

function theme() {
  const s = state.private ? 'dark' : state.settings.theme;
  root.toggleAttribute('data-opaque', !!state.settings.opaque);
  root.toggleAttribute('data-still', !!state.settings.reduce_motion);
  root.dataset.theme = s === 'light' || s === 'dark' ? s : state.win.dark ? 'dark' : 'light';
  tint();
}
let tinted = '';
/** Farbe der Seite, auf lesbare Helligkeit begrenzt. Zwei Ebenen blenden sich ab, damit nichts neu berechnet wird. */
function tint() {
  const color = !state.private && state.settings.tint !== false && /^#[0-9a-f]{6}$/i.test(activeTab()?.color ?? '') ? activeTab().color : '';
  const key = `${color}${root.dataset.theme}`;
  if (key === tinted) return;
  tinted = key;
  const tone = root.dataset.theme === 'dark' ? 'clamp(.34, l, .62) min(c, .13)' : 'clamp(.58, l, .86) min(c, .15)';
  const site = color ? `oklch(from ${color} ${tone} h)` : '';
  if (site) { root.style.setProperty('--site', site); root.style.setProperty('--site-amount', 'calc(var(--tint-amount) * 100%)'); }
  else { root.style.removeProperty('--site'); root.style.removeProperty('--site-amount'); }
  for (const old of $('tint').children) {
    old.classList.remove('on');
    setTimeout(() => old.remove(), 300);
  }
  if (!site) return;
  const layer = document.createElement('i');
  layer.style.background = site;
  $('tint').append(layer);
  if (body.classList.contains('still')) layer.className = 'on';
  else requestAnimationFrame(() => requestAnimationFrame(() => { layer.className = 'on'; }));
}

// ---- Aufteilung

let sent = '';
let guiding = false; // Setup steht an oder läuft; eine Zahl ist die Höhe seiner Leiste, während eine Website davor steht
let peek = false; // im Vollbild kurz eingeblendete Leisten
export function layout() {
  const { fullscreen, page_fullscreen: page, maximized } = state.win;
  const full = fullscreen || page;
  body.classList.toggle('full', full);
  body.classList.toggle('peek', full && peek && !page);
  body.classList.toggle('max', maximized);
  body.classList.toggle('marked', !!state.settings.bookmark_bar);
  $('marks').hidden = !state.settings.bookmark_bar;
  // Das Setup braucht das ganze Fenster, auch wenn schon eine Website offen ist (erster Start über einen Link).
  const top = guiding === true ? innerHeight : guiding ? guiding : full && !peek ? 0 : state.settings.bookmark_bar ? 122 : 90;
  // In einem schmalen Fenster liegt die KI-Spalte über der Seite, statt sie zusammenzudrücken.
  const wide = full && !peek || aside.hidden ? 0 : aside.offsetWidth, above = aside.classList.contains('as-over');
  const right = above ? 0 : wide, over = above ? wide : 0;
  const left = sidebar.width(!!state.settings.tab_sidebar && !full && !guiding);
  // Hier zeigt Windows seine Andock-Vorschau. Oben bleibt der Griff zum Vergrößern frei.
  const grip = maximized ? 0 : 4;
  const max = full ? null : { right: 44, top: grip, w: 44, h: 40 - grip };
  const key = `${state.settings.ui_zoom}|${top}|${left}|${right}|${over}|${full}|${maximized}`;
  if (key === sent) return;
  sent = key;
  call('layout.set', { top, left, right, over, max });
  split.layout();
}

// ---- Knöpfe

const tip = (el, text, key) => { el.ariaLabel = text; el.title = key ? `${text} (${key})` : text; };
function names() {
  caps();
  const ctrl = t('key.ctrl');
  $('bar').ariaLabel = t('nav.label');
  $('skip').textContent = t('nav.content');
  $('assistant').ariaLabel = t('bar.assistant');
  tip($('back'), t('nav.back'), 'Alt+←');
  tip($('forward'), t('nav.forward'), 'Alt+→');
  if (state.private) $('private').title = t('bar.private_note');
  tip($('downloads'), t('bar.downloads'), `${ctrl}+J`);
  tip($('menu'), update?.label() ?? t('bar.menu'));
  tip($('ai'), t('bar.assistant'), `${ctrl}+E`);
}
function caps() {
  const { maximized } = state.win;
  $('caps').ariaLabel = t('win.label');
  tip($('win-min'), t('win.min'));
  tip($('win-max'), t(maximized ? 'win.restore' : 'win.max'));
  tip($('win-close'), t('win.close'));
  $('win-max').replaceChildren(icon(maximized ? 'winrestore' : 'winmax'));
}
let shape = '';
function nav() {
  const tab = activeTab();
  if (!tab) return;
  const inner = internal(tab);
  $('back').ariaDisabled = !tab.back;
  $('forward').ariaDisabled = !tab.forward;
  $('reload').ariaDisabled = inner;
  const next = tab.loading && !inner ? 'stop' : 'reload';
  if (next !== shape) {
    shape = next;
    $('reload').replaceChildren(icon(next));
    tip($('reload'), t(`nav.${next}`), next === 'reload' ? `${t('key.ctrl')}+R` : 'Esc');
  }
  shield(tab);
}
function shield(tab) {
  const n = internal(tab) ? 0 : tab.blocked;
  $('count').hidden = !n;
  $('count').textContent = n > 99 ? '99+' : n;
  $('shield').classList.toggle('off', state.settings.shield === false);
  tip($('shield'), n ? t('bar.shield_n', { n }) : t('bar.shield'));
}

function shieldPanel(at, align) {
  const tab = activeTab(), ext = extensionOf(tab.url);
  if (address.editing() && at !== $('shield')) return;
  float.toggle('shield', {
    at, align, w: 304, h: 560,
    data: { id: tab.id, url: tab.url, safety: tab.safety, inner: internal(tab) || !!ext, host: hostOf(tab.url), blocked: tab.blocked, total: state.blocked_total, all: state.settings.shield !== false, brand: ext?.name ?? state.brand },
    onPick: (d) => d.settings && ctx.newTab('pellucid:settings'),
  });
}
function openDownloads() {
  clearDownloadNotice();
  float.toggle('downloads', { at: $('downloads'), align: 'end', w: 348, h: 440, onPick: (d) => d.all && ctx.newTab('pellucid:downloads') });
}
function menu(focusFirst) {
  // Bleibt sichtbar und sagt, warum es hier nicht geht.
  const off = internal(activeTab()) && t('menu.off');
  const ctrl = t('key.ctrl');
  const page = (name) => () => ctx.newTab(`pellucid:${name}`);
  const acts = {
    new: () => call('tab.new'), private: () => call('app.private').catch(quiet), open: () => call('app.open_file'), reopen: () => call('tab.reopen'),
    // Erst muss das Menü ganz zu sein.
    group: () => setTimeout(() => groups.create([state.active]), 30), split: () => setTimeout(split.shortcut, 30),
    performance: page('performance'), support: page('support'),
    quick: () => setTimeout(() => call('palette.open'), 30), history: page('history'), bookmarks: page('bookmarks'), downloads: page('downloads'), extensions: page('extensions'), settings: page('settings'),
    marks: () => call('settings.set', { key: 'bookmark_bar', value: !state.settings.bookmark_bar }).catch(quiet),
    full: () => call('win.fullscreen'), find, aside: () => setTimeout(() => groups.shelfList($('menu'), 'end'), 30), print: () => call('page.print').catch(quiet),
    save: () => call('page.save_as').catch(quiet), devtools: () => call('page.devtools'), tasks: () => call('page.tasks'), update: () => update.pick(ctx), quit: () => call('app.quit'),
  };
  return {
    at: $('menu'), align: 'end', w: 332, h: 700, onPick: ({ id, percent }) => (percent ? zoomed(percent) : id.startsWith('closed:') ? call('tab.reopen', { closed: Number(id.slice(7)) }) : acts[id]?.()),
    data: { focusFirst, items: [
      ...(update?.items() ?? []),
      { id: 'new', label: t('menu.new'), icon: 'plus', hint: `${ctrl}+T` },
      { id: 'private', label: t('menu.private'), icon: 'private', hint: `${ctrl}+${t('key.shift')}+N` },
      { id: 'open', label: t('menu.open'), icon: 'open', hint: `${ctrl}+O` },
      { id: 'reopen', label: t('menu.reopen'), icon: 'undo', off: !state.closed, hint: `${ctrl}+${t('key.shift')}+T` },
      { id: 'closed', label: t('menu.closed'), icon: 'clock', sub: 'closed', off: !state.closed },
      { id: 'group', label: t('menu.group'), icon: 'group', off: activeTab()?.pinned },
      { id: 'split', label: t('menu.split'), icon: 'split', hint: `${ctrl}+${t('key.shift')}+D` },
      ...(state.aside.length ? [{ id: 'aside', label: t('group.shelf'), icon: 'shelf' }] : []),
      { sep: true },
      { id: 'quick', label: t('menu.quick'), icon: 'search', hint: `${ctrl}+K` },
      { id: 'history', label: t('menu.history'), icon: 'history', hint: `${ctrl}+H` },
      { id: 'bookmarks', label: t('menu.bookmarks'), icon: 'bookmarks' },
      { id: 'downloads', label: t('menu.downloads'), icon: 'download', hint: `${ctrl}+J` },
      ...(state.private ? [] : [{ id: 'extensions', label: t('menu.extensions'), icon: 'puzzle' }]),
      { sep: true },
      { row: 'zoom', off,  percent: zooms.get(state.active) ?? 100 },
      { id: 'find', label: t('menu.find'), icon: 'search', hint: `${ctrl}+F`, off },
      { id: 'print', label: t('menu.print'), icon: 'print', hint: `${ctrl}+P`, off },
      { id: 'tools', label: t('menu.tools'), icon: 'tools', sub: [
        { id: 'marks', label: t('menu.marks'), icon: 'marks', check: !!state.settings.bookmark_bar },
        { id: 'save', label: t('menu.save'), icon: 'download', off },
        { id: 'devtools', label: t('menu.devtools'), icon: 'code', hint: 'F12', off },
        { id: 'tasks', label: t('menu.tasks'), icon: 'tasks' },
      ] },
      { sep: true },
      { id: 'performance', label: t('tab.performance'), icon: 'tasks', hint: t('key.shift') + '+Esc' },
      { id: 'settings', label: t('menu.settings'), icon: 'settings' },
      { id: 'support', label: t('tab.support'), icon: 'help' },
      { id: 'quit', label: state.private ? t('menu.quit_private') : t('menu.quit', { brand: state.brand }), icon: 'quit' },
    ] },
  };
}
let update = null; // Hinweis auf ein Update, lädt nach dem ersten Bild
const openMenu = (focusFirst) => float.toggle('menu', menu(focusFirst));
on('overlay.ready', () => setTimeout(() => requestIdleCallback(() => float.warm('menu', menu(false)), { timeout: 2000 }), 400));
let findModule = null;
async function find() {
  if (internal(activeTab())) return;
  findModule ??= await import('./bar/find.js');
  findModule.open();
}
function wire() {
  for (const [id, pic] of [['back', 'back'], ['forward', 'forward'], ['shield', 'shield'], ['downloads', 'download'], ['ai', 'assistant'], ['menu', 'menu']]) $(id).prepend(icon(pic));
  const act = (id, f) => { $(id).onclick = (e) => { if ($(id).ariaDisabled !== 'true') f(e); }; };
  act('skip', () => {
    if (!internal(activeTab())) return call('app.focus', { to: 'page' });
    const h = split.seat(state.active).querySelector('h1');
    if (h) h.tabIndex = -1;
    (h ?? main).focus();
  });
  act('back', () => call('nav.back'));
  act('forward', () => call('nav.forward'));
  act('reload', (e) => call(shape === 'stop' ? 'nav.stop' : e.shiftKey ? 'nav.hard' : 'nav.reload'));
  act('shield', () => shieldPanel($('shield'), 'end'));
  act('lead', () => shieldPanel($('lead'), 'start'));
  act('downloads', openDownloads);
  act('menu', (e) => openMenu(e.detail === 0));
  act('ai', () => assistant?.toggle());
  $('win-min').append(icon('winmin'));
  $('win-close').append(icon('winclose'));
  for (const what of ['min', 'max', 'close']) $(`win-${what}`).onclick = () => call(`win.${what}`);
  $('corner').onpointerdown = (e) => { if (e.button === 0) call('win.resize_top', { corner: true }); };
  $('private').hidden = !state.private;
  if (state.private) $('private').append(icon('private'), Object.assign(document.createElement('span'), { textContent: t('bar.private') }));
  names();
}
// Eine Datei auf die Leiste oder in den leeren Tab ziehen. Den Pfad liest nur Pellucid, diese Seite erfährt ihn nie.
addEventListener('dragover', (e) => { if (e.dataTransfer?.types.includes('Files')) { e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; } });
addEventListener('drop', (e) => { if (e.dataTransfer?.files.length) { e.preventDefault(); window.chrome.webview.postMessageWithAdditionalObjects({ cmd: 'app.dropped' }, e.dataTransfer.files); } });
addEventListener('contextmenu', (e) => {
  if (e.target.closest('input, textarea')) return;
  e.preventDefault();
  // Die freie Leiste ist die Titelleiste. Meist meldet WebView2 den Klick dort schon selbst, dann kommt hier nichts an.
  if (e.target.id === 'tabs' || e.target.id === 'caps' || e.target.closest('.cap')) call('win.menu');
});
addEventListener('keydown', (e) => {
  const zoom = { '+': 1, '-': -1, 0: 0 }[e.key];
  if (e.ctrlKey && !e.altKey && zoom !== undefined && !internal(activeTab())) { e.preventDefault(); doZoom(zoom); }
  else if (e.ctrlKey && e.key === 'p') { e.preventDefault(); if (!internal(activeTab())) call('page.print').catch(quiet); }
  else if (e.key === 'Escape' && !e.defaultPrevented && state.win.fullscreen) call('win.fullscreen');
});

// ---- Zoom, Pop-ups, Berechtigungen, Downloads

const zooms = new Map();
const zoomed = (percent) => zooms.set(state.active, percent) && address.chip('zoom', { text: share(percent), ttl: 1800, action: () => doZoom(0) });
const doZoom = (delta) => call('page.zoom', { delta }).then((r) => r && zoomed(r.percent), quiet);
on('zoom', (d) => { zooms.set(d.tab, d.percent); if (d.tab === state.active) zoomed(d.percent); });

const popups = new Map();  // Tab → blockierte Adressen
const dialogs = new Map(); // Tab → Website, deren Frage noch offen ist
const asks = [];           // offene Berechtigungsfragen
function notices() {
  const tab = activeTab();
  if (!tab) return;
  extensions();
  const urls = popups.get(tab.id);
  address.chip('popup', urls && {
    icon: 'popup', text: t('addr.popup'),
    action: (el) => float.toggle('popup', { at: el, align: 'end', w: 340, h: 320, data: { host: hostOf(tab.url), urls }, onPick: (d) => ctx.newTab(d.url) }),
  });
  address.chip('failed', tab.failed && { icon: 'warn', text: t('addr.failed'), action: () => { delete tab.failed; notices(); call('nav.reload'); } });
  // Stehen zwei Seiten da, wartet vielleicht die andere. Dann steht dabei, wer fragt.
  const asking = [tab.id, ...split.visible()].find((id) => dialogs.has(id)), other = asking !== tab.id && hostOf(byId(asking)?.url ?? '');
  address.chip('dialog', asking && { icon: 'bell', text: other ? t('addr.dialog_other', { host: other }) : t('addr.dialog'), action: () => call('page.dialog_show', { id: asking }) });
  const ask = asks.find((a) => (a.tab ?? tab.id) === tab.id);
  address.chip('ask', ask && { icon: 'bell', text: t('addr.ask'), action: (el) => showAsk(ask, el, true) });
}
function showAsk(ask, at, focus) {
  asks.forEach((a) => { a.shown = a === ask; });
  const answer = (allow, remember) => {
    asks.splice(asks.indexOf(ask), 1);
    call('permission.answer', { request: ask.request, allow, remember }).catch(quiet);
    notices();
    nextAsk();
  };
  float.open('permission', { at, w: 340, h: 300, focus, data: { host: ask.host, what: ask.what, focus }, onPick: (d) => answer(d.allow, d.remember) });
}
/** Die Frage geht von selbst auf, nimmt aber nie die Tastatur: Sonst bestätigt man sie blind beim Tippen. */
function nextAsk() {
  const ask = asks.find((a) => (a.tab ?? state.active) === state.active);
  if (ask && !address.editing() && !state.win.page_fullscreen) showAsk(ask, $('lead'), false);
}
// Eine Seite wartet auf eine Antwort. Ihre Frage liegt über ihr, bis man woanders hinklickt.
on('dialog', (d) => { if (d.who == null) dialogs.delete(d.tab); else dialogs.set(d.tab, d.who); notices(); });
on('permission', (d) => { asks.push({ tab: state.active, ...d }); notices(); nextAsk(); });
// Die Frage hat sich erledigt: Seite verlassen oder zu lange keine Antwort.
on('permission.done', (d) => {
  const i = asks.findIndex((a) => a.request === d.request);
  if (i < 0) return;
  const [gone] = asks.splice(i, 1);
  if (gone.shown && float.showing('permission')) float.close();
  notices(); nextAsk();
});
on('popup.blocked', (d) => {
  const list = popups.get(d.tab) ?? [];
  if (/^https?:/i.test(d.url) && !list.includes(d.url)) list.push(d.url);
  popups.set(d.tab, list.slice(-5));
  notices();
});
on('mini', async (d) => { (await load('./mini/stay.js'))?.show(d, ctx); });
on('mini.none', () => address.chip('mini', { icon: 'mini', text: t('mini.none'), ttl: 2600, action: quiet }));
on('page.failed', (d) => { const tab = state.tabs.find((x) => x.id === d.tab); if (tab) { tab.failed = true; notices(); } });

const loads = new Map();
let noticeTimer;
function clearDownloadNotice() {
  clearTimeout(noticeTimer);
  const b = $('downloads');
  b.querySelector('.dl-notice')?.remove();
  delete b.dataset.notice;
  tip(b, t('bar.downloads'), `${t('key.ctrl')}+J`);
}
function downloadNotice(d) {
  const b = $('downloads');
  const done = d.state === 'done', failed = d.state === 'failed';
  const text = t(done ? 'dl.done' : failed ? 'dl.error' : 'dl.start', { name: d.name });
  clearDownloadNotice();
  $('say').textContent = text;
  b.title = text;
  b.dataset.notice = d.state;
  const badge = document.createElement('span');
  badge.className = 'dl-notice';
  badge.ariaHidden = 'true';
  badge.append(icon(done ? 'check' : failed ? 'warn' : 'download'));
  b.append(badge);
  noticeTimer = setTimeout(clearDownloadNotice, done || failed ? 2800 : 1100);
}
on('download', (d) => {
  const previous = loads.get(d.id)?.state;
  // Nur aktive Übertragungen brauchen Größen. Späte WebView2-Ereignisse nicht doppelt melden.
  loads.set(d.id, d.state === 'running' ? d : { state: d.state });
  if (loads.size > 200) {
    for (const [id, item] of loads) {
      if (loads.size <= 200) break;
      if (item.state === 'done' || item.state === 'failed') loads.delete(id);
    }
  }
  if (float.showing('downloads')) float.post({ download: d });
  const b = $('downloads');
  if (previous !== d.state && ['running', 'done', 'failed'].includes(d.state)) downloadNotice(d);
  const running = [...loads.values()].filter((x) => x.state === 'running');
  let ring = b.querySelector('.ring');
  if (!running.length) return ring?.remove();
  if (!ring) {
    b.insertAdjacentHTML('beforeend', '<svg class="ring" viewBox="0 0 32 32" aria-hidden="true"><circle cx="16" cy="16" r="14"/></svg>');
    ring = b.lastElementChild;
  }
  const total = running.every((x) => x.total > 0) ? running.reduce((s, x) => s + x.total, 0) : 0;
  const got = running.reduce((s, x) => s + x.received, 0);
  ring.firstChild.style.strokeDashoffset = 88 * (1 - (total ? Math.min(1, got / total) : .25));
});

// ---- Interne Seiten, Assistent, Lesezeichenleiste

const pages = new Map(); // Tab → {url, clean}
let ready = false;
const faceOf = (tab) => (tab.error ? `${tab.error.kind} ${tab.error.code} ${tab.error.post} ${tab.url}` : tab.url);
/** Ist das Netz wieder da, laden gescheiterte Seiten von selbst, aber nie ein Formular. Ein WLAN steht oft kurz vor seinem Internet, darum mit etwas Geduld und einmal. */
let back = 0;
addEventListener('online', () => {
  clearTimeout(back);
  back = setTimeout(() => state.tabs.filter((x) => !x.loading && !x.error?.post && ['offline', 'dns', 'timeout', 'refused', 'reset'].includes(x.error?.kind)).forEach((x) => call('nav.reload', { id: x.id, auto: true }).catch(quiet)), 2500);
});
/** Interne Seiten zeichnet die Oberfläche selbst, jede auf dem Platz ihres Tabs. */
function drawPage() {
  if (!ready) return;
  const seen = split.visible().map(byId).filter((x) => x && (internal(x) || x.error));
  for (const [id, p] of pages) {
    if (seen.some((x) => x.id === id && faceOf(x) === p.url)) continue;
    pages.delete(id);
    if (p.url.startsWith('pellucid:bookmarks')) { marks(); address.refreshStar(); }
    p.clean?.();
    split.seat(id).replaceChildren();
  }
  for (const tab of seen) if (!pages.has(tab.id)) fill(tab);
}
async function fill(tab) {
  const page = { url: faceOf(tab), clean: null };
  pages.set(tab.id, page);
  const mod = await load('./pages/index.js');
  if (pages.get(tab.id) !== page) return;
  const seat = split.seat(tab.id);
  if (mod) page.clean = mod.show(seat, tab.error ? 'pellucid:failed' : tab.url, tab.error ? { ...ctx, tab } : ctx);
  else {
    const box = document.createElement('div');
    box.className = 'plain';
    const h = document.createElement('h1');
    h.textContent = tab.url === 'pellucid:start' ? state.brand : tabs.titleOf(tab);
    box.append(h);
    seat.append(box);
  }
}
let assistant = null;
async function variant() {
  const ai = state.settings.variant === 'ai';
  $('ai').hidden = !ai;
  if (!ai) { assistant?.close(); aside.hidden = true; return; }
  if (assistant || !ready) return;
  const mod = await load('./assistant/assistant.js');
  if (!mod || assistant) return;
  assistant = mod.mount(aside, ctx);
}
new ResizeObserver(() => { layout(); $('ai').ariaPressed = !aside.hidden && aside.offsetWidth > 0; }).observe(aside);
let extensionModule = null;
/** Ohne Erweiterung und abseits der Stores wird davon nichts geladen. */
async function extensions() {
  if (!ready || state.private || (!extensionModule && !state.extensions.list.length && !state.extensions.news && !/^https:\/\/(chromewebstore\.google|microsoftedge\.microsoft)\.com\//.test(activeTab()?.url))) return;
  extensionModule ??= await load('./bar/extensions.js');
  extensionModule?.draw(ctx);
}
on('ext.add', async (d) => { extensionModule ??= await load('./bar/extensions.js'); extensionModule?.ask(ctx, d.url); });
on('ext', (d) => { state.extensions = d; extensions(); });
let marksModule = null;
async function marks() {
  if (!state.settings.bookmark_bar || !ready) return;
  marksModule ??= await import('./bar/marks.js');
  marksModule.refresh();
}
addEventListener('bookmarks-change', marks);
// Ein privates Fenster hat eines gesetzt oder gelöscht.
on('bookmarks', () => { marks(); address.refreshStar(); });

// ---- Ereignisse der App

let shownTab = 0;
function draw() {
  tabs.draw();
  sidebar.draw();
  if (shownTab !== state.active) { shownTab = state.active; findModule?.close(); address.chip('zoom'); }
  address.draw();
  nav();
  tint();
  notices();
  split.draw();
  drawPage();
}
const byId = (id) => state.tabs.find((x) => x.id === id);
/** Wo keine Website ist, gibt es auch keine sichere Verbindung zu ihr. */
const honest = (tab) => { if (tab.error) { tab.secure = false; tab.safety = ''; } return tab; };
on('tabs', (d) => {
  d.tabs.forEach(honest);
  const old = new Map(state.tabs.map((x) => [x.id, x]));
  state.tabs = d.tabs.map((x) => (old.get(x.id)?.failed && x.loading === false ? { ...x, failed: true } : x));
  Object.assign(state, { active: d.active, groups: d.groups, aside: d.aside, split: d.split, closed: d.closed });
  for (const id of popups.keys()) if (!byId(id)) popups.delete(id);
  draw();
});
on('tab', (d) => {
  const i = state.tabs.findIndex((x) => x.id === d.id);
  if (i < 0) return;
  const old = state.tabs[i];
  if (hostOf(old.url) !== hostOf(d.url)) {
    popups.delete(d.id);
    zooms.delete(d.id);
    for (let n = asks.length; n--;) if (asks[n].tab === d.id) asks.splice(n, 1);
  }
  if (old.failed && !d.loading) d.failed = true;
  honest(d);
  state.tabs[i] = d;
  tabs.drawOne(d);
  sidebar.update(d);
  if (d.id === state.active) { address.draw(); nav(); tint(); notices(); }
  drawPage();
});
addEventListener('tab-change', draw);
on('blocked', (d) => {
  state.blocked_total = d.total;
  const tab = byId(d.tab);
  if (!tab) return;
  tab.blocked = d.count;
  if (d.tab === state.active) shield(tab);
  if (float.showing('shield')) float.post({ blocked: tab.id === state.active ? d.count : undefined, total: d.total });
});
on('win', (d) => {
  const was = state.win;
  state.win = d;
  still();
  theme();
  layout();
  tabs.layout();
  if (was.maximized !== d.maximized) caps();
  if ((d.fullscreen && !was.fullscreen) || (d.page_fullscreen && !was.page_fullscreen)) {
    peek = false;
    layout();
    setTimeout(() => state.win.fullscreen || state.win.page_fullscreen ? float.open('hint', { at: { x: innerWidth / 2 - 130, y: 28 }, w: 260, h: 60, focus: false, data: { text: t(d.page_fullscreen ? 'full.esc' : 'full.f11') } }) : 0, 250);
  }
});
// Über dem Maximieren-Knopf liegt ein Fenster von Windows, die Maus kommt hier nicht an.
on('win.max_button', ({ over, down }) => { $('win-max').classList.toggle('over', over); $('win-max').classList.toggle('down', down); });
on('focus', (yes) => { state.focused = yes; body.classList.toggle('blur', !yes); });
on('settings', (d) => {
  const before = state.settings;
  state.settings = d;
  if (before.language !== d.language) location.reload();
  theme();
  layout();
  nav();
  variant();
  if (before.bookmark_bar !== d.bookmark_bar) marks();
  if (ready) reader();
});
on('theme', theme);
// Aus der Schnellsuche: Die Einstellungen springen zu dieser Zeile, sobald sie gezeichnet sind.
on('settings.row', (d) => { state.row = d.title; });
on('shortcut', (name) => ({
  find, beside: split.shortcut, group: () => groups.create([state.active]), bookmark: address.bookmark, downloads: openDownloads, assistant: () => { if (state.settings.variant !== 'ai' || !assistant) return; call('app.focus', { to: 'bar' }); assistant.toggle(); },
  performance: () => ctx.newTab('pellucid:performance'), support: () => ctx.newTab('pellucid:support'),
  history: () => ctx.newTab('pellucid:history'), settings: () => ctx.newTab('pellucid:settings'),
})[name]?.());
addEventListener('address-wanted', () => { findModule?.yieldAddress(); if (state.win.fullscreen) { peek = true; layout(); } });
addEventListener('ask-wanted', () => { if (state.win.fullscreen && !peek) { peek = true; layout(); } });
addEventListener('address-left', () => { if (peek) { peek = false; layout(); } nextAsk(); });

let calm = 0;
/** Beim Ändern der Fenstergröße folgt alles sofort, ohne Übergänge. */
function still() {
  body.classList.add('still');
  clearTimeout(calm);
  calm = setTimeout(() => body.classList.remove('still'), 120);
}
addEventListener('resize', () => {
  still(); layout(); tabs.layout(); split.layout(); drawPage();
  // Beim Vergrößern kann das gerade bediente Feld unter den Fensterrand geraten.
  const field = document.activeElement;
  if (field && field !== main && main.contains(field)) {
    field.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: 'instant' });
  }
});

// ---- Lesemodus: Ist er aus, wird nichts davon geladen.

let readerModule = null;
async function reader() {
  if (state.settings.reader) readerModule ??= await load('./bar/reader.js');
  readerModule?.draw();
}

// ---- Start

const boot = await call('app.boot');
Object.assign(state, boot);
setLanguage(state.settings.language, state.language);
document.title = state.brand;
root.toggleAttribute('data-private', state.private);
theme();
wire();
tabs.start();
address.start();
// Platz freihalten, damit nichts springt, wenn die Symbole kommen.
if (state.extensions.list.length) $('exts').style.minWidth = `${36 * Math.min(9, 1 + state.extensions.list.filter((e) => !state.extensions.later && e.pinned && e.on && e.action).length) - 2}px`;
guiding = !state.settings.setup_done;
sidebar.init(layout);
layout();
draw();
variant();
requestAnimationFrame(() => requestAnimationFrame(async () => {
  call('app.painted');
  body.classList.remove('still');
  ready = true;
  drawPage();
  marks();
  extensions();
  reader();
  if (!state.settings.setup_done) {
    const mod = await load('./setup/setup.js');
    if (mod) {
      $('setup').hidden = false;
      call('app.focus', { to: 'bar' });
      await mod.run($('setup'), { ...ctx, cover: (height) => { guiding = height || true; layout(); } });
      $('setup').hidden = true;
      $('setup').replaceChildren();
    }
    guiding = false;
    layout();
  }
  setTimeout(variant, 200);
  if (state.private) return;
  update = await load('./bar/update.js');
  update?.start((news) => { $('menu').classList.toggle('news', news); names(); });
}));
