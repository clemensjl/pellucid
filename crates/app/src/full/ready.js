// Wartet, bis die Seite in ihrer neuen Größe steht und ihr Video seinen Platz gefunden hat.
// on: Vollbild an oder aus. page: Größe der Seite, video: Größe, in der ihr Video am Ende steht, beides in Bildpunkten.
(on, page, video) => new Promise((done) => {
  let last = '', same = 0, since = 0;
  const near = (a, b, by) => Math.abs(a * devicePixelRatio - b) < by;
  const look = () => {
    let size = 0, r = null;
    for (const v of document.getElementsByTagName('video')) {
      const at = v.getBoundingClientRect();
      if (at.width * at.height > size) { size = at.width * at.height; r = at; }
    }
    const now = r ? [r.x, r.y, r.width, r.height].map(Math.round).join() : '';
    if (now === last) same++; else { last = now; same = 0; since = performance.now(); }
    const full = document.fullscreenElement;
    // Breite oder Höhe reicht, die andere Seite kann Balken haben. Ein Video in einem Rahmen ist von hier aus nicht zu
    // sehen. Dann und wenn es anders steht als erwartet, zählt nur, dass sich eine Weile nichts mehr bewegt.
    const there = !video || r && full?.localName !== 'iframe' && (near(r.width, video[0], 4) || near(r.height, video[1], 4));
    // Bekannter Platz: Steht das Video dort, darf der Rest der Seite noch nachrücken. Im nächsten Bild ist es gezeichnet.
    if (!!full === on && near(innerWidth, page[0], 3) && near(innerHeight, page[1], 3) && (video && there || same > 0 && (there || performance.now() - since > 200))) requestAnimationFrame(() => done(1));
    else requestAnimationFrame(look);
  };
  look();
})
