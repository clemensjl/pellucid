// Auf den Seiten der Stores soll es genau einen Knopf zum Hinzufügen geben, und der soll zu Pellucid führen.
// Chrome Web Store: Der Knopf der Seite ruft `beginInstall…`, darauf antwortet WebView2 nie. Wir fangen den Ruf ab.
// Edge Add-ons: Der Knopf bleibt außerhalb von Edge gesperrt. Er verschwindet, unserer steht in der Adressleiste.
(() => {
  if (window !== top) return;
  const tell = (what) => chrome.webview.postMessage({ store: what });
  if (location.origin === 'https://microsoftedge.microsoft.com' && location.pathname.startsWith('/addons')) {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync('[id^="installButton-"] { display: none !important }');
    document.adoptedStyleSheets.push(sheet);
  }
  if (location.origin !== 'https://chromewebstore.google.com') return;
  const api = chrome.webstorePrivate;
  const names = Object.keys(api ?? {}).filter((n) => /^beginInstall/.test(n) && typeof api[n] === 'function');
  for (const name of names) {
    api[name] = (details, done) => {
      tell({ add: String(details?.id) });
      // Die Frage stellt Pellucid. Für die Seite ist es wie ein Nein, dann wird ihr Knopf wieder frei.
      const no = api.Result?.USER_CANCELLED ?? 'user_cancelled';
      if (typeof done !== 'function') return Promise.resolve(no);
      setTimeout(done, 0, no);
    };
  }
  if (!names.length) tell('plain');
  // „Aus Chrome entfernen“ zeigte einen Dialog von Edge und löschte an unserer Liste vorbei.
  if (chrome.management) {
    chrome.management.uninstall = (id, options, done = options) => {
      tell('manage');
      if (typeof done !== 'function') return Promise.resolve();
      setTimeout(done);
    };
  }
})();
