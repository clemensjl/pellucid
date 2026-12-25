// Kurzer Hinweis, der von selbst geht.
import { el } from './dom.js';
let timer = 0;
export function render(root, data, ctx) {
  root.replaceChildren(el('div', { class: 'f-hint', role: 'status', text: data.text }));
  clearTimeout(timer);
  timer = setTimeout(ctx.hide, 2600);
  return { h: 44 };
}
export function leave() { clearTimeout(timer); }
