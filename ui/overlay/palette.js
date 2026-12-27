// Schnellsuche (Strg+K). Gesucht wird in Rust (palette.rs), hier stehen Feld, Liste und die Befehle.
import sheet from './palette.css' with { type: 'css' };
import '../pages/settings-texts.js';
import '../bar/groups-words.js';
import '../pages/extras-texts.js';
import { add, keys } from '../i18n.js';
import { icon, engine, siteIcon, hostOf } from '../bar/icons.js';
import { el } from './dom.js';
document.adoptedStyleSheets.push(sheet);

add({
  'pal.label': 'Schnellsuche', 'pal.hint': 'Tabs, Verlauf, Lesezeichen, Einstellungen und Befehle', 'pal.results': 'Treffer', 'pal.tabs_hint': 'Offene Tabs durchsuchen', 'pal.tabs_none': 'Kein offener Tab passt dazu',
  'pal.k_tab': 'Offener Tab', 'pal.k_here': 'Dieser Tab', 'pal.k_closed': 'Geschlossen', 'pal.k_aside': 'Weggelegt', 'pal.k_bookmark': 'Lesezeichen', 'pal.k_history': 'Verlauf', 'pal.k_download': 'Download', 'pal.k_setting': 'Einstellung', 'pal.k_command': 'Befehl', 'pal.k_web': 'Websuche', 'pal.k_go': 'Adresse',
  'pal.a_tab': 'Zum Tab wechseln', 'pal.a_here': 'Zurück zur Seite', 'pal.a_closed': 'Tab wieder öffnen', 'pal.a_whole': 'Gruppe wieder öffnen', 'pal.a_aside': 'Gruppe zurückholen', 'pal.a_open': 'Öffnen', 'pal.a_download': 'Datei öffnen', 'pal.a_downloads': 'In den Downloads zeigen', 'pal.a_setting': 'Zur Einstellung', 'pal.a_command': 'Ausführen', 'pal.a_web': 'Mit {engine} suchen', 'pal.a_new': 'In neuem Tab',
  'pal.no_file': 'Die Datei lässt sich nicht öffnen. Vielleicht wurde sie verschoben oder gelöscht.',
  'pal.dark': 'Zu Dunkel wechseln', 'pal.light': 'Zu Hell wechseln', 'pal.shield_off': 'Schild für {host} ausschalten', 'pal.shield_on': 'Schild für {host} einschalten', 'pal.marks_on': 'Lesezeichenleiste zeigen', 'pal.marks_off': 'Lesezeichenleiste ausblenden',
  'pal.pin': 'Tab anheften', 'pal.unpin': 'Tab nicht mehr anheften', 'pal.duplicate': 'Tab duplizieren', 'pal.mute': 'Ton dieses Tabs aus', 'pal.unmute': 'Ton dieses Tabs an', 'pal.reload': 'Seite neu laden', 'pal.bookmark': 'Lesezeichen für diese Seite', 'pal.full': 'Vollbild ein oder aus',
  'pal.mini': 'Video im Mini-Player öffnen', 'pal.update': 'Auf Updates prüfen', 'pal.assistant': 'Assistent ein- oder ausblenden', 'pal.zoom_in': 'Seite vergrößern', 'pal.zoom_out': 'Seite verkleinern', 'pal.zoom_reset': 'Zoom zurücksetzen', 'pal.source': 'Quelltext anzeigen', 'pal.devtools': 'Entwicklerwerkzeuge', 'pal.licenses': 'Lizenzen',
  'pal.pdf_save': 'PDF speichern', 'pal.pdf_highlight': 'Im PDF markieren', 'pal.pdf_note': 'Notiz ins PDF setzen', 'pal.pdf_draw': 'Im PDF zeichnen', 'pal.pdf_sign': 'PDF unterschreiben', 'pal.pdf_side': 'Seiten des PDFs zeigen',
  'pal.reader': 'Im Lesemodus öffnen', 'pal.reader_off': 'Lesemodus beenden',
  'pal.group': 'Neue Gruppe mit diesem Tab', 'pal.aside': 'Gruppe „{name}“ weglegen', 'pal.back': 'Gruppe „{name}“ zurückholen', 'pal.beside': 'Anderen Tab daneben öffnen',
  'pal.updates': 'Updates', 'pal.ai_provider': 'Anbieter und Modell', 'pal.ai_selection': 'Hilfe an markiertem Text', 'pal.ai_commands': 'Eigene Kurzbefehle',
}, {
  'pal.label': 'Quick search', 'pal.hint': 'Tabs, history, bookmarks, settings and commands', 'pal.results': 'Results', 'pal.tabs_hint': 'Search open tabs', 'pal.tabs_none': 'No open tab matches',
  'pal.k_tab': 'Open tab', 'pal.k_here': 'This tab', 'pal.k_closed': 'Closed', 'pal.k_aside': 'Put away', 'pal.k_bookmark': 'Bookmark', 'pal.k_history': 'History', 'pal.k_download': 'Download', 'pal.k_setting': 'Setting', 'pal.k_command': 'Command', 'pal.k_web': 'Web search', 'pal.k_go': 'Address',
  'pal.a_tab': 'Switch to tab', 'pal.a_here': 'Back to the page', 'pal.a_closed': 'Reopen tab', 'pal.a_whole': 'Reopen group', 'pal.a_aside': 'Bring back the group', 'pal.a_open': 'Open', 'pal.a_download': 'Open file', 'pal.a_downloads': 'Show in downloads', 'pal.a_setting': 'Go to setting', 'pal.a_command': 'Run', 'pal.a_web': 'Search with {engine}', 'pal.a_new': 'In new tab',
  'pal.no_file': 'The file cannot be opened. It may have been moved or deleted.',
  'pal.dark': 'Switch to dark', 'pal.light': 'Switch to light', 'pal.shield_off': 'Turn off the shield for {host}', 'pal.shield_on': 'Turn on the shield for {host}', 'pal.marks_on': 'Show bookmarks bar', 'pal.marks_off': 'Hide bookmarks bar',
  'pal.pin': 'Pin tab', 'pal.unpin': 'Unpin tab', 'pal.duplicate': 'Duplicate tab', 'pal.mute': 'Mute this tab', 'pal.unmute': 'Unmute this tab', 'pal.reload': 'Reload page', 'pal.bookmark': 'Bookmark this page', 'pal.full': 'Turn full screen on or off',
  'pal.mini': 'Open video in mini player', 'pal.update': 'Check for updates', 'pal.assistant': 'Show or hide the assistant', 'pal.zoom_in': 'Zoom in', 'pal.zoom_out': 'Zoom out', 'pal.zoom_reset': 'Reset zoom', 'pal.source': 'View source', 'pal.devtools': 'Developer tools', 'pal.licenses': 'Licenses',
  'pal.pdf_save': 'Save PDF', 'pal.pdf_highlight': 'Highlight in PDF', 'pal.pdf_note': 'Add note to PDF', 'pal.pdf_draw': 'Draw on PDF', 'pal.pdf_sign': 'Sign PDF', 'pal.pdf_side': 'Show PDF pages',
  'pal.reader': 'Open in reading mode', 'pal.reader_off': 'Leave reading mode',
  'pal.group': 'New group with this tab', 'pal.aside': 'Put away group “{name}”', 'pal.back': 'Bring back group “{name}”', 'pal.beside': 'Open another tab side by side',
  'pal.updates': 'Updates', 'pal.ai_provider': 'Provider and model', 'pal.ai_selection': 'Help with selected text', 'pal.ai_commands': 'Your own shortcuts',
});
const ENGINES = { google: 'Google', duckduckgo: 'DuckDuckGo', bing: 'Bing', brave: 'Brave', ecosia: 'Ecosia', startpage: 'Startpage' };
const PAGES = ['start', 'settings', 'history', 'bookmarks', 'downloads', 'extensions', 'licenses'];

