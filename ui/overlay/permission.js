// Eine Website fragt nach Kamera, Standort und Ähnlichem.
import { icon } from '../bar/icons.js';
import { el } from './dom.js';

export const kinds = { camera: 'camera', microphone: 'mic', location: 'place', notifications: 'bell', clipboard: 'clipboard', downloads: 'download', files: 'file', fonts: 'settings', windows: 'settings', midi: 'settings', sensors: 'settings' };
export function render(root, data, ctx) {
  const { t } = ctx;
  const known = data.what in kinds;
  const keep = el('input', { type: 'checkbox' });
  const answer = (allow) => () => ctx.pick({ allow, remember: keep.checked });
  const deny = el('button', { class: 'o-btn', text: t('ask.deny'), onclick: answer(false) });
  root.replaceChildren(el('div', { class: 'o-pad', role: 'alertdialog', 'aria-labelledby': 'p-title' },
    el('div', { class: 'p-top' }, icon(kinds[data.what] ?? 'settings'), el('h2', { class: 'o-title', id: 'p-title', text: t('ask.title', { host: data.host, what: known ? t(`ask.${data.what}`) : t('ask.other', { what: data.what }) }) })),
    el('label', { class: 'p-check' }, keep, el('span', { text: t('ask.remember') })),
    el('div', { class: 'o-row o-end' }, deny, el('button', { class: 'o-btn', text: t('ask.allow'), onclick: answer(true) }))));
  if (data.focus) deny.focus();
  return {};
}
