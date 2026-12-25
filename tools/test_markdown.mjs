// Prüft den Markdown-Leser des Assistenten: node tools/test_markdown.mjs
import assert from 'node:assert/strict';

// So viel DOM, wie der Leser braucht. innerHTML gibt es hier nicht: Wer es setzt, fällt auf.
class Node_ {
  constructor(tag) { this.tag = tag; this.kids = []; this.attrs = {}; this.on = {}; this.classList = { add() {} }; }
  set innerHTML(_) { throw new Error('innerHTML ist verboten'); }
  append(...n) { for (const k of n) { if (k instanceof Node_) k.parent = this; this.kids.push(k); } }
  appendChild(n) { this.append(n); return n; }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  addEventListener(k, f) { this.on[k] = f; }
  get children() { return this.kids.filter((k) => k instanceof Node_); }
  get lastChild() { return this.kids.at(-1); }
  get textContent() { return this.kids.map((k) => (k instanceof Node_ ? k.textContent : k)).join(''); }
  set textContent(v) { this.kids = [String(v)]; }
  remove() { this.parent.kids.splice(this.parent.kids.indexOf(this), 1); }
  replaceWith(n) { n.parent = this.parent; this.parent.kids[this.parent.kids.indexOf(this)] = n; }
}
globalThis.document = { createElement: (t) => new Node_(t), createElementNS: (_, t) => new Node_(t) };

const { stream, inline, blocks, withoutCites } = await import('../ui/assistant/markdown.js');

const opened = [];
const hooks = { t: (k, v) => (v ? `${k}:${v.name}` : k), link: (u) => opened.push(u), cite: (tab, quote) => { const n = new Node_('button'); n.cite = { tab, quote }; return n; } };
const all = (n) => [n, ...n.children.flatMap(all)];
/** Zeichnet auf einmal und Stück für Stück. Beides muss dasselbe ergeben. */
function draw(text, size = 1) {
  const root = new Node_('div'), d = stream(root, hooks);
  for (let i = size; i < text.length; i += size) d(text.slice(0, i), true);
  d(text, false);
  const once = new Node_('div');
  stream(once, hooks)(text, false);
  assert.equal(shape(root), shape(once), `Strom weicht ab (Stück ${size})`);
  return root;
}
const shape = (n) => (n instanceof Node_ ? `<${n.tag}${n.cite ? JSON.stringify(n.cite) : ''}>${n.kids.filter((k) => k !== '').map(shape).join('')}</>` : n).replace(/<p><\/>/g, '');
const tags = (n) => new Set(all(n).map((x) => x.tag));

const SAFE = new Set(['div', 'p', 'br', 'hr', 'ul', 'ol', 'li', 'strong', 'em', 'del', 'code', 'pre', 'span', 'a', 'button', 'svg', 'path', 'blockquote', 'table', 'thead', 'tbody', 'tr', 'th', 'td', 'h3', 'h4', 'h5', 'h6']);
const attacks = [
  '<img src=x onerror=alert(1)><script>alert(1)</script>',
  '[klick](javascript:alert(1)) [x](data:text/html,<script>1</script>) [y](JaVaScRiPt:alert(1)) [z](pellucid:settings)',
  '![spion](https://boese.example/p.png?daten=geheim)',
  '[a](https://ok.example/" onmouseover="alert(1))',
  '`<b>`\n\n```"><img src=x>\n<script>\n```',
  '| <iframe src=x> | b |\n|---|---|\n| [q](vbscript:x) | <svg onload=x> |',
  '[[tab:2|<img src=x onerror=alert(1)>]]',
  '<javascript:alert(1)> <https://ok.example/>',
];
for (const a of attacks) {
  const nodes = all(draw(a));
  for (const n of nodes) {
    assert.ok(SAFE.has(n.tag), `Unerwarteter Knoten <${n.tag}> aus ${a}`);
    for (const k of Object.keys(n.attrs)) assert.ok(!['href', 'src', 'style', 'srcdoc'].includes(k) && !k.startsWith('on'), `Attribut ${k}`);
    if (n.tag === 'a') { n.on.click({ preventDefault() {} }); assert.match(opened.at(-1), /^https?:\/\//); }
  }
}
assert.ok(draw(attacks[0]).textContent.includes('<script>alert(1)</script>'), 'HTML bleibt sichtbarer Text');
assert.ok(!tags(draw(attacks[2])).has('img'), 'Bilder werden nie geladen');
// Das echte Ziel steht immer da, auch wenn die Beschriftung lügt.
assert.ok(draw('[bank.at](https://bank.at@boese.example/x)').textContent.includes('boese.example'));

// Zitate: ganz, zerteilt, in Tabelle und Aufzählung, mit Klammern, nie geschlossen.
const cites = (n) => all(n).filter((x) => x.cite).map((x) => x.cite);
const text = 'Glas ist fest. [[tab:2|eine Stelle [1]]] Dann.\n\n- a [[tab:3|b | c]]\n\n| x | y |\n|---|---|\n| [[tab:2|p | q]] | 1 |\n';
for (const size of [1, 2, 3, 7, 50]) assert.deepEqual(cites(draw(text, size)), [{ tab: 2, quote: 'eine Stelle [1]' }, { tab: 3, quote: 'b | c' }, { tab: 2, quote: 'p | q' }]);
for (let i = 1; i < text.length; i++) {
  const root = new Node_('div');
  stream(root, hooks)(text.slice(0, i), true);
  assert.ok(!root.textContent.includes('[[') && !root.textContent.includes('tab:'), `Halbe Marke sichtbar: ${root.textContent}`);
}
assert.equal(draw('Vorher [[tab:2|nie zu und weiter').textContent, 'Vorher nie zu und weiter');
assert.equal(withoutCites('Fest. [[tab:2|x [1]]] Weiter'), 'Fest. Weiter');

// Aufbau
assert.deepEqual([...tags(draw('# T\n\nA **b** *c* ~~d~~\n\n1. x\n2. y\n   - z\n\n> q\n\n---'))].sort(), ['blockquote', 'del', 'div', 'em', 'h3', 'hr', 'li', 'ol', 'p', 'strong', 'ul']);
draw('```js\nconst a = `x`;\n\n# kein Titel\n```\nEnde', 1);
draw('1. eins\n\n   Absatz\n\n2. zwei\n\nText mit 2 * 3 * 4 und snake_case_name und **offen', 1);
assert.equal(draw('2 * 3 * 4 und snake_case_name').textContent, '2 * 3 * 4 und snake_case_name');
assert.equal(all(draw('siehe https://a.example/x_(y). Ende')).find((n) => n.tag === 'a').attrs.title, 'https://a.example/x_(y)');

// Bösartig lange Eingaben dürfen die Oberfläche nicht anhalten.
for (const s of ['*a '.repeat(2e4), '**a'.repeat(2e4), '['.repeat(4e4), '[[tab:1|'.repeat(1e4), '> '.repeat(2e4) + 'x', '`'.repeat(3e4) + 'a', '_a_'.repeat(1e4), '- '.repeat(1e4), '![a]('.repeat(1e4), '|'.repeat(2e4) + '\n|-|']) {
  const start = performance.now();
  stream(new Node_('div'), hooks)(s, true);
  stream(new Node_('div'), hooks)(s, false);
  assert.ok(performance.now() - start < 1500, `Zu langsam: ${s.slice(0, 12)} ${Math.round(performance.now() - start)} ms`);
}
assert.ok(inline('x').length === 1 && blocks('').length === 0);
console.log('Markdown: alles in Ordnung');
