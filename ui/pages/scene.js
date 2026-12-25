// Pixelbild hinter dem Glas: ein Bergsee, dessen Licht der Uhrzeit folgt. Reine Rechnung, keine Bilddatei.
const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5].map((v) => (v + .5) / 16);
const hash = (x, y = 0) => { let h = Math.imul(x | 0, 374761393) ^ Math.imul(y | 0, 668265263); h = Math.imul(h ^ (h >>> 13), 1274126177); return ((h ^ (h >>> 16)) >>> 0) / 4294967296; };
const smooth = (t) => t * t * (3 - 2 * t);
const noise1 = (x, s) => { const i = Math.floor(x), f = smooth(x - i); return hash(i, s) * (1 - f) + hash(i + 1, s) * f; };
const zigzag = (x, s) => { const i = Math.floor(x), f = x - i; return hash(i, s) * (1 - f) + hash(i + 1, s) * f; };
const noise2 = (x, y, s) => { const i = Math.floor(y), f = smooth(y - i); return noise1(x, s + i * 57) * (1 - f) + noise1(x, s + (i + 1) * 57) * f; };
const rgb = (h) => [parseInt(h.slice(0, 2), 16), parseInt(h.slice(2, 4), 16), parseInt(h.slice(4), 16)];
const mix = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];

// Stunde, Himmel oben/Mitte/unten, ferner Kamm, Schnee, Hügel, Ufer, Wolken, Licht
const DAY = [
  [0, '16264f', '2a4377', '5877a6', '2b4168', '8ea6cf', '1d3152', '101d35', '4a6594', 'f4f1dc'],
  [4.8, '1b335f', '44638f', '9fa3ad', '384e74', 'a3b0cc', '253a5b', '14223a', '7886a5', 'f7ead2'],
  [6.4, '3a6596', 'd6a08d', 'ffcb8c', '66667f', 'f5c0a0', '3c5160', '1d303c', 'f8b99a', 'fff0c2'],
  [8.5, '2b74b8', '6aaedb', 'd3e6e2', '6487a5', 'f2f3ee', '3f6f63', '244a42', 'f4f6f3', 'fff6d8'],
  [13, '1b66b3', '4c9ddb', 'a9d8ec', '557fa3', 'f4f8fa', '35705a', '1d4a3c', 'f3f8fb', 'fffbe6'],
  [16.5, '2a6ba6', '86aebf', 'f3d9a8', '6a7f9c', 'fbe9cb', '4b6d55', '2a4639', 'fbe8cc', 'fff1b8'],
  [18.6, '2f5684', 'dd8d70', 'ffbf69', '5f5b74', 'f9ab86', '3c4954', '1c2933', 'f29a7c', 'ffe39a'],
  [20.4, '1f3560', '476089', 'c99b88', '3c4d72', '9fa9c2', '26374f', '142133', '6f7d9b', 'f7e6cf'],
  [22, '16264f', '2a4377', '5877a6', '2b4168', '8ea6cf', '1d3152', '101d35', '4a6594', 'f4f1dc'],
  [24, '16264f', '2a4377', '5877a6', '2b4168', '8ea6cf', '1d3152', '101d35', '4a6594', 'f4f1dc'],
].map(([h, ...c]) => [h, ...c.map(rgb)]);

function light(hour) {
  let i = 1;
  while (DAY[i][0] < hour) i++;
  const a = DAY[i - 1], b = DAY[i], t = smooth((hour - a[0]) / (b[0] - a[0]));
  const [top, midSky, low, far, snow, hill, shore, cloud, sun] = a.slice(1).map((c, k) => mix(c, b[k + 1], t));
  return { top, midSky, low, far, snow, hill, shore, cloud, sun };
}

/** Uhrzeit, verschoben nach der Jahreszeit: Sonnenaufgang liegt immer bei 6, Untergang bei 19. */
export function daylight(d = new Date()) {
  const year = d.getFullYear(), day = (d - new Date(year, 0, 0)) / 864e5;
  const winter = Math.max(new Date(year, 0, 1).getTimezoneOffset(), new Date(year, 6, 1).getTimezoneOffset());
  const noon = 12.1 + (winter - d.getTimezoneOffset()) / 60;
  const half = 6 - 2 * Math.cos((day + 10) / 365 * 2 * Math.PI);
  const rise = noon - half, set = noon + half, h = d.getHours() + d.getMinutes() / 60;
  if (h < rise) return h / rise * 6;
  return h < set ? 6 + (h - rise) / (set - rise) * 13 : 19 + (h - set) / (24 - set) * 5;
}

/** Farben ohne Bild, für den ersten Aufbau. */
export function wash(hour) {
  const l = light(hour), css = (c) => `rgb(${c.map(Math.round).join(' ')})`;
  return `linear-gradient(${css(l.top)}, ${css(l.low)} 62%, ${css(l.hill)} 68%, ${css(mix(l.midSky, l.hill, .35))})`;
}

