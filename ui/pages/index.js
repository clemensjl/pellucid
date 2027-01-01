// Interne Seiten. Die Startseite ist fest dabei, weil sie das erste Bild ist; alles andere lädt bei Bedarf.
import './texts.js';
import { h, flush, empty } from './kit.js';
import * as start from './start.js';

const pages = {
  performance: () => import('./performance.js'),
  support: () => import('./support.js'),
  settings: () => import('./settings.js'),
  history: () => import('./history.js'),
  bookmarks: () => import('./bookmarks.js'),
  extensions: () => import('./extensions.js'),
  downloads: () => import('./downloads.js'),
  licenses: () => import('./licenses.js'),
  failed: () => import('./failed.js'),
};

/** Zeichnet `url` in `main` und gibt eine Aufräumfunktion zurück. */
export function show(main, url, ctx) {
  const name = url.replace(/^pellucid:/, '').split(/[/?#]/)[0];
  const root = document.createElement('div');
  root.className = 'pg';
  if (getComputedStyle(main).position === 'static') main.style.position = 'relative';
  main.replaceChildren(root);
  const offs = [];
  // Wer sich hier anmeldet, wird beim Verlassen abgemeldet.
  const own = { ...ctx, state: ctx.state, on: (e, f) => { const off = ctx.on(e, f); if (off) offs.push(off); return off; }, end: (f) => offs.push(f) };
  let gone = false;
  if (ctx.state.private && name === 'extensions') { root.classList.add('pg-doc'); root.append(empty('puzzle', ctx.t('private.no_ext'), ctx.t('private.no_ext_text'))); } else if (pages[name]) pages[name]().then((m) => { if (!gone) m.render(root, own); }).catch((e) => { if (!gone) root.append(h('p.pg-state.bad', { role: 'alert', style: 'padding:40px' }, ctx.t('pg.error', { why: e.message }))); throw e; });
  else start.render(root, own);
  return () => { gone = true; flush(); offs.forEach((f) => f()); root.remove(); };
}
