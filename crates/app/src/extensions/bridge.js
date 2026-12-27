// Läuft in Seiten und im Service Worker einer Erweiterung, vor deren eigenem Code. Für Erweiterungen ist in WebView2
// jeder Tab ein eigenes Fenster, und neue Tabs kommen ohne Rückgabe. Hier wird daraus wieder ein Fenster mit Tabs.
(env) => {
  const page = typeof document === 'object';
  if (page && (location.protocol !== 'chrome-extension:' || window !== top)) return;
  const { tabs, windows, runtime, action } = globalThis.chrome ?? {};
  // Die Seite zum Abschied öffnete WebView2 beim Entfernen in einem unsichtbaren Fenster. Es hielte die Laufzeit nach dem
  // Beenden am Leben, und der nächste Start ohne Erweiterungen scheiterte daran.
  if (runtime?.setUninstallURL) {
    runtime.setUninstallURL('');
    runtime.setUninstallURL = (_, done) => { done?.(); return Promise.resolve(); };
  }
  if (!tabs || !windows) return;
  const native = { create: tabs.create.bind(tabs), query: tabs.query.bind(tabs), update: tabs.update.bind(tabs), tab: tabs.get.bind(tabs), window: windows.get.bind(windows), change: windows.update.bind(windows), last: windows.getLastFocused.bind(windows) };
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));

  /** Sagt Pellucid, was zu tun ist. Der Worker hat nur den Weg über einen neuen Tab, ausgewiesen mit seinem Schlüssel. */
  const tell = (what) => {
    if (page) return globalThis.chrome.webview?.postMessage({ pellucid: what });
    native.create({ url: `https://pellucid.invalid/${env.token}#${encodeURIComponent(JSON.stringify(what))}` })?.catch?.(() => {});
  };
  /** Chrome-Funktionen nehmen wahlweise eine Rückruffunktion. */
  const both = (f) => (...a) => {
    const done = typeof a.at(-1) === 'function' ? a.pop() : null;
    const answer = f(...a);
    if (!done) return answer;
    answer.then(done, () => done());
  };

  /** Die offene Popup-Fläche zählt nicht als Tab. */
  const own = async () => {
    if (page) return env.popup ? [(await tabs.getCurrent())?.id] : [];
    const popup = (await action?.getPopup({}).catch(() => ''))?.split('#')[0];
    return (await runtime.getContexts({ contextTypes: ['TAB'] })).filter((c) => c.documentUrl && (c.documentUrl.split('#')[0] === popup || c.documentUrl === runtime.getURL('pellucid-action.html'))).map((c) => c.tabId);
  };
  /** Alle Tabs, der sichtbare zuerst gefragt: Er wurde zuletzt gezeigt. */
  const front = async (hidden) => {
    if (env.blank) return undefined;
    let best;
    for (const t of await native.query({})) if (!hidden.includes(t.id) && !(t.lastAccessed <= best?.lastAccessed)) best = t;
    return best;
  };
  const query = async ({ active, highlighted, currentWindow, lastFocusedWindow, windowType, ...rest } = {}) => {
    if (rest.windowId === windows.WINDOW_ID_CURRENT) delete rest.windowId;
    const hidden = await own(), first = await front(hidden);
    if (currentWindow === false || lastFocusedWindow === false) return [];
    const all = (await native.query(rest)).filter((t) => !hidden.includes(t.id));
    for (const t of all) t.active = t.highlighted = t.selected = t.id === first?.id;
    return all.filter((t) => (active ?? t.active) === t.active && (highlighted ?? t.highlighted) === t.highlighted);
  };
  const focus = (t) => t && tell({ focus: { url: t.url || t.pendingUrl || '', title: t.title || '' } });

  const claimed = new Set();
  const create = async ({ url, active = true } = {}) => {
    const before = new Set((await native.query({})).map((t) => t.id));
    tell({ open: url ? new URL(url, runtime.getURL('/')).href : '', active });
    for (let i = 0; i < 80; i++) {
      await wait(75);
      const tab = (await native.query({})).find((t) => !before.has(t.id) && !claimed.has(t.id));
      if (tab) { claimed.add(tab.id); return tab; }
    }
  };
  const update = async (id, change) => {
    if (typeof id === 'object') [id, change] = [undefined, id];
    id ??= (await front(await own()))?.id;
    const { active, highlighted, ...rest } = change ?? {};
    const tab = Object.keys(rest).length ? await native.update(id, rest) : await native.tab(id);
    if (active || highlighted) focus(tab);
    return tab;
  };
  const shown = (o) => async (w) => ({ ...(await native.window(w, o ?? {})), type: 'normal', focused: true });
  const last = async (o) => { const t = await front(await own()); return t ? shown(o)(t.windowId) : native.last(o ?? {}); };

  tabs.query = both(query);
  tabs.create = both(create);
  tabs.update = both(update);
  windows.create = both(async (o = {}) => {
    const [url, ...more] = [o.url ?? []].flat();
    const tab = await create({ url, active: o.focused !== false });
    for (const u of more) await create({ url: u, active: false });
    return tab && native.window(tab.windowId, { populate: true });
  });
  windows.update = both(async (id, change = {}) => {
    // Größe und Lage gibt es nicht, jede Seite ist ein Tab.
    if (change.focused) focus((await native.query({ windowId: id }))[0]);
    return native.window(id);
  });
  windows.getLastFocused = both(last);
  if (!page || env.popup) windows.getCurrent = both(last);
  runtime.openOptionsPage = both(async () => {
    const m = runtime.getManifest(), url = runtime.getURL(m.options_ui?.page ?? m.options_page ?? '');
    const open = (await native.query({})).find((t) => t.url?.split('#')[0] === url);
    if (open) focus(open); else await create({ url });
  });

  if (!page) {
    self.addEventListener('message', (e) => {
      if (e.data?.pellucid !== 'click' || e.source?.url !== runtime.getURL('pellucid-action.html')) return;
      e.waitUntil(query({ active: true }).then(([tab]) => action.onClicked.dispatch(tab)));
    });
    return;
  }
  if (!env.popup) return;

  // ---- Popup-Fläche: so groß wie ihr Inhalt. Sie beginnt schmal, wie in Chrome.
  addEventListener('keydown', (e) => { if (e.key === 'Escape' && !e.defaultPrevented) close(); });
  if (location.pathname === '/pellucid-action.html') return;
  let sent = '';
  const measure = () => {
    const root = document.documentElement, body = document.body;
    if (!body) return;
    const low = Math.max(root.getBoundingClientRect().height, body.getBoundingClientRect().bottom + (parseFloat(getComputedStyle(body).marginBottom) || 0));
    const w = Math.max(root.scrollWidth, innerWidth), h = Math.ceil(root.scrollHeight > innerHeight ? root.scrollHeight : low);
    const key = `${w}|${h}|${document.readyState}`;
    if (key === sent) return;
    sent = key;
    tell({ size: [w, h], ready: document.readyState === 'complete' });
  };
  const watch = new ResizeObserver(measure);
  addEventListener('DOMContentLoaded', () => { watch.observe(document.documentElement); watch.observe(document.body); measure(); });
  addEventListener('load', () => { measure(); for (const ms of [30, 120, 400, 1000, 2500]) setTimeout(measure, ms); });
}