/** Alles, was der Browser auf Zuruf kann. `run` geht an `palette.run`. Was gerade nicht geht, fehlt. */
function commands(d, t) {
  const { tab } = d, web = !tab.inner, host = hostOf(tab.url), ctrl = t('key.ctrl'), shift = t('key.shift');
  const page = (name) => ({ cmd: 'tab.new', args: { url: `pellucid:${name}` } }), set = (key, value) => ({ cmd: 'settings.set', args: { key, value } });
  return [
    ['new', t('menu.new'), 'plus', `${ctrl}+T`, 'new tab öffnen', { cmd: 'tab.new' }],
    ['private', t('menu.private'), 'private', `${ctrl}+${shift}+N`, 'privat inkognito incognito inprivate geheim', { name: 'private' }],
    ['open', t('menu.open'), 'open', `${ctrl}+O`, 'open file datei pdf laden', { cmd: 'app.open_file' }],
    ['close', t('tab.close'), 'close', `${ctrl}+W`, 'close', { name: 'close' }],
    d.closed && ['reopen', t('tab.reopen'), 'undo', `${ctrl}+${shift}+T`, 'reopen geschlossen wiederherstellen', { name: 'reopen' }],
    web && ['duplicate', t('pal.duplicate'), 'copy', '', 'duplicate kopieren', { cmd: 'tab.duplicate', args: { id: tab.id } }],
    ['pin', t(tab.pinned ? 'pal.unpin' : 'pal.pin'), 'pin', '', 'pin', { cmd: 'tab.pin', args: { id: tab.id, on: !tab.pinned } }],
    ['group', t('pal.group'), 'group', '', 'gruppe anlegen group new', { name: 'group' }],
    // Die Gruppe, in der man gerade ist, zuerst.
    ...d.groups.toSorted((a, b) => (b.id === tab.group) - (a.id === tab.group)).map((g) => [`aside:${g.id}`, t('pal.aside', { name: g.name || t('group.unnamed') }), 'shelf', '', 'group put away', { cmd: 'group.aside', args: { id: g.id } }]),
    ...d.aside.map((g) => [`back:${g.id}`, t('pal.back', { name: g.name || g.title || t('group.unnamed') }), 'shelf', '', 'group bring back weggelegt', { cmd: 'group.back', args: { id: g.id } }]),
    ...(tab.pair ? [['swap', t('split.swap'), 'swap', '', 'swap sides nebeneinander geteilt split', { cmd: 'split.swap' }], ['part', t('split.part'), 'split', '', 'split view nebeneinander geteilt lösen', { cmd: 'split.close' }]]
      : [['beside', t('pal.beside'), 'split', `${ctrl}+${shift}+D`, 'split view nebeneinander geteilt teilen', { name: 'beside' }]]),
    web && ['mute', t(tab.muted ? 'pal.unmute' : 'pal.mute'), tab.muted ? 'sound' : 'muted', '', 'mute stumm leise', { cmd: 'tab.mute', args: { id: tab.id, on: !tab.muted } }],
    web && ['reload', t('pal.reload'), 'reload', `${ctrl}+R`, 'reload refresh aktualisieren', { name: 'nav.reload' }],
    tab.back && ['back', t('nav.back'), 'back', 'Alt+←', 'back', { cmd: 'nav.back' }],
    tab.forward && ['forward', t('nav.forward'), 'forward', 'Alt+→', 'forward vorwärts', { cmd: 'nav.forward' }],
    web && ['bookmark', t('pal.bookmark'), 'star', `${ctrl}+D`, 'bookmark setzen merken speichern favorit', { name: 'bookmark' }],
    ['history', t('menu.history'), 'history', `${ctrl}+H`, 'history chronik', page('history')],
    ['bookmarks', t('menu.bookmarks'), 'bookmarks', '', 'bookmarks favoriten', page('bookmarks')],
    ['downloads', t('menu.downloads'), 'download', `${ctrl}+J`, 'heruntergeladen dateien files', page('downloads')],
    !d.private && ['extensions', t('menu.extensions'), 'puzzle', '', 'extensions add-ons plugins', page('extensions')],
    ['settings', t('menu.settings'), 'settings', `${ctrl}+,`, 'settings optionen options', page('settings')],
    !d.private && ['theme', t(d.dark ? 'pal.light' : 'pal.dark'), d.dark ? 'sun' : 'moon', '', 'dark mode light hell dunkel nacht theme design', set('theme', d.dark ? 'light' : 'dark')],
    typeof tab.shield === 'boolean' && host && ['shield', t(tab.shield ? 'pal.shield_off' : 'pal.shield_on', { host }), 'shield', '', 'werbung werbeblocker adblock ads schutz shield seite website', { cmd: 'shield.site', args: { host, on: !tab.shield } }],
    ['marks', t(d.marks ? 'pal.marks_off' : 'pal.marks_on'), 'marks', '', 'bookmark bar', set('bookmark_bar', !d.marks)],
    ['full', t('pal.full'), 'fullscreen', 'F11', 'fullscreen', { name: 'fullscreen' }],
    web && !tab.pdf && ['mini', t('pal.mini'), 'mini', '', 'pip bild in bild picture', { cmd: 'mini.open', args: { id: tab.id } }],
    ...(tab.pdf ? [['save', 'download', 'speichern sichern'], ['highlight', 'pen', 'markieren marker'], ['note', 'edit', 'notiz kommentar comment'], ['draw', 'edit', 'zeichnen stift pen'], ['sign', 'edit', 'unterschrift unterschreiben signature'], ['side', 'file', 'seiten vorschau pages thumbnails']]
      .map(([what, pic, words]) => [`pdf_${what}`, t(`pal.pdf_${what}`), pic, '', `pdf ${words}`, { cmd: 'pdf.do', args: { what } }]) : []),
    typeof tab.reader === 'boolean' && ['reader', t(tab.reader ? 'pal.reader_off' : 'pal.reader'), 'reader', '', 'lesen artikel vorlesen read aloud reading', { cmd: 'reader.toggle' }],
    (web || tab.pdf) && ['find', t('menu.find'), 'search', `${ctrl}+F`, 'find text', { name: 'find' }],
    (web || tab.pdf) && ['print', t('menu.print'), 'print', `${ctrl}+P`, 'print pdf', { name: 'page.print' }],
    (web || tab.pdf) && ['zoom_in', t('pal.zoom_in'), 'zoom', `${ctrl}++`, 'zoom größer', { name: 'page.zoom_in' }],
    (web || tab.pdf) && ['zoom_out', t('pal.zoom_out'), 'zoom', `${ctrl}+-`, 'zoom kleiner', { name: 'page.zoom_out' }],
    (web || tab.pdf) && ['zoom_reset', t('pal.zoom_reset'), 'zoom', `${ctrl}+0`, 'zoom 100 %', { name: 'page.zoom_reset' }],
    web && !tab.pdf && ['source', t('pal.source'), 'code', `${ctrl}+U`, 'source html', { name: 'page.source' }],
    web && !tab.pdf && ['devtools', t('pal.devtools'), 'code', 'F12', 'devtools konsole console', { name: 'page.devtools' }],
    d.ai && ['assistant', t('pal.assistant'), 'assistant', `${ctrl}+E`, 'ki ai chat fragen', { name: 'assistant' }],
    !d.private && ['update', t('pal.update'), 'reload', '', 'update version aktualisieren neu', { cmd: 'update.check', row: t('pal.updates') }],
    ['licenses', t('pal.licenses'), 'file', '', 'licenses open source', page('licenses')],
    ['quit', d.private ? t('menu.quit_private') : t('menu.quit', { brand: d.brand }), 'quit', '', 'quit exit', { cmd: 'app.quit' }],
  ].filter(Boolean).map(([id, title, pic, hint, words, run]) => ({ id: `c:${id}`, title, pic, hint, words, run, command: true }));
}
/** Fehlt in den Einstellungen des privaten Fensters. */
const NOT_PRIVATE = ['restore', 'default', 'import', 'theme', 'tint', 'clear', 'variant'];
const ALSO = { theme: 'dark mode light nacht', clear: 'cookies cache verlauf history löschen', sleep: 'ram speicher memory', variant: 'ki ai assistent', language: 'sprache language deutsch english', import: 'chrome edge firefox brave opera importieren', default: 'standard windows default', shield: 'adblock werbeblocker', search: 'google duckduckgo bing', preload: 'schneller tempo prefetch faster links', turbo: 'spiel game gaming ram speicher memory leistung', reader: 'lesen artikel vorlesen read aloud article' };
/** Jede Zeile der Einstellungen hat `set.x` und `set.x_text`. So kommen neue von selbst dazu. */
function settings(d, t) {
  const ids = keys().map((k) => /^set\.([a-z]+)$/.exec(k)?.[1]).filter((id) => id && !['title', 'about'].includes(id) && !(d.private && NOT_PRIVATE.includes(id)) && keys().includes(`set.${id}_text`));
  const own = [...(d.private ? [] : [[t('pal.updates'), 'version automatisch']]), ...(d.ai ? [[t('pal.ai_provider'), 'ki ai schlüssel key claude openai ollama'], [t('pal.ai_selection'), 'ki ai'], [t('pal.ai_commands'), 'ki ai prompt']] : [])];
  return [...ids.map((id) => [t(`set.${id}`), `${t(`set.${id}_text`)} ${ALSO[id] ?? ''}`]), ...own]
    .map(([title, words]) => ({ id: `s:${title}`, title, words, pic: 'settings', run: { row: title } }));
}

