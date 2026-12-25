// Der Name als Schablone: jede Form besteht aus Stäben und Halbkreisen, getrennt durch schmale Stege,
// so wie man Buchstaben wirklich aus einer Scheibe schneidet, ohne dass Innenflächen herausfallen.
// Maße: Oberlänge 140, x-Höhe 100, Grundlinie bei 140.
const S = 36, G = 6, H = 140, X = 40, R = 50;
const bar = (x, top, bottom = H) => `M${x} ${top}h${S}V${bottom}h${-S}z`;
const left = (x) => `M${x + R} ${X}A${R} ${R} 0 0 0 ${x + R} ${H}z`;

const glyphs = {
  P: [S + G + 46, (x) => bar(x, 0) + `M${x + S + G} 0h4a42 42 0 0 1 0 84h-4z`],
  e: [R + G + 47, (x) => left(x) + `M${x + R + G} ${X}A${R} ${R} 0 0 1 ${x + R + G + 47} 93h-47z` + `M${x + R + G} 107h45A${R} ${R} 0 0 1 ${x + R + G} ${H}z`],
  l: [S, (x) => bar(x, 0)],
  u: [S + G + 14 + S, (x) => `M${x} ${X}h${S}V${H}A${S} 42 0 0 1 ${x} 98z` + `M${x + S + G} ${H}V112h14V${X}h${S}V${H}z`],
  c: [R + G + 40, (x) => left(x) + `M${x + R + G} ${X}A${R} ${R} 0 0 1 ${x + R + G + 40} 72h-40z` + `M${x + R + G} 108h40A${R} ${R} 0 0 1 ${x + R + G} ${H}z`],
  i: [S, (x) => bar(x, X) + `M${x} 17a18 17 0 1 0 36 0a18 17 0 1 0 -36 0z`],
  d: [R + G + S, (x) => left(x) + bar(x + R + G, 0)],
};

/** `{w, h, path}`, oder `{w, h, text}`, wenn der Name Buchstaben hat, die nicht gezeichnet sind. */
export function wordmark(name) {
  if ([...name].every((c) => glyphs[c])) {
    let x = 0, path = '';
    for (const c of name) { const [w, draw] = glyphs[c]; path += draw(x); x += w + 12; }
    return { w: x - 12, h: 141, path };
  }
  const c = document.createElement('canvas').getContext('2d');
  c.font = '900 168px "Segoe UI Black", "Segoe UI", sans-serif';
  return { w: Math.ceil(c.measureText(name).width), h: 180, text: name };
}

const NS = 'http://www.w3.org/2000/svg';
export const svg = (tag, attrs = {}, ...kids) => {
  const e = document.createElementNS(NS, tag);
  for (const k in attrs) e.setAttribute(k, attrs[k]);
  e.append(...kids);
  return e;
};
const shape = (m, attrs) => m.path ? svg('path', { d: m.path, ...attrs })
  : svg('text', { x: 0, y: 140, style: 'font:900 168px "Segoe UI Black","Segoe UI",sans-serif', ...attrs }, m.text);

/** Maske für alles, was durch den Ausschnitt zu sehen ist. */
export function mask(m) {
  const s = svg('svg', { xmlns: NS, viewBox: `0 0 ${m.w} ${m.h}`, preserveAspectRatio: 'none' }, shape(m, {}));
  return `url("data:image/svg+xml,${encodeURIComponent(new XMLSerializer().serializeToString(s))}")`;
}

/** Schnittkante der Scheibe: oben Schatten der Glasdicke, unten eine Lichtkante. */
export function edge(m) {
  const inner = (id, dy, blur, color) => svg('filter', { id, x: '-2%', y: '-4%', width: '104%', height: '108%', 'color-interpolation-filters': 'sRGB' },
    svg('feOffset', { in: 'SourceAlpha', dy, result: 'o' }), svg('feGaussianBlur', { in: 'o', stdDeviation: blur, result: 'b' }),
    svg('feComposite', { in: 'SourceAlpha', in2: 'b', operator: 'out', result: 'c' }),
    svg('feFlood', { 'flood-color': color }), svg('feComposite', { in2: 'c', operator: 'in' }));
  return svg('svg', { class: 'pg-mark-edge', viewBox: `0 0 ${m.w} ${m.h}`, 'aria-hidden': 'true' },
    svg('defs', {}, inner('pg-e1', 3, 2, 'rgb(6 14 26 / .5)'), inner('pg-e2', -1.1, .3, 'rgb(255 255 255 / .75)')),
    shape(m, { filter: 'url(#pg-e1)' }), shape(m, { filter: 'url(#pg-e2)' }));
}