export function scene(canvas) {
  const ctx = canvas.getContext('2d', { alpha: false });
  let w = 0, h = 0, img, ridge;
  function size(nw, nh) {
    if (nw === w && nh === h) return;
    canvas.width = w = nw; canvas.height = h = nh;
    img = ctx.createImageData(w, h);
    ridge = null;
  }
  // Umrisse hängen nur von der Größe ab und werden einmal gerechnet.
  function outline() {
    const water = Math.round(h * .74), n = w + 24;
    const far = new Float32Array(n), side = new Float32Array(n), hill = new Float32Array(n), trees = new Float32Array(n);
    for (let x = 0; x < n; x++) {
      const u = x / h;
      const peak = zigzag(u * 2.1 + 3.2, 7);
      side[x] = zigzag((x + 1 + 2 * noise1(u * 9, 3)) / h * 2.1 + 3.2, 7) - peak;
      far[x] = water - h * (.1 + .27 * peak ** 1.3 + .06 * noise1(u * 7, 9) + .03 * noise1(u * 17, 5));
      hill[x] = water - h * (.05 + .13 * noise1(u * .9 + 8, 21) + .02 * noise1(u * 14, 23));
      trees[x] = water - h * (.012 + .05 * noise1(u * 2.3, 31)) - Math.round(h * .035 * hash(x, 77));
    }
    ridge = { water, far, side, hill, trees };
  }
  /** `tick` zählt die Bilder, `shift` (-1..1) verschiebt die Ebenen wie beim Blick durch ein Fenster. */
  return function draw(nw, nh, hour, tick, shift = 0) {
    size(nw, nh);
    if (!ridge) outline();
    const l = light(hour), d = img.data, { water, far, side, hill, trees } = ridge;
    const night = hour < 5.6 || hour > 20.2;
    // Bahn von Sonne und Mond
    const p = night ? ((hour + 24 - 20.2) % 24) / 9.4 : (hour - 5.6) / 14.6;
    const sx = Math.round(w * (.06 + .88 * p) - shift * 2), sy = Math.round(water - h * (.06 + .34 * Math.sin(Math.PI * p)));
    const sr = h * (night ? .085 : .105);
    const oFar = 12 + Math.round(shift * 3), oHill = 12 + Math.round(shift * 7), drift = tick * .045;
    const ramp = Array.from({ length: 10 }, (_, i) => { const t = i / 9; return t < .55 ? mix(l.top, l.midSky, t / .55) : mix(l.midSky, l.low, (t - .55) / .45); });
    const deep = mix(l.shore, l.top, .45);
    for (let y = 0; y < h; y++) {
      const mirror = y >= water;
      const depth = mirror ? (y - water + 1) / (h - water) : 0;
      const sway = mirror ? Math.round(Math.sin(y * 1.9 + tick * .35) * depth * 1.6) : 0;
      const yy = mirror ? water - 1 - Math.round((y - water) * 2.1) : y;
      for (let x = 0; x < w; x++) {
        const xx = Math.min(w - 1, Math.max(0, x + sway)), b = BAYER[(y & 3) * 4 + (x & 3)];
        let c;
        if (yy >= hill[xx + oHill]) {
          c = yy >= trees[xx + oHill] ? l.shore : l.hill;
        } else if (yy >= far[xx + oFar]) {
          const top = far[xx + oFar], cap = h * .1 * (.55 + .8 * hash(xx + oFar, 3));
          const shade = side[xx + oFar] < 0;
          c = top < water - h * .22 && yy < top + cap ? (shade ? mix(l.snow, l.far, .38) : l.snow) : shade ? mix(l.far, l.hill, .35) : l.far;
          if (yy > water - h * .16 && b > (water - yy) / (h * .16)) c = mix(c, l.low, .3);
        } else {
          c = ramp[Math.min(9, Math.floor(yy / water * 9 + .5 + (b - .5) * .55))] ?? ramp[0];
          const r = Math.hypot(xx - sx, yy - sy);
          if (r < sr) c = night && Math.hypot(xx - sx + sr * .5, yy - sy - sr * .2) > sr * 1.18 ? mix(c, l.sun, .3) : l.sun;
          else if (r < sr * 2.4 && b > (r - sr) / (sr * 1.4)) c = mix(c, l.sun, .28);
          else if (night && yy < water * .62 && hash(xx, yy + 99) > .982) c = mix(c, l.sun, .35 + .5 * (Math.sin(tick * .5 + hash(xx, yy) * 40) > 0));
          const v = noise2((xx + drift) / h * 1.5, yy / h * 5.5, 40) * .68 + noise2((xx + drift * 1.4) / h * 5, yy / h * 11, 71) * .32;
          const edge = .6 + .22 * Math.abs(yy / water - .38);
          if (v > edge + b * .06) c = mix(c, l.cloud, v > edge + .09 ? .92 : .6);
        }
        if (mirror) {
          c = mix(c, deep, .22 + .4 * depth);
          // Glitzern auf der Bahn des Lichts
          const spread = 1.5 + depth * Math.min(h, w * .7) * .2;
          if (Math.abs(x - sx) < spread && hash((x >> 1) + tick * 3, y * 7 + tick) > (night ? .74 : .56) + .3 * Math.abs(x - sx) / spread) c = mix(c, l.sun, .8);
          else if (hash(x, y * 13 + (tick >> 2)) > .988) c = mix(c, l.low, .55);
        }
        const i = (y * w + x) * 4;
        d[i] = c[0]; d[i + 1] = c[1]; d[i + 2] = c[2]; d[i + 3] = 255;
      }
    }
    ctx.putImageData(img, 0, 0);
  };
}
