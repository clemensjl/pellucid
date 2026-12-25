// Lizenztexte von allem, was in der exe steckt. Die Datei schreibt tools/lizenzen.py.
import sheet from './settings.css' with { type: 'css' };
import { h, style } from './kit.js';
style(sheet);

export function render(root, ctx) {
  const { t } = ctx;
  root.classList.add('pg-doc');
  const text = h('pre.pg-text.pg-legal', { tabindex: '0', 'aria-label': t('licenses.title') });
  root.append(h('div.pg-doc-in', {}, h('header.pg-head', {}, h('h1', {}, t('licenses.title'))), h('p.pg-note.pg-text', {}, t('licenses.note')), text));
  fetch('/licenses.txt').then((r) => r.text()).then((s) => { text.textContent = s; }, (e) => { text.textContent = t('pg.error', { why: e.message }); });
}