let c = null; // die offene Suche
let off = null;
/* Die Tastatur kommt einen Augenblick vor dem Bild. Was bis dahin getippt ist, wartet hier. */
let early = [];
addEventListener('keydown', (e) => {
  if (c || document.activeElement !== document.body || e.ctrlKey !== e.altKey || e.metaKey || !(e.key.length === 1 || e.key === 'Enter')) return;
  e.preventDefault();
  early.push({ key: e.key, at: e.timeStamp });
});

export function render(root, data, ctx) {
  const { t, call } = ctx, nr = data.nr;
  const only = data.only === 'tabs'; // Liste aller Tabs statt der ganzen Suche
  const items = only ? [] : [...commands(data, t), ...settings(data, t)];
  const byId = new Map(items.map((x) => [x.id, x]));
  const input = el('input', { type: 'text', role: 'combobox', 'aria-expanded': 'true', 'aria-controls': 'k-list', 'aria-autocomplete': 'list', 'aria-label': t(only ? 'pal.tabs_hint' : 'pal.label'), placeholder: t(only ? 'pal.tabs_hint' : 'pal.hint'), autocomplete: 'off', spellcheck: 'false', maxlength: '200' });
  const list = el('div', { class: 'k-list', id: 'k-list', role: 'listbox', 'aria-label': t('pal.results') });
  const act = el('span'), more = el('span'), foot = el('div', { class: 'k-foot', role: 'status' }, act, more);
  const first = [...(data.rows ?? [])];
  // Ohne Tabs zum Wechseln füllen die üblichen Wege die Liste.
  for (const id of ['new', 'history', 'bookmarks', 'downloads', 'extensions', 'settings', 'theme', 'full']) if (first.length < 8 && byId.has(`c:${id}`)) first.push({ kind: 'item', id: `c:${id}` });
  // In der Liste aller Tabs beginnt die Auswahl beim offenen.
  const start = only ? Math.max(0, first.findIndex((r) => r.id === data.tab.id)) : 0;
  const self = c = { rows: [], at: 0, seq: 0, got: 0, moved: false, enter: null };

  const name = (r) => r.title || (/^pellucid:/.test(r.url) ? t(`tab.${PAGES.find((p) => r.url === `pellucid:${p}`) ?? 'start'}`) : r.note);
  const kind = (r) => (r.kind === 'item' ? (r.item.command ? 'command' : 'setting') : r.kind === 'tab' && r.id === data.tab.id ? 'here' : r.kind);
  const picture = (r) => (r.kind === 'web' ? engine(data.search) : r.kind === 'go' ? icon('globe') : r.item ? icon(r.item.pic) : r.kind === 'download' ? icon('file') : r.kind === 'tab' || r.kind === 'aside' ? siteIcon(r.favicon ?? '', r.url)
    : icon({ closed: 'undo', bookmark: 'star', history: 'history' }[r.kind]));
  /** Hebt die getroffenen Stellen hervor. Alles bleibt Text. */
  function marked(text, marks = []) {
    const out = [];
    let from = 0;
    for (const [a, b] of marks) { out.push(text.slice(from, a), el('mark', { text: text.slice(a, b) })); from = b; }
    return [...out, text.slice(from)].filter(Boolean);
  }
  const action = (r) => (r.whole ? 'pal.a_whole' : { aside: 'pal.a_aside', tab: 'pal.a_tab', here: 'pal.a_here', closed: 'pal.a_closed', download: r.done ? 'pal.a_download' : 'pal.a_downloads', setting: 'pal.a_setting', command: 'pal.a_command', web: 'pal.a_web' }[kind(r)] ?? 'pal.a_open');
  const twice = (r) => !r.whole && ['bookmark', 'history', 'closed', 'web', 'go'].includes(r.kind) || (['tab', 'aside'].includes(r.kind) && !/^pellucid:/.test(r.url));

  function pick(i) {
    self.at = i;
    [...list.children].forEach((x, n) => { x.classList.toggle('at', n === i); x.ariaSelected = n === i; });
    self.show();
    const r = self.rows[i];
    if (r) input.setAttribute('aria-activedescendant', `k-${i}`); else input.removeAttribute('aria-activedescendant');
    act.className = '';
    act.replaceChildren(...(r ? [el('kbd', { text: 'Enter' }), t(action(r), { engine: ENGINES[data.search] ?? 'Google' })] : []));
    more.replaceChildren(...(r && twice(r) ? [el('kbd', { text: `${t('key.ctrl')}+Enter` }), t('pal.a_new')] : []));
  }
  function draw(rows, at = 0) {
    self.rows = rows.map((r) => (r.kind === 'item' ? { ...r, item: byId.get(r.id) } : r)).filter((r) => r.kind !== 'item' || r.item);
    list.replaceChildren(...self.rows.map((r, i) => {
      const title = r.item?.title ?? name(r), note = r.item || r.kind === 'web' || r.kind === 'go' || title === r.note || /^pellucid:/.test(r.url) ? '' : r.whole ? t(r.count === 1 ? 'group.tab' : 'group.tabs', { n: r.count }) : r.note;
      const row = el('div', { class: 'k-row', role: 'option', id: `k-${i}` }, el('span', { class: 'k-pic' }, picture(r)),
        el('span', { class: 'k-text' }, el('span', { class: 'k-title' }, ...marked(title, r.title || r.item ? r.marks : r.note_marks)), note && el('span', { class: 'k-note' }, ...marked(note, r.note_marks))),
        r.group && el('span', { class: 'k-group' }, el('i', { style: `--group: var(--group-${/^[a-z]+$/.test(r.group.color) ? r.group.color : 'gray'})` }), r.group.name && !r.whole && el('span', {}, ...marked(r.group.name, r.group_marks))),
        (!only || kind(r) === 'here') && el('span', { class: 'k-kind', text: r.item?.hint || t(`pal.k_${kind(r)}`) }));
      row.onclick = (e) => run(i, e.ctrlKey);
      row.onauxclick = (e) => { if (e.button === 1) run(i, true); };
      return row;
    }));
    pick(Math.min(at, self.rows.length - 1));
  }

  function run(i, fresh) {
    const r = self.rows[i];
    if (!r) return;
    const go = (args) => call('palette.run', args).catch(() => {});
    const open = (url) => go(fresh ? { cmd: 'tab.new', args: { url } } : { cmd: 'nav.go', args: { text: url } });
    if (r.item) return go(r.item.run);
    if (r.kind === 'tab') return kind(r) === 'here' && !fresh ? ctx.hide() : fresh && twice(r) ? open(r.url) : go({ cmd: 'tab.select', args: { id: r.id } });
    if (r.whole) return go({ cmd: 'tab.reopen', args: { group: r.whole } });
    if (r.kind === 'aside' && !(fresh && twice(r))) return go({ cmd: 'group.back', args: { id: r.id, at: r.at } });
    if (r.kind === 'closed') return fresh ? open(r.url) : go({ reopen: r.url });
    if (r.kind !== 'download') return open(r.url);
    if (!r.done) return go({ cmd: 'tab.new', args: { url: 'pellucid:downloads' } });
    call('download.open', { id: r.id }).then(ctx.hide, () => { if (c === self) { act.className = 'bad'; act.textContent = t('pal.no_file'); more.replaceChildren(); } });
  }

  function typed() {
    const text = input.value.trim();
    self.enter = null;
    self.moved = false;
    self.seq += 1;
    if (!text) { self.got = self.seq; return draw(first, start); }
    call('palette.query', { nr, seq: self.seq, text, only: data.only });
  }
  self.show = () => list.children[self.at]?.scrollIntoView({ block: 'nearest' });
  self.answer = (d) => {
    if (d.nr !== nr || d.seq !== self.seq) return;
    const text = input.value.trim(), last = { kind: d.address ? 'go' : 'web', title: text, url: text, note: '' };
    const plain = (s) => s.replace(/^https?:\/\/(www\.)?/i, '').replace(/\/$/, '').toLowerCase();
    // Eine ganze Adresse ist selbst der beste Treffer, außer sie steht schon oben.
    const known = d.address && d.rows[0]?.note && plain(d.rows[0].note) === plain(text);
    const rows = only ? d.rows : !d.address ? [...d.rows, last] : known ? d.rows : [last, ...d.rows];
    // Kommt der Verlauf nach, bleibt die Auswahl auf ihrer Zeile.
    const was = self.moved && self.rows[self.at], same = was ? rows.findIndex((r) => r.kind === was.kind && r.id === was.id && r.at === was.at && r.url === was.url) : 0;
    self.got = d.seq;
    draw(rows, Math.max(0, same));
    if (only && !rows.length) act.textContent = t('pal.tabs_none');
    if (self.enter !== null && (d.done || rows.length > 1)) run(self.at, self.enter);
  };
  input.oninput = (e) => { if (!e.isComposing) typed(); };
  input.addEventListener('compositionend', typed);
  input.onkeydown = (e) => {
    if (e.isComposing) return;
    const n = self.rows.length, step = { ArrowDown: 1, ArrowUp: -1, PageDown: 5, PageUp: -5 }[e.key];
    if (step && n) {
      e.preventDefault();
      self.moved = true;
      pick(Math.abs(step) === 1 ? (self.at + step + n) % n : Math.max(0, Math.min(n - 1, self.at + step)));
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (e.repeat) return;
      // Schneller getippt als gesucht: Enter gilt für die Antwort, die noch kommt.
      if (self.got === self.seq) run(self.at, e.ctrlKey); else self.enter = e.ctrlKey;
    } else if (e.key === 'Tab') e.preventDefault();
  };
  // Die Tastatur bleibt im Feld, wohin man auch klickt.
  const box = el('div', { class: 'k' }, el('div', { class: 'k-field' }, icon('search'), input), list, foot);
  box.onmousedown = (e) => { if (e.target !== input) e.preventDefault(); };
  root.replaceChildren(box);
  draw(first, start);
  input.focus();
  call('palette.items', { items: items.map(({ id, title, words, command }) => ({ id, title, words, command: !!command })), names: Object.fromEntries(PAGES.map((p) => [`pellucid:${p}`, t(`tab.${p}`)])) });
  if (data.timing) requestAnimationFrame(() => requestAnimationFrame(() => call('palette.seen')));
  off ??= ctx.on('palette.rows', (d) => c?.answer(d));
  const typedEarly = early.filter((k) => performance.now() - k.at < 1000);
  early = [];
  input.value = typedEarly.filter((k) => k.key !== 'Enter').map((k) => k.key).join('');
  if (input.value) typed();
  if (typedEarly.at(-1)?.key === 'Enter') { if (self.got === self.seq) run(self.at, false); else self.enter = false; }
  // So hoch, wie Rust es vorgibt: Eine Fläche, die beim Tippen wächst und schrumpft, zappelt.
  return { h: Infinity };
}
export function leave() { c = null; }
// Das Fenster bekommt seine Größe erst nach dem Zeichnen. Die gewählte Zeile bleibt dabei im Bild.
addEventListener('resize', () => c?.show());
