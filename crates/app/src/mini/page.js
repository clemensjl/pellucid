// Läuft in einer eigenen Welt neben der Seite, je Rahmen einmal. Sucht das Video, blendet den Rest der Seite aus
// und bedient es. Das Layout der Seite bleibt dabei stehen, nur `visibility` ändert sich.
globalThis.__pm ??= (() => {
  let video = null, held = null;
  const undo = [];

  /** Alle passenden Elemente, auch in offenen Schattenbäumen. */
  const all = (tag, root = document, out = [], depth = 0) => {
    out.push(...root.querySelectorAll(tag));
    if (depth < 6) for (const e of root.querySelectorAll('*')) if (e.shadowRoot) all(tag, e.shadowRoot, out, depth + 1);
    return out;
  };
  /** Das Bild ohne die schwarzen Balken, die `object-fit: contain` lässt. */
  const picture = (v) => {
    const r = v.getBoundingClientRect(), vw = v.videoWidth, vh = v.videoHeight;
    let { left: x, top: y, width: w, height: h } = r;
    const fit = getComputedStyle(v).objectFit;
    if (vw && vh && w && h && (fit === 'contain' || fit === 'scale-down')) {
      const k = Math.min(w / vw, h / vh), nw = vw * k, nh = vh * k;
      x += (w - nw) / 2; y += (h - nh) / 2; w = nw; h = nh;
    }
    return { x, y, w, h };
  };
  /** Sichtbarer Anteil im Fenster und in allen Vorfahren, die etwas abschneiden. */
  const shown = (e, r) => {
    let l = Math.max(r.x, 0), t = Math.max(r.y, 0), R = Math.min(r.x + r.w, innerWidth), b = Math.min(r.y + r.h, innerHeight);
    for (let p = e.assignedSlot ?? e.parentElement ?? e.getRootNode().host; p && p !== document.documentElement && p !== document.body; p = p.assignedSlot ?? p.parentElement ?? p.getRootNode().host) {
      if (getComputedStyle(p).overflow === 'visible') continue;
      const c = p.getBoundingClientRect();
      l = Math.max(l, c.left); t = Math.max(t, c.top); R = Math.min(R, c.right); b = Math.min(b, c.bottom);
    }
    return r.w && r.h ? Math.max(0, R - l) * Math.max(0, b - t) / (r.w * r.h) : 0;
  };
  const long = (v) => v.duration === Infinity || v.duration > 20;

  /** `any`: von Hand geöffnet, dann zählt jedes sichtbare Video, auch ein angehaltenes. */
  const score = (v, any) => {
    if (v.readyState < 1 || !v.videoWidth) return 0;
    const r = v.getBoundingClientRect(), area = r.width * r.height;
    if (r.width < 200 || r.height < 110) return 0;
    const css = getComputedStyle(v);
    if (css.visibility !== 'visible' || css.opacity === '0') return 0;
    const runs = !v.paused && !v.ended, loud = !v.muted && v.volume > 0;
    if (any) return area * (runs ? 8 : 1) * (loud ? 2 : 1);
    if (!runs) return 0;
    // Eingebettete Werbung darf fast nie ins Vollbild, eingebettete Videos immer.
    if (window !== top && !document.fullscreenEnabled) return 0;
    if (loud) return area * 4;
    // Stumm zählt nur, was groß ist, nicht von selbst lief und nicht als Hintergrund in Schleife spielt.
    const wanted = navigator.userActivation?.hasBeenActive && !v.autoplay && !v.loop && long(v);
    return wanted && r.width >= innerWidth * .4 && area >= innerWidth * innerHeight * .2 ? area : 0;
  };
  const find = (any) => {
    let best = 0;
    video = null;
    for (const v of all('video')) { const s = score(v, any); if (s > best) { best = s; video = v; } }
    return video && { score: best, ...where(video) };
  };
  const where = (e) => {
    const r = e === video ? picture(e) : inner(e);
    return { ...r, shown: shown(e, r), iw: innerWidth, ih: innerHeight, sx: scrollX, sy: scrollY, dpr: devicePixelRatio };
  };
  /** Innenfläche eines Rahmens, ohne seinen Rand. */
  const inner = (f) => {
    const r = f.getBoundingClientRect(), k = f.offsetWidth ? r.width / f.offsetWidth : 1;
    return { x: r.left + f.clientLeft * k, y: r.top + f.clientTop * k, w: f.clientWidth * k, h: f.clientHeight * k };
  };

  const RULES = `
    :root { background: #000 !important }
    *, *::before, *::after { visibility: hidden !important }
    video, iframe, .ytp-caption-window-container *, .vjs-text-track-display *, .plyr__captions *, .shaka-text-container * { visibility: visible !important }
    video::-webkit-media-controls { display: none !important }
    :is(video, iframe):popover-open { position: fixed !important; inset: 0 !important; width: 100% !important; height: 100% !important; min-width: 0 !important;
      min-height: 0 !important; max-width: none !important; max-height: none !important; margin: 0 !important; padding: 0 !important; border: 0 !important;
      transform: none !important; opacity: 1 !important; background: #000 !important; object-fit: contain !important }`;
  /** Blendet alles außer `e` aus. Nur wenn es nicht ganz zu sehen ist, etwa nach dem Scrollen, wird es für die Dauer nach oben geholt. */
  const take = (e, lift) => {
    drop();
    held = e;
    const at = [scrollX, scrollY];
    for (let root = e.getRootNode(); root; root = root.host?.getRootNode()) {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(root === document ? RULES : RULES.replace(':root', ':not(*)'));
      const add = () => { if (!root.adoptedStyleSheets.includes(sheet)) root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet]; };
      add();
      undo.push(() => { root.adoptedStyleSheets = root.adoptedStyleSheets.filter((s) => s !== sheet); });
    }
    if (lift && !e.hasAttribute('popover')) {
      e.setAttribute('popover', 'manual');
      try { e.showPopover(); } catch {}
      undo.push(() => {
        try { e.hidePopover(); } catch {}
        e.removeAttribute('popover');
        scrollTo({ left: at[0], top: at[1], behavior: 'instant' });
      });
    }
    return where(e);
  };
  const drop = () => { held = null; while (undo.length) try { undo.pop()(); } catch {} };

  const state = () => {
    const v = video;
    if (!v?.isConnected) return null;
    const s = v.seekable, end = s.length ? s.end(s.length - 1) : 0, start = s.length ? s.start(0) : 0;
    const live = v.duration === Infinity;
    let buffered = 0;
    for (let i = 0; i < v.buffered.length; i++) if (v.buffered.start(i) <= v.currentTime + .5) buffered = Math.max(buffered, v.buffered.end(i));
    return {
      t: v.currentTime, from: live ? start : 0, to: live ? end : v.duration || 0, live, buffered, rate: v.playbackRate, paused: v.paused, ended: v.ended,
      waiting: !v.paused && v.readyState < 3, muted: v.muted, volume: v.volume, vw: v.videoWidth, vh: v.videoHeight, ...where(v), iframe: held !== null && window !== top,
    };
  };
  const act = (what, value) => {
    const v = video;
    if (!v) return null;
    if (what === 'play') v.play().catch(() => {});
    else if (what === 'pause') v.pause();
    else if (what === 'seek' && Number.isFinite(value)) v.currentTime = Math.max(0, value);
    else if (what === 'mute') v.muted = !!value;
    else if (what === 'volume' && Number.isFinite(value)) { v.volume = Math.min(1, Math.max(0, value)); v.muted = v.volume === 0; }
    return state();
  };
  return { find, take, drop, state, act, where, takeVideo: (lift) => video && take(video, lift) };
})();
