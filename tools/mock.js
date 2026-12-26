// Stellt die App für die Vorschau nach. ?private (privates Fenster), ?ext (Erweiterungen), ?ext=wait (Update fragt), ?setup, ?lite, ?dark, ?light, ?en, ?tab=url, ?many, ?many=40 (so viele Tabs), ?active=id, ?marks, ?long, ?groups, ?groups=200 (200 Tabs in 10 Gruppen), ?aside, ?split (Tab 2 und 3 nebeneinander, ?split=start: zwei Startseiten)
// Das Overlay liegt als Rahmen über der Seite und spricht über das Elternfenster.
(() => {
  if (parent !== window && parent.mock) {
    window.chrome ??= {};
    window.chrome.webview = { addEventListener: (_, f) => parent.mock.overlay.listeners.push(f), postMessage: (m) => parent.mock.receive(m, true) };
    return;
  }
  const q = new URLSearchParams(location.search);
  const listeners = [];
  const emit = (event, data) => listeners.forEach((f) => f({ data: { event, data } }));
  const tab = (id, url, title, color = '', more = {}) => ({ id, url, title, favicon: '', color, loading: false, pinned: false, audible: false, muted: false, back: true, forward: false, secure: /^https:/.test(url), safety: /^https:/.test(url) ? q.get('safety') ?? 'secure' : /^http:/.test(url) ? 'open' : '', blocked: 12, asleep: false, group: 0, ...more });
  const s = {
    groups: [], aside: [], split: [],
    tabs: [tab(1, 'pellucid:start', ''), tab(2, 'https://de.wikipedia.org/wiki/Glas', 'Glas – Wikipedia', '#3366cc'), tab(3, 'https://www.derstandard.at/', 'derStandard.at – Nachrichten, Kommentare und Community', '#bed3dc', { loading: true })],
    active: 1,
    settings: { setup_done: !q.has('setup'), variant: q.has('lite') ? 'lite' : 'ai', language: q.has('en') ? 'en' : 'de', theme: q.has('dark') ? 'dark' : q.has('light') ? 'light' : 'auto', search: 'google', search_suggest: true, restore: true, tint: true, shield: true, sleep_minutes: 30, auto_update: true, preload: true, save_passwords: true, turbo: q.has('turbo'), reader: false, reader_look: {}, ai: { provider: q.has('setup') ? '' : 'claude_code', model: '', base_url: '', commands: [] } },
  };
  if (q.has('many')) for (let i = 4; i <= (+q.get('many') || 33); i++) s.tabs.push(tab(i, `https://beispiel${i}.at/`, `Beispielseite Nummer ${i}`));
  if (q.has('tab')) { s.tabs[0] = tab(1, q.get('tab'), q.get('tab')); }
  if (q.has('active')) s.active = +q.get('active');
  if (q.has('marks')) s.settings.bookmark_bar = true;
  if (q.has('long')) s.tabs.push(tab(90, 'http://donaudampfschifffahrtsgesellschaft.example/a/b', 'Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaft', '#ffe600', { audible: true }), tab(91, 'https://x.at/', 'مرحبا بالعالم', '#000000', { pinned: true, muted: true }), tab(92, 'https://sleep.example/', 'Schläft', '#cc0033', { asleep: true }));
  if (q.has('long')) s.tabs.sort((a, b) => b.pinned - a.pinned);
  const group = (id, name, color, more = {}) => s.groups.push({ id, name, color, collapsed: false, ...more });
  if (q.has('groups')) {
    if (+q.get('groups')) for (let g = 1; g <= 10; g++) { group(g, `Gruppe ${g}`, ['blue', 'teal', 'green', 'amber', 'red', 'pink', 'violet', 'gray'][g % 8], { collapsed: g % 2 === 0 }); for (let i = 0; i < +q.get('groups') / 10; i++) s.tabs.push(tab(g * 100 + i, `https://beispiel${g}-${i}.at/`, `Beispielseite ${g} ${i}`, '', { group: g })); }
    else {
      group(1, 'Reise', 'teal'); group(2, q.has('long') ? 'Donaudampfschifffahrtselektrizitätenhauptbetriebswerk' : 'Arbeit', 'amber', { collapsed: true }); group(3, '', 'violet');
      s.tabs.push(tab(40, 'https://bahn.example/', 'Fahrplan', '', { group: 1 }), tab(41, 'https://hotel.example/', 'Hotel am See', '', { group: 1 }), tab(42, 'https://a.example/', 'Angebot', '', { group: 2 }), tab(43, 'https://b.example/', 'Rechnung', '', { group: 2 }), tab(44, 'https://c.example/', 'Kalender', '', { group: 3 }), tab(45, 'https://d.example/', 'Frei'));
    }
  }
  if (q.has('aside')) s.aside = [{ id: 70, name: 'Privat', color: 'red', time: Date.now() - 3 * 864e5, count: 5, title: 'x' }, { id: 71, name: q.has('long') ? 'Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamten' : '', color: 'blue', time: Date.now(), count: 1, title: 'Eine Seite ohne Gruppenname' }];
  if (q.has('split')) {
    if (q.get('split') === 'start') s.tabs[s.tabs.findIndex((t) => t.id === 2)] = tab(2, 'pellucid:start', '');
    s.split = [q.get('split') === 'start' ? { left: 1, right: 2, share: .5 } : { left: 2, right: 3, share: .5 }];
    if (!q.has('active')) s.active = 2;
  }
  const pairOf = (id) => s.split.find((p) => p.left === id || p.right === id);
  const tidy = () => {
    s.split = s.split.filter((p) => s.tabs.some((t) => t.id === p.left) && s.tabs.some((t) => t.id === p.right));
    for (const p of s.split) {
      const right = s.tabs.find((t) => t.id === p.right), left = s.tabs.find((t) => t.id === p.left);
      if (right.pinned || left.pinned) continue;
      right.group = left.group;
      s.tabs = s.tabs.filter((t) => t !== right);
      s.tabs.splice(s.tabs.indexOf(left) + 1, 0, right);
    }
    const out = s.tabs.filter((t) => t.pinned), rest = s.tabs.filter((t) => !t.pinned);
    for (const t of out) t.group = 0;
    for (const t of rest) if (!out.includes(t)) out.push(...(t.group ? rest.filter((x) => x.group === t.group) : [t]));
    s.tabs = out;
    s.groups = s.groups.filter((g) => out.some((t) => t.group === g.id));
  };
  const tabs = () => { tidy(); emit('tabs', structuredClone({ tabs: s.tabs, active: s.active, groups: s.groups, aside: s.aside.map(({ tabs, ...a }) => a), split: s.split, closed: gone().length })); };
  const gone = () => (q.has('nothing') ? [] : [['https://www.willhaben.at/', 'Schreibtisch, höhenverstellbar'], ['https://de.wikipedia.org/wiki/Glas', q.has('long') ? 'Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaft in der Wikipedia' : 'Glas – Wikipedia'], 0, ['https://orf.at/', 'news.ORF.at'], ['https://ohnetitel.example/', ''], ['https://git.htl-klu.at/', 'GitLab'], ['https://a.example/', 'Angebot']].map((x, i) => (x ? { id: 9 - i, time: Date.now() - i * 4e5, url: x[0], title: x[1], favicon: '', count: 1, whole: false, name: '', color: '' } : { id: 9 - i, time: Date.now() - i * 4e5, url: 'https://moodle.example/', title: 'Moodle', favicon: '', count: 4, whole: true, name: 'Schule', color: 'teal' })));
  const shift = (ids, index) => { const moved = s.tabs.filter((t) => ids.includes(t.id)); s.tabs = s.tabs.filter((t) => !ids.includes(t.id)); s.tabs.splice(index, 0, ...moved); };
  const away = (gone) => { if (gone.includes(s.active)) s.active = (s.tabs.find((t) => !gone.includes(t.id) && !s.groups.some((g) => g.id === t.group && g.collapsed)) ?? { id: handlers['tab.new']({}) }).id; };
  const take = (id) => { const g = s.groups.find((g) => g.id === id), all = s.tabs.filter((t) => t.group === id); away(all.map((t) => t.id)); s.tabs = s.tabs.filter((t) => t.group !== id); return { ...g, tabs: all, count: all.length, time: Date.now(), title: all[0]?.title }; };
  const bring = ({ id, name, color, tabs: all }) => { group(id, name, color); s.tabs.push(...all); s.active = all[0].id; tabs(); };
  const win = { maximized: false, fullscreen: false, page_fullscreen: false, dark: s.settings.theme === 'dark' || (s.settings.theme === 'auto' && matchMedia('(prefers-color-scheme: dark)').matches) };
  const square = (color) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><rect width="48" height="48" rx="11" fill="${color}"/></svg>`)}`;
  const extension = (id, name, color, more = {}) => ({ id: id.repeat(32), name, description: 'Beschreibung aus dem Store', version: '7.14.7', source: 'chrome', origin: '', on: true, pinned: true, action: true, options: true, icon: square(color), rights: { all: true, sites: [], can: ['tabs', 'cookies', 'notifications', 'webRequest'], technical: ['storage'] }, waiting: null, ...more });
  s.extensions = { news: null, list: q.has('ext') ? [
    extension('a', 'NordPass® Password Manager & Digital Vault', '#00bdb2', q.get('ext') === 'wait' ? { waiting: { version: '8.0.0', more: { all: false, sites: [], can: ['nativeMessaging', 'history'], technical: [] } } } : {}),
    extension('b', 'uBlock Origin Lite', '#800', { version: '2026.12.20.1', rights: { all: true, sites: [], can: ['declarativeNetRequest'], technical: ['scripting'] } }),
    extension('c', 'Dark Reader', '#223', { on: false }),
    extension('d', 'Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaft', '#a60', { icon: '', source: 'folder', origin: 'C:\\Users\\jemand\\Documents\\Projekte\\sehr-langer-ordnername\\meine-erweiterung', pinned: false, action: false, options: false, rights: { all: false, files: true, sites: ['*.orf.at', 'derstandard.at', 'willhaben.at', 'github.com', 'beispiel.example', '*.donaudampfschifffahrtselektrizitaetenhauptbetriebswerk.example'], can: ['seltsamesRecht', 'favicon'], technical: [] } }),
  ] : [] };
  const ext = (id, change) => { const e = s.extensions.list.find((e) => e.id === id); if (e) Object.assign(e, change); emit('ext', structuredClone(s.extensions)); };
  const later = (value, ms) => new Promise((r) => setTimeout(r, ms, value));
  const handlers = {
    'ext.list': () => structuredClone(s.extensions), 'ext.on': (a) => ext(a.id, { on: a.on }), 'ext.pin': (a) => ext(a.id, { pinned: a.on }),
    'ext.remove': (a) => { s.extensions.list = s.extensions.list.filter((e) => e.id !== a.id); ext(); }, 'ext.check': () => later(0, 900), 'ext.accept': (a) => ext(a.id, { waiting: null }), 'ext.decline': (a) => ext(a.id, { waiting: null }),
    'ext.look': () => (q.get('ext') === 'bad' ? Promise.reject(new Error('signature')) : later({ ...extension('e', 'NordPass® Password Manager & Digital Vault', '#00bdb2'), restart: true }, 900)), 'ext.folder': () => later({ ...extension('f', 'Meine Erweiterung', '#063'), restart: false }, 300),
    'ext.install': async () => { await later(0, 600); s.extensions.list.push(extension('e', 'NordPass® Password Manager & Digital Vault', '#00bdb2')); emit('ext', { ...structuredClone(s.extensions), news: { kind: 'added', id: 'e'.repeat(32), name: 'NordPass® Password Manager & Digital Vault' } }); },
    'app.boot': () => ({ brand: 'Pellucid', version: '0.0.0', language: 'de-AT', settings: s.settings, tabs: s.tabs, active: s.active, groups: s.groups, aside: s.aside, split: s.split, closed: gone().length, win, extensions: structuredClone(s.extensions), blocked_total: 18423, private: q.has('private') }),
    'app.private': () => null, 'tab.closed': () => gone(),
    'tab.new': (a) => { const id = Math.max(...s.tabs.map((t) => t.id)) + 1; s.tabs.push(tab(id, a.url ?? 'pellucid:start', '')); if (!a.background) s.active = id; tabs(); return id; },
    'tab.select': (a) => { s.active = a.id; const g = s.groups.find((g) => g.id === s.tabs.find((t) => t.id === a.id)?.group); if (g) g.collapsed = false; tabs(); },
    'group.new': (a) => { const id = Math.max(0, ...s.groups.map((g) => g.id)) + 1; const at = s.tabs.findIndex((t) => t.id === a.tabs[0]); group(id, a.name ?? '', 'green'); s.tabs.forEach((t) => { if (a.tabs.includes(t.id)) t.group = id; }); shift(a.tabs, at); tabs(); return id; },
    'group.add': (a) => { s.tabs.forEach((t) => { if (a.tabs.includes(t.id)) t.group = a.id; }); shift(a.tabs, s.tabs.length); tabs(); },
    'group.set': (a) => { Object.assign(s.groups.find((g) => g.id === a.id), a); if (a.collapsed) away(s.tabs.filter((t) => t.group === a.id).map((t) => t.id)); tabs(); },
    'group.move': (a) => { shift(s.tabs.filter((t) => t.group === a.id).map((t) => t.id), a.index); tabs(); },
    'group.ungroup': (a) => { s.tabs.forEach((t) => { if (t.group === a.id) t.group = 0; }); tabs(); },
    'group.close': (a) => { s.closed = take(a.id); tabs(); }, 'tab.reopen': () => { if (s.closed) bring(s.closed); s.closed = null; },
    'group.aside': (a) => { s.aside.unshift(take(a.id)); tabs(); },
    'group.back': (a) => { const g = s.aside.find((g) => g.id === a.id); s.aside = s.aside.filter((x) => x !== g); bring({ ...g, tabs: g.tabs ?? [tab(700 + g.id, 'https://zurueck.example/', 'Zurückgeholt', '', { group: g.id })] }); },
    'group.forget': (a) => { s.dropped = s.aside.find((g) => g.id === a.id); s.aside = s.aside.filter((g) => g.id !== a.id); tabs(); }, 'group.keep': () => { s.aside.push(s.dropped); tabs(); },
    'split.open': (a) => { s.split = s.split.filter((p) => ![p.left, p.right].some((id) => id === a.tab || id === a.beside)); s.split.push(a.side === 'left' ? { left: a.tab, right: a.beside, share: .5 } : { left: a.beside, right: a.tab, share: .5 }); s.active = a.tab; tabs(); },
    'split.focus': (a) => { s.active = a.tab; tabs(); }, 'split.close': (a) => { s.split = s.split.filter((p) => p !== pairOf(a.tab ?? s.active)); tabs(); },
    'split.swap': (a) => { const p = pairOf(a.tab ?? s.active); [p.left, p.right, p.share] = [p.right, p.left, 1 - p.share]; tabs(); },
    'split.share': (a) => { const p = pairOf(s.active); p.share = a.share; emit('split.share', { left: p.left, share: p.share, dragging: false }); },
    'split.preview': (a) => { s.active = a.beside; tabs(); },
    'tab.pin': (a) => { const t = s.tabs.find((t) => t.id === a.id); t.pinned = a.on; s.tabs.sort((x, y) => y.pinned - x.pinned); tabs(); },
    'tab.mute': (a) => { const t = s.tabs.find((t) => t.id === a.id); t.muted = a.on; emit('tab', { ...t }); },
    'tab.close': (a) => { s.tabs = s.tabs.filter((t) => t.id !== a.id); if (s.active === a.id) s.active = s.tabs[0]?.id; tabs(); },
    'tab.move': (a) => { const p = pairOf(a.id), ids = p ? [p.left, p.right] : [a.id]; if (a.group !== undefined) for (const t of s.tabs) if (ids.includes(t.id)) t.group = a.group; shift(ids, a.index); tabs(); },
    'nav.go': (a) => { Object.assign(s.tabs.find((t) => t.id === (a.id ?? s.active)), { url: a.text, title: a.text }); tabs(); },
    'settings.set': (a) => { s.settings = { ...s.settings, [a.key]: a.value }; emit('settings', s.settings); return s.settings; },
    'overlay.show': (a) => {
      overlay.nr = a.nr; overlay.wanted = true; overlay.focus = a.focus;
      overlay.send('overlay.show', a);
    },
    'overlay.place': (a) => {
      if (!overlay.wanted || a.nr !== overlay.nr) return;
      overlay.frame.style.cssText = `position:fixed;z-index:99;border:0;border-radius:8px;left:${a.x}px;top:${a.y}px;width:${a.w}px;height:${a.h}px;background:${win.dark ? '#25292e' : '#eef1f4'};box-shadow:0 0 0 1px rgb(0 0 0/.18),0 12px 32px rgb(0 0 0/.24);color-scheme:normal`;
      if (overlay.focus) overlay.frame.contentWindow.focus();
    },
    'overlay.hide': () => {
      if (!overlay.wanted) return;
      overlay.wanted = false; overlay.frame.style.cssText = AWAY;
      overlay.send('overlay.hidden'); emit('overlay.closed', { nr: overlay.nr });
      if (overlay.focus) window.focus();
    },
    'overlay.post': (a) => overlay.send('overlay.post', a), 'overlay.pick': (a) => emit('overlay.pick', a),
    // Schnellsuche, grob: enthält der Text die Eingabe?
    'palette.items': (a) => { s.items = a.items; },
    'palette.query': (a) => {
      const low = a.text.toLowerCase(), marks = (x) => { const i = x.toLowerCase().indexOf(low); return i < 0 ? [] : [[i, i + low.length]]; };
      const row = (kind, title, url = '', more = {}) => { const note = url.replace(/^https?:\/\/(www\.)?/, '').replace(/\/$/, ''); return { kind, title, url, note, at: 0, group: null, group_marks: [], marks: marks(title), note_marks: marks(note), ...more }; };
      const inGroup = (x) => { const g = s.groups.find((g) => g.id === x.group); return g ? { group: g, group_marks: marks(g.name) } : {}; };
      const rows = [...s.tabs.map((x) => row('tab', x.title, x.url, { id: x.id, favicon: x.favicon, ...inGroup(x) })), ...s.aside.map((g) => row('aside', g.title, 'https://zurueck.example/', { id: g.id, group: g, group_marks: marks(g.name) })), row('bookmark', 'willhaben', 'https://www.willhaben.at/'), row('history', 'Glasfaser – Ausbau in Österreich', 'https://breitband.example/glasfaser'), row('closed', 'Glasbläserei', 'https://glas.example/'),
        row('download', 'Glas Angebot.pdf', 'https://glas.example/a.pdf', { id: 2, done: true }), ...s.items.map((x) => row('item', x.title, '', { id: x.id }))].filter((r) => (r.marks.length || r.note_marks.length || r.group_marks.length) && (!a.only || r.kind === 'tab')).slice(0, a.only ? 999 : 7);
      overlay.send('palette.rows', { nr: a.nr, seq: a.seq, rows, address: /^\S+\.[a-z]{2,}$/.test(a.text), done: true });
    },
    'palette.run': (a) => { handlers['overlay.hide'](); handlers[a.cmd]?.(a.args ?? {}); if (a.row) { emit('settings.row', { title: a.row }); handlers['tab.new']({ url: 'pellucid:settings' }); } },
    'palette.tabs': () => handlers['palette.open']('tabs'),
    'palette.open': (only) => {
      if (overlay.wanted) return handlers['overlay.hide']();
      const w = Math.floor(Math.min(640, innerWidth - 24)), h = Math.floor(Math.min(428, innerHeight - 24)), at = s.tabs.find((x) => x.id === s.active), nr = `palette-${s.nr = (s.nr ?? 0) + 1}`;
      const rows = (only ? s.tabs : s.tabs.filter((x) => x.id !== s.active).slice(0, 8)).map((x) => ({ kind: 'tab', id: x.id, title: x.title, note: x.url.replace(/^https?:\/\/(www\.)?/, ''), url: x.url, favicon: x.favicon, group: s.groups.find((g) => g.id === x.group) ?? null }));
      handlers['overlay.show']({ kind: 'palette', nr, x: Math.round((innerWidth - w) / 2), y: Math.round((innerHeight - h) * .36), w, h, focus: true, back: 'page', ui: { language: s.settings.language, system: 'de', theme: win.dark ? 'dark' : 'light' },
        data: { nr, only, rows: q.has('empty') ? [] : rows, brand: 'Pellucid', search: 'google', ai: s.settings.variant === 'ai', dark: win.dark, marks: false, closed: 1, groups: s.groups, aside: s.aside.map(({ tabs, ...a }) => a), tab: { id: at.id, group: at.group, pair: !!pairOf(at.id), inner: at.url.startsWith('pellucid:'), url: 'https://de.wikipedia.org/', shield: true, pinned: false, muted: false, back: true, forward: false } } });
    },
    'suggest.query': (a) => a.text ? [{ kind: 'site', title: 'YouTube', url: 'https://www.youtube.com/', fill: 'youtube.com' }, { kind: 'history', title: 'Glas – Wikipedia', url: 'https://de.wikipedia.org/wiki/Glas', fill: 'de.wikipedia.org/wiki/Glas' }].filter((r) => `${r.title} ${r.url}`.toLowerCase().includes(a.text.toLowerCase())) : [],
    'suggest.search': (a) => (s.settings.search_suggest && a.text ? ['', ' wetter', ' österreich', ' bedeutung', ' kaufen', ' in der nähe'].map((x) => ({ kind: 'search', title: a.text + x, url: '', fill: '' })) : []),
    'permission.list': () => (q.has('kept') ? [{ what: 'camera', kind: 2, allow: true }, { what: 'notifications', kind: 4, allow: false }] : []), 'permission.forget': () => null,
    'page.distrust': () => { for (const x of s.tabs) if (x.safety === 'accepted') { x.safety = 'warning'; emit('tab', x); } return null; },
    'shield.info': () => ({ on: true, host: 'de.wikipedia.org', blocked: 12, total: 18423, ready: true, updated: Date.now() - 36e5 }),
    'history.list': () => [{ id: 1, url: 'https://de.wikipedia.org/wiki/Glas', title: 'Glas – Wikipedia', time: Date.now() - 6e5 }, { id: 2, url: 'https://orf.at/', title: 'news.ORF.at', time: Date.now() - 9e7 }],
    'history.delete': () => ({ url: 'https://orf.at/', title: 'news.ORF.at', visits: 1, time: Date.now() }), 'history.restore': () => ({ id: 9 }),
    'history.top': () => [{ url: 'https://orf.at/', title: 'news.ORF.at' }, { url: 'https://de.wikipedia.org/', title: 'Wikipedia' }, { url: 'https://github.com/', title: 'GitHub' }, { url: 'https://www.derstandard.at/', title: 'derStandard.at' }],
    'bookmark.list': () => [{ id: 1, url: 'https://orf.at/', title: 'news.ORF.at', folder: '' }, { id: 2, url: 'https://www.willhaben.at/', title: 'willhaben', folder: '' }, { id: 3, url: 'https://bahn.example/', title: 'Fahrplan', folder: 'Reise' }, { id: 4, url: 'https://de.wikipedia.org/wiki/Glas', title: 'Glas', folder: 'Reise/Murano' }], 'bookmark.has': () => false, 'bookmark.set': (a) => ({ on: a.on }),
    'import.sources': () => (q.has('nobrowser') ? [] : [
      { id: 'chrome', name: 'Google Chrome', icon: '', default: true, what: ['bookmarks', 'history'], profiles: [{ id: 'Default', name: 'Privat', main: true, search: 'duckduckgo' }, { id: 'Profile 1', name: 'Arbeit', main: false, search: null }] },
      { id: 'firefox', name: 'Firefox', icon: '', default: false, what: ['bookmarks', 'history'], profiles: [{ id: 'a', name: 'default-release', main: true, search: null }] },
      { id: 'tor', name: 'Tor Browser', icon: '', default: false, what: ['bookmarks'], profiles: [{ id: 'b', name: 'default', main: true, search: null }] },
      { id: 'app:x', name: q.has('long') ? 'Donaudampfschifffahrtsgesellschaftsbrowser Professional Edition 2027' : 'Unbekannter Browser', icon: '', default: false, what: [], profiles: [] }]),
    'import.run': (a) => new Promise((done, fail) => {
      let share = 0;
      s.importing = setInterval(() => {
        share += .04;
        emit('import.progress', { id: a.id, share: Math.min(1, share), bookmarks: 312, history: Math.round(4108 * Math.min(1, share)) });
        if (share < 1) return;
        clearInterval(s.importing);
        done({ bookmarks: 312, history: 4108, new_bookmarks: 312, new_history: 4108, capped: false, search: a.what.includes('search') ? 'duckduckgo' : null, missing: a.id === 'firefox' ? [{ what: 'history', why: 'locked' }] : [] });
      }, 120);
      s.stopImport = () => { clearInterval(s.importing); fail(new Error('cancelled')); };
    }),
    'import.cancel': () => s.stopImport?.(), 'import.file': () => ({ bookmarks: 57, history: 0, new_bookmarks: 0, new_history: 0, capped: false, search: null, missing: [] }),
    'download.list': () => q.has('none') ? [] : [{ id: 1, name: 'handbuch.pdf', url: 'https://example.com/handbuch.pdf', received: 4e6, total: 9e6, state: 'running' }, { id: 2, name: 'Protokoll der Vereinssitzung im November endgültige Fassung.docx', url: 'https://example.com/h.docx', received: 84e3, total: 84e3, state: 'done' }],
    'download.dir': () => s.settings.download_dir || 'C:\\Users\\du\\Downloads', 'download.choose': () => { s.settings.download_dir = 'D:\\Sehr langer Ordnername für Unterlagen aus der Schule\\Netzwerktechnik\\Downloads'; emit('settings', s.settings); return s.settings; },
    'download.restore': () => handlers['download.list'](),
    'page.is_pdf': () => q.has('pdf'), 'page.find': () => ({ current: 1, total: 7 }), 'page.zoom': () => ({ percent: 110 }), 'app.is_default': () => false,
    'update.status': () => ({ phase: 'none', current: '0.0.0', version: null, notes: null, progress: 0, error: '', checked: Date.now() - 36e5, portable: q.has('portable'), bad: null, back: false, url: 'https://example.com/', ...s.update }),
    'update.check': () => { s.update = { phase: 'ready', version: '0.0.1', notes: { de: 'Schnellerer Start.\nMini-Player für Videos.', en: 'Faster start.\nMini player for videos.' } }; emit('update', handlers['update.status']()); },
    'preload.address': () => null,
    'turbo.status': () => ({ active: false, freed: 1.2e9 }),
    'reader.status': () => [], 'reader.prepare': () => null, 'reader.toggle': () => null,
    'ai.providers': () => [
      { id: 'claude_code', name: 'Claude Code', needs: 'login', state: 'ready', detail: '' }, { id: 'codex', name: 'ChatGPT', needs: 'login', state: s.gpt ? 'ready' : 'signed_out', detail: '' },
      { id: 'anthropic', name: 'Anthropic', needs: 'key', state: 'no_key', detail: '' }, { id: 'openai', name: 'OpenAI', needs: 'key', state: 'no_key', detail: '' }, { id: 'openrouter', name: 'OpenRouter', needs: 'key', state: 'no_key', detail: '' },
      { id: 'ollama', name: 'Ollama', needs: 'none', state: 'offline', detail: '' }, { id: 'lmstudio', name: 'LM Studio', needs: 'none', state: 'missing', detail: '' }, { id: 'compatible', name: 'Eigener Server', needs: 'key', state: 'no_key', detail: '' }],
    'ai.found': () => (q.get('found') ?? '').split(',').filter(Boolean),
    'ai.sign_in': () => new Promise((done) => {
      const home = s.active, id = handlers['tab.new']({ url: 'https://auth.openai.com/api/accounts/authorize?client_id=dynamic_agent_client' });
      s.login = (ok) => { s.gpt = ok; s.login = null; s.tabs = s.tabs.filter((t) => t.id !== id); s.active = home; tabs(); emit('ai.sign_in', { tab: null }); done({ signed_in: ok }); };
      emit('ai.sign_in', { tab: id });
      if (q.has('login')) setTimeout(() => s.login?.(true), 1500);
    }),
    'ai.sign_in_cancel': () => s.login?.(false), 'ai.sign_out': () => { s.gpt = false; },
    'ai.models': () => [{ id: 'claude-opus-5-6', name: 'Claude Opus 5.6' }, { id: 'claude-sonnet-5-6', name: 'Claude Sonnet 5.6' }], 'ai.test': () => ({ ok: true }),
    'ai.send': (a) => {
      const c = a.chat; let n = 0; s.chat = c;
      emit('ai.step', { chat: c, id: 's1', label: 'Liest „Glas – Wikipedia“', state: 'running' });
      setTimeout(() => emit('ai.step', { chat: c, id: 's1', label: 'Liest „Glas – Wikipedia“', state: 'done' }), 500);
      const answer = 'Glas ist ein **amorpher Feststoff**. [[tab:2|Glas ist ein Sammelbegriff für eine Gruppe amorpher Feststoffe]]\n\n- Quarzsand bildet das Netzwerk\n- Soda senkt den Schmelzpunkt\n';
      const words = answer.split(/(?<= )/);
      const step = () => { if (n < words.length) { emit('ai.text', { chat: c, text: words[n++] }); setTimeout(step, 25); } else if (a.act) { emit('ai.ask', { chat: c, request: 'r1', kind: 'action', host: 'shop.example', action: 'click', element: 'Jetzt kaufen', text: '' }); } else emit('ai.done', { chat: c }); };
      setTimeout(step, 700);
    },
    'ai.answer': () => { setTimeout(() => emit('ai.done', { chat: s.chat }), 400); },
  };
  const AWAY = 'position:fixed;border:0;left:-9999px;top:0;width:400px;height:600px';
  const overlay = { listeners: [], wanted: false, send: (event, data) => overlay.listeners.forEach((f) => f({ data: { event, data } })) };
  const receive = ({ id, cmd, args }, from) => {
    window.mock.calls.push({ cmd, args });
    const answer = (data) => (from ? overlay.listeners : listeners).forEach((f) => f({ data: { id, ...data } }));
    setTimeout(() => Promise.resolve(handlers[cmd]?.(args)).then((r) => answer({ ok: r ?? null }), (e) => answer({ err: e.message })), cmd === 'suggest.search' ? 90 + Math.random() * 160 : 15);
  };
  addEventListener('DOMContentLoaded', () => {
    document.documentElement.style.background = win.dark ? '#1b1e22' : '#e4e8ec';
    overlay.frame = document.createElement('iframe');
    overlay.frame.src = '/overlay.html';
    overlay.frame.style.cssText = AWAY;
    document.body.append(overlay.frame);
  });
  addEventListener('keydown', (e) => { if (e.ctrlKey && e.key === 'k') { e.preventDefault(); handlers['palette.open'](); } });
  addEventListener('pointerdown', () => { if (overlay.focus) handlers['overlay.hide'](); }, true);
  window.mock = { emit, state: s, calls: [], handlers, overlay, receive };
  window.chrome ??= {};
  window.chrome.webview = {
    addEventListener: (_, f) => listeners.push(f),
    postMessage: (m) => receive(m),
  };
})();
