// Blockierte Fenster, einzeln nachholbar.
import { el } from './dom.js';

export function render(root, data, ctx) {
  const { t } = ctx;
  root.replaceChildren(el('div', { class: 'o-pad' },
    el('h2', { class: 'o-title', text: t('pop.title', { host: data.host }) }),
    el('p', { class: 'o-note', text: t('pop.note') }),
    ...data.urls.map((url) => el('div', { class: 'u-row' }, el('span', { text: url.replace(/^https?:\/\//, ''), title: url }), el('button', { class: 'o-btn', text: t('pop.open'), onclick: () => ctx.pick({ url }) })))));
  root.querySelector('button')?.focus();
  return {};
}
