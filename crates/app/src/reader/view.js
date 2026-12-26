// Leseansicht. Läuft in einer eigenen JavaScript-Welt des Tabs, nach `Readability.js`: Skripte der Seite kommen nicht heran,
// und Befehle der App gibt es hier nicht. Der Artikel ist fremd. Er wird nie als HTML eingesetzt, jedes Element entsteht neu,
// nur aus den Listen unten.
globalThis.pellucidReader ??= (() => {
  const TEXT = {
    de: { read: 'Vorlesen', stop: 'Anhalten', smaller: 'Kleinere Schrift', larger: 'Größere Schrift', narrower: 'Schmaler', wider: 'Breiter', light: 'Hell', sepia: 'Sepia', dark: 'Dunkel', close: 'Zurück zur Seite', bar: 'Lesemodus', minutes: (n) => n === 1 ? '1 Minute Lesezeit' : `${n} Minuten Lesezeit`, mute: 'Für diese Sprache ist in Windows keine Stimme installiert.', image: 'Bild' },
    en: { read: 'Read aloud', stop: 'Stop', smaller: 'Smaller text', larger: 'Larger text', narrower: 'Narrower', wider: 'Wider', light: 'Light', sepia: 'Sepia', dark: 'Dark', close: 'Back to page', bar: 'Reading mode', minutes: (n) => n === 1 ? '1 minute read' : `${n} minute read`, mute: 'Windows has no voice installed for this language.', image: 'Image' },
  };
  const KEEP = new Set('P H1 H2 H3 H4 H5 H6 UL OL LI DL DT DD BLOCKQUOTE Q CITE PRE CODE KBD SAMP VAR EM STRONG B I U S DEL INS SUB SUP SMALL MARK BR HR FIGURE FIGCAPTION TABLE THEAD TBODY TFOOT TR TH TD CAPTION TIME ABBR DIV SECTION A IMG'.split(' '));
  const DROP = new Set('SCRIPT STYLE NOSCRIPT TEMPLATE IFRAME FRAME OBJECT EMBED APPLET FORM INPUT BUTTON SELECT TEXTAREA SVG MATH CANVAS VIDEO AUDIO SOURCE TRACK LINK META BASE DIALOG PORTAL SLOT MAP AREA'.split(' '));
  const BLOCKS = 'p, h1, h2, h3, h4, h5, h6, li, dt, dd, blockquote, figcaption';
  const web = (value, kinds) => { try { const u = new URL(value, document.baseURI); return kinds.includes(u.protocol) ? u.href : ''; } catch { return ''; } };
  const make = (tag, props, ...inside) => { const el = Object.assign(document.createElement(tag), props); el.append(...inside.filter((x) => x != null)); return el; };

  /** Größte sinnvolle Fassung aus `srcset`, sonst `src`. */
  function picture(from) {
    const sizes = (from.getAttribute('srcset') ?? '').split(/,\s+/).map((s) => /^(\S+)\s+(\d+)w$/.exec(s.trim())).filter(Boolean).map((m) => [m[1], +m[2]]).sort((a, b) => a[1] - b[1]);
    const src = web((sizes.find((s) => s[1] >= 1200) ?? sizes.at(-1))?.[0] ?? from.getAttribute('src') ?? '', ['https:', 'http:']) || (/^data:image\/(png|jpe?g|gif|webp|avif);/i.test(from.getAttribute('src') ?? '') && from.getAttribute('src').length > 400 ? from.getAttribute('src') : '');
    const w = parseInt(from.getAttribute('width')), h = parseInt(from.getAttribute('height'));
    // Zählpixel und Platzhalter.
    if (!src || w <= 3 || h <= 3) return null;
    const img = make('img', { alt: from.getAttribute('alt') ?? '', decoding: 'async', loading: 'lazy' });
    if (w > 0 && h > 0) { img.width = w; img.height = h; }
    img.onerror = () => { const box = img.closest('figure'); img.remove(); if (box && !box.querySelector('img') && !box.textContent.trim()) box.remove(); };
    img.src = src;
    return img;
  }

  function copy(from, to, depth = 0) {
    for (const node of from.childNodes) {
      if (node.nodeType === 3) { to.append(node.data); continue; }
      if (node.nodeType !== 1) continue;
      const tag = node.nodeName.toUpperCase();
      if (DROP.has(tag) || depth > 200) continue;
      if (tag === 'IMG') { const img = picture(node); if (img) to.append(img); continue; }
      const href = tag === 'A' ? web(node.getAttribute('href') ?? '', ['https:', 'http:', 'mailto:']) : '';
      if (!KEEP.has(tag) || tag === 'A' && !href) { copy(node, to, depth + 1); continue; }
      const el = document.createElement(tag);
      if (href) { el.href = href; el.rel = 'noopener'; }
      if (tag === 'TD' || tag === 'TH') for (const k of ['colSpan', 'rowSpan']) { const n = parseInt(node.getAttribute(k)); if (n > 1 && n < 100) el[k] = n; }
      if (tag === 'OL') { const n = parseInt(node.getAttribute('start')); if (n) el.start = n; }
      if (/^[a-z]{2,3}(-\w+)*$/i.test(node.getAttribute('lang') ?? '')) el.lang = node.getAttribute('lang');
      if (/^(rtl|ltr)$/i.test(node.getAttribute('dir') ?? '')) el.dir = node.getAttribute('dir');
      copy(node, el, depth + 1);
      if (/^(P|LI|DIV|SECTION|FIGURE|H\d|BLOCKQUOTE|A)$/.test(tag) && !el.textContent.trim() && !el.querySelector('img')) continue;
      to.append(tag === 'TABLE' ? make('div', { className: 'wide', tabIndex: 0 }, el) : el);
    }
  }

  const ICONS = { read: ['M4 8v4h2.800L10.500 15V5L6.800 8Z', 'M13.200 7.600a3.400 3.400 0 0 1 0 4.800', 'M15.500 5.300a6.600 6.600 0 0 1 0 9.400'], stop: ['M6 6h8v8H6Z'], close: ['m5 5 10 10', 'M15 5 5 15'], narrower: ['M3 10h5', 'm6 7.500 2.500 2.500L6 12.500', 'M17 10h-5', 'm14 7.500-2.500 2.500 2.500 2.500'], wider: ['M8.500 10h-5', 'm6 7.500-2.500 2.500L6 12.500', 'M11.500 10h5', 'm14 7.500 2.500 2.500-2.500 2.500'] };
  function icon(name) {
    const NS = 'http://www.w3.org/2000/svg', svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('viewBox', '0 0 20 20'); svg.setAttribute('aria-hidden', 'true');
    for (const d of ICONS[name]) { const p = document.createElementNS(NS, 'path'); p.setAttribute('d', d); svg.append(p); }
    return svg;
  }

  /** Die Seite als Kopie, an der Readability schneiden darf. Manche Seiten packen jede Überschrift mit einem Verweis wie „Bearbeiten“
   *  in einen eigenen Kasten. Readability hält den für eine Linkliste und wirft ihn samt Überschrift weg, darum steht sie hier für sich. */
  function pageCopy() {
    const page = document.cloneNode(true);
    for (const h of page.querySelectorAll('h2, h3, h4, h5, h6')) {
      const box = h.parentElement;
      if (box?.nodeName !== 'DIV' || !h.textContent.trim() || box.querySelectorAll('h1, h2, h3, h4, h5, h6').length > 1 || box.querySelector('p, img, ul, ol, table')) continue;
      if (box.textContent.trim().length - h.textContent.trim().length > 60) continue;
      box.replaceWith(h);
    }
    return page;
  }

  let view = null, draft = null;
  // Die App wartet mit `next()` auf die nächste Meldung. So braucht es keinen Rückkanal, den die Seite sehen könnte.
  const news = [];
  let waiting = null;
  const tell = (what) => { news.push(what); if (waiting) { waiting(news.shift()); waiting = null; } };
  const next = () => new Promise((done) => { if (news.length) done(news.shift()); else waiting = done; });

  /** Bereitet alles vor, ohne etwas zu zeigen: sobald die Maus auf dem Knopf ist. */
  function prepare(css, look, german, dark) {
    if (view || draft && performance.now() - draft.at < 15000) return;
    const t0 = performance.now(), t = TEXT[german ? 'de' : 'en'];
    let article = null;
    try { article = new Readability(pageCopy(), { serializer: (el) => el, disableJSONLD: false }).parse(); } catch (e) { draft = { at: t0, why: String(e) }; return; }
    if (!article?.content || (article.length ?? 0) < 250) { draft = { at: t0, why: 'leer' }; return; }
    const parsed = performance.now();

    const body = make('article', {});
    copy(article.content, body);
    const title = (article.title || document.title).trim();
    const plain = (s) => s.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim();
    const twice = [...body.querySelectorAll('h1, h2')].slice(0, 2).find((h) => plain(h.textContent) && plain(title).startsWith(plain(h.textContent)));
    twice?.remove();
    for (const h of body.querySelectorAll('h1')) { const h2 = document.createElement('h2'); h2.append(...h.childNodes); h.replaceWith(h2); }
    // Steckbriefe wie in der Wikipedia stehen vor dem ersten Satz. Hier kommt zuerst der Text.
    const first = [...body.querySelectorAll('p')].find((p) => p.textContent.trim().length > 80 && !p.closest('table'));
    if (first) for (const box of body.querySelectorAll('.wide')) if (box.compareDocumentPosition(first) & Node.DOCUMENT_POSITION_FOLLOWING) body.append(box);
    const lang = (/^[a-z]{2,3}(-\w+)*$/i.exec(article.lang || document.documentElement.lang || '') ?? [german ? 'de' : 'en'])[0];
    const words = body.textContent.split(/\s+/).length;
    const day = article.publishedTime ? new Date(article.publishedTime) : null;
    const by = (article.byline ?? '').replace(/\s+/g, ' ').trim();

    const why = make('span', { className: 'why', role: 'status' });
    const button = (name, act, ...inside) => { const b = make('button', { type: 'button', title: t[name], onclick: act }, ...inside); b.ariaLabel = t[name]; return b; };
    const read = button('read', () => voice.toggle(), icon('read'), t.read);
    const themes = [['light', '#fafbfb'], ['sepia', '#e9dcc0'], ['dark', '#171a1d']].map(([name, color]) => {
      const dot = make('span', { className: 'dot' }); dot.style.setProperty('--c', color);
      return Object.assign(button(name, () => change({ theme: name }), dot), { theme: name });
    });
    const bar = make('header', {},
      make('div', { className: 'set' }, read, why),
      make('div', { className: 'set' }, button('smaller', () => change({ size: look.size - 2 }), make('span', { className: 'less' }, 'A')), button('larger', () => change({ size: look.size + 2 }), make('span', { className: 'more' }, 'A'))),
      make('div', { className: 'set' }, button('narrower', () => change({ width: look.width - 7 }), icon('narrower')), button('wider', () => change({ width: look.width + 7 }), icon('wider'))),
      make('div', { className: 'set' }, ...themes),
      make('div', { className: 'set' }, button('close', () => close(), icon('close'), t.close)));
    const main = make('main', { lang },
      make('div', { className: 'from' }, make('a', { href: location.href.split('#')[0] }, location.hostname.replace(/^www\./, '')), by && by.length < 120 ? make('span', {}, by) : null,
        day && !isNaN(day) ? make('span', {}, day.toLocaleDateString(german ? 'de' : 'en', { day: 'numeric', month: 'long', year: 'numeric' })) : null, make('span', { lang: german ? 'de' : 'en' }, t.minutes(Math.max(1, Math.round(words / 220))))),
      make('h1', { className: 'top' }, title), body);
    if (/^(rtl|ltr)$/.test(article.dir ?? '')) main.dir = article.dir;
    main.querySelector('.from a').onclick = (e) => { e.preventDefault(); close(); };
    const dialog = make('dialog', { tabIndex: -1 }, bar, main);
    dialog.ariaLabel = t.bar;

    const host = document.createElement('div');
    // Regeln der Seite für `div` sollen hier nichts verstecken.
    for (const [k, v] of [['all', 'initial'], ['display', 'contents']]) host.style.setProperty(k, v, 'important');
    const root = host.attachShadow({ mode: 'closed' });
    // Als Objekt statt als <style>: Das erlaubt auch eine strenge Richtlinie der Seite.
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(css);
    root.adoptedStyleSheets = [sheet];
    root.append(dialog);

    look = { size: 20, width: 56, theme: dark ? 'dark' : 'light', ...look };
    const apply = () => {
      dialog.className = look.theme;
      dialog.style.setProperty('--size', `${look.size}px`);
      dialog.style.setProperty('--width', `${look.width}ch`);
      for (const b of themes) b.ariaPressed = String(b.theme === look.theme);
    };
    const change = (part) => {
      const to = { ...look, ...part };
      if (to.size < 14 || to.size > 32 || to.width < 45 || to.width > 90) return;
      // Die gelesene Stelle bleibt beim Umbrechen oben stehen.
      const top = [...body.querySelectorAll(BLOCKS)].find((el) => el.getBoundingClientRect().bottom > 60), y = top?.getBoundingClientRect().top;
      look = to; apply();
      if (top && dialog.scrollTop > 0) dialog.scrollTop += top.getBoundingClientRect().top - y;
      tell({ look });
    };
    apply();

    let last = 0;
    dialog.addEventListener('scroll', () => {
      const now = dialog.scrollTop;
      if (Math.abs(now - last) < 12 && now > 60) return;
      bar.classList.toggle('away', now > last && now > 120);
      last = now;
    }, { passive: true });
    dialog.addEventListener('cancel', (e) => { e.preventDefault(); close(); });
    // Kürzel der Seite („j“, „/“, Leertaste) gelten hier nicht.
    for (const kind of ['keydown', 'keypress', 'keyup']) dialog.addEventListener(kind, (e) => e.stopPropagation());

    const voice = speaker(body, title, lang, look, { read, why, t, tell, scroll: dialog });
    draft = { at: t0, host, dialog, voice, words, parse: Math.round(parsed - t0) };
  }

  function open(...how) {
    if (view) return { open: true };
    const t0 = performance.now();
    prepare(...how);
    const { host, dialog, voice, words, parse, why } = draft;
    draft = null;
    if (!host) return { open: false, why };
    const place = [scrollX, scrollY], before = document.activeElement;
    news.length = 0;
    (document.body ?? document.documentElement).append(host);
    dialog.showModal();
    dialog.focus({ preventScroll: true });
    dialog.scrollTop = 0;
    view = { host, dialog, voice, place, before };
    return { open: true, ms: Math.round(performance.now() - t0), parse, words };
  }

  function close() {
    if (!view) return;
    const { host, dialog, voice, place, before } = view;
    view = null;
    voice.stop();
    dialog.close();
    host.remove();
    if (before?.isConnected && before !== document.body) before.focus({ preventScroll: true });
    scrollTo({ left: place[0], top: place[1], behavior: 'instant' });
    tell({ closed: true });
  }

  /** Vorlesen mit den Stimmen von Windows. Stimmen, die den Text an einen Dienst schicken, bleiben außen vor. */
  function speaker(body, title, lang, look, ui) {
    let parts = [], at = 0, on = false, run = 0;
    const { t } = ui;
    const choose = () => {
      const near = speechSynthesis.getVoices().filter((v) => v.localService && v.lang.slice(0, 2).toLowerCase() === lang.slice(0, 2).toLowerCase());
      return near.find((v) => v.name === look.voice) ?? near.find((v) => v.lang.toLowerCase() === lang.toLowerCase()) ?? near.find((v) => v.default) ?? near[0];
    };
    const ready = new Promise((done) => {
      if (speechSynthesis.getVoices().length) return done();
      speechSynthesis.addEventListener('voiceschanged', () => done(), { once: true });
      setTimeout(done, 1500);
    });
    function split() {
      const cut = new Intl.Segmenter(lang, { granularity: 'sentence' });
      for (const block of body.querySelectorAll(BLOCKS)) {
        if (block.closest('pre, table')) continue;
        // Was in einem inneren Absatz steht, liest dieser selbst.
        const walk = document.createTreeWalker(block, NodeFilter.SHOW_TEXT, (n) => n.parentElement.closest(BLOCKS) === block ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP), nodes = [];
        let text = '';
        for (let n; (n = walk.nextNode());) { nodes.push([n, text.length]); text += n.data; }
        const spot = (i) => { let k = nodes.length - 1; while (k > 0 && nodes[k][1] > i) k--; return [nodes[k][0], Math.min(i - nodes[k][1], nodes[k][0].length)]; };
        for (const { segment, index } of cut.segment(text)) {
          // Fußnoten wie [12] sind nur zu sehen.
          const say = segment.replace(/\[\s*\d+\s*\]/g, '').replace(/\s+/g, ' ').trim();
          if (!/[\p{L}\p{N}]/u.test(say)) continue;
          const range = new Range(), lead = segment.length - segment.trimStart().length;
          range.setStart(...spot(index + lead)); range.setEnd(...spot(index + segment.trimEnd().length));
          parts.push({ say, range });
        }
      }
    }
    function show(range) {
      CSS.highlights.set('pellucid-satz', new Highlight(range));
      const r = range.getBoundingClientRect(), h = ui.scroll.clientHeight;
      if (r.top < 70 || r.bottom > h * .82) ui.scroll.scrollBy({ top: r.top - h * .3, behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth' });
    }
    function face(now) {
      if (on === now) return;
      on = now;
      ui.read.replaceChildren(icon(on ? 'stop' : 'read'), t[on ? 'stop' : 'read']);
      ui.read.title = ui.read.ariaLabel = t[on ? 'stop' : 'read'];
      ui.tell({ speaking: on });
    }
    function stop() {
      run++;
      if (on) speechSynthesis.cancel();
      CSS.highlights.delete('pellucid-satz');
      face(false);
    }
    function say(voice, mine, i) {
      const part = parts[i];
      if (!part) return;
      const u = new SpeechSynthesisUtterance(part.say);
      u.voice = voice; u.lang = voice.lang; u.rate = look.rate ?? 1;
      u.onstart = () => { if (run !== mine) return; at = i; show(part.range); say(voice, mine, i + 1); };
      u.onend = () => { if (run === mine && i === parts.length - 1) { at = 0; stop(); } };
      u.onerror = (e) => { if (run === mine && e.error !== 'canceled' && e.error !== 'interrupted') stop(); };
      speechSynthesis.speak(u);
    }
    async function toggle() {
      if (on) return stop();
      await ready;
      const voice = choose();
      if (!voice) { ui.why.textContent = t.mute; ui.read.ariaDisabled = 'true'; return; }
      if (!parts.length) split();
      if (!parts.length) return;
      // Weiter ab dem Satz, der oben steht, nicht vom Anfang.
      const from = parts[at]?.range.getBoundingClientRect(), h = ui.scroll.clientHeight;
      if (!from || from.bottom < 0 || from.top > h) at = Math.max(0, parts.findIndex((p) => p.range.getBoundingClientRect().top > 60));
      speechSynthesis.cancel();
      face(true);
      say(voice, ++run, at);
    }
    return { toggle, stop };
  }

  // Wer später zurückblättert, findet die Seite und nicht eine Ansicht, von der die App nichts mehr weiß.
  addEventListener('pagehide', close);
  return { prepare, open, close, next };
})();
