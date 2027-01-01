import { language } from '../i18n.js';
import { el } from './dom.js';

export function render(root, { version, notes }, ctx) {
  const de = language() === 'de';
  const later = el('button', { class: 'o-btn', text: de ? 'Später' : 'Later', onclick: ctx.hide });
  const install = el('button', { class: 'o-btn main', text: de ? 'Jetzt aktualisieren' : 'Update now',
    onclick: () => { install.disabled = true; ctx.pick({ install: true }); } });
  root.replaceChildren(el('section', { class: 'o-pad d-box', role: 'dialog', 'aria-labelledby': 'update-title' },
    el('h2', { id: 'update-title', class: 'o-title', text: de ? 'Pellucid ' + version + ' ist bereit' : 'Pellucid ' + version + ' is ready' }),
    notes && el('p', { class: 'd-text', tabindex: '0', text: notes }),
    el('p', { class: 'o-note', text: de ? 'Pellucid startet neu. Speichere vorher offene Arbeiten.' : 'Pellucid will restart. Save your work first.' }),
    el('div', { class: 'o-row o-end d-act' }, later, install)));
  later.focus();
  return {};
}
