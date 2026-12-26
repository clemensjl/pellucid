// WebView2 meldet der Seite das Vollbild noch in alter Größe, Chrome erst zusammen mit der neuen. Ohne das hier baut sich
// eine Seite wie YouTube zweimal um, und jedes Mal dauert mehrere hundert Millisekunden. Läuft auch in jedem Rahmen.
(() => {
  const full = () => !!(document.fullscreenElement ?? document.webkitFullscreenElement);
  const fills = () => innerWidth > screen.width - 3 && innerHeight > screen.height - 3;
  // Mit F11 füllt die Seite den Bildschirm schon ohne eigenes Vollbild. Dann kommt beim Wechsel keine neue Größe.
  let late = null, f11 = fills();
  addEventListener('resize', () => { if (!full()) f11 = fills(); }, true);
  const hold = (e) => {
    if (!e.isTrusted) return;
    late?.();
    // Gleich zeichnet sich die Seite zum ersten Mal in neuer Form. So lange braucht der Browser für sein Standbild, sonst
    // wäre darauf schon die umgebaute Seite. Video und Ton laufen dabei weiter.
    const until = e.timeStamp + 40;
    while (performance.now() < until);
    if (f11 || full() && fills()) return;
    e.stopImmediatePropagation();
    const go = () => {
      if (late !== go) return;
      late = null;
      clearTimeout(timer);
      removeEventListener('resize', go, true);
      e.target.dispatchEvent(new Event(e.type, { bubbles: true, composed: true }));
    };
    const timer = setTimeout(go, 150);
    late = go;
    addEventListener('resize', go, true);
  };
  for (const kind of ['fullscreenchange', 'webkitfullscreenchange']) addEventListener(kind, hold, true);
})();
// Läuft in jeder Seite. Meldet kurz vor einem möglichen Vollbild, wo das Video steht. Danach ist es zu spät:
// Die Seite baut sich da schon um und antwortet erst, wenn sie damit fertig ist.
(() => {
  const web = window.chrome?.webview;
  if (window !== top || !web) return;
  const post = web.postMessage.bind(web);
  const tell = (r, stays) => { if (r.width >= 160 && r.height >= 90) post({ pellucidSpot: [r.x, r.y, r.width, r.height, innerWidth], stays }); };
  /** Das Bild ohne die Balken, die `object-fit: contain` lässt. */
  const picture = (v) => {
    const r = v.getBoundingClientRect(), k = Math.min(r.width / v.videoWidth, r.height / v.videoHeight);
    if (!k || !isFinite(k) || !/contain|scale-down/.test(getComputedStyle(v).objectFit)) return r;
    const width = v.videoWidth * k, height = v.videoHeight * k;
    return { x: r.x + (r.width - width) / 2, y: r.y + (r.height - height) / 2, width, height };
  };
  const video = (e) => {
    let best = null, most = 0;
    for (const v of new Set([...document.getElementsByTagName('video'), ...e.composedPath().filter((n) => n.localName === 'video')])) {
      const r = v.getBoundingClientRect(), size = r.width * r.height;
      if (size > most && r.bottom > 0 && r.top < innerHeight) { best = v; most = size; }
    }
    if (best) tell(picture(best));
  };
  addEventListener('pointerdown', (e) => { if (e.isTrusted) video(e); }, true);
  addEventListener('keydown', (e) => { if (e.isTrusted && !e.repeat && /^(f|enter| )$/i.test(e.key)) video(e); }, true);
  // Von Eingaben in einem Rahmen erfährt diese Seite nichts, nur dass der Zeiger oder die Tastatur hineinging.
  const frame = (f) => {
    if (f?.localName !== 'iframe') return;
    const r = f.getBoundingClientRect();
    tell({ x: r.x + f.clientLeft, y: r.y + f.clientTop, width: f.clientWidth, height: f.clientHeight }, true);
  };
  addEventListener('mouseover', (e) => { if (e.isTrusted) frame(e.target); }, true);
  addEventListener('blur', (e) => { if (e.target === window) frame(document.activeElement); });
  addEventListener('scrollend', () => { if (!document.hasFocus() || document.activeElement?.localName === 'iframe') frame(document.activeElement); });
})()
