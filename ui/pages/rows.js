// Zeilen, die Setup und Einstellungen gemeinsam haben.
import { h, icon } from './kit.js';
import { engines, engineIcon } from './engines.js';

export async function save(ctx, key, value) {
  const all = await ctx.call('settings.set', { key, value });
  ctx.state.settings = all ?? { ...ctx.state.settings, [key]: value };
}

export function state(kind, text) {
  return h(`p.pg-state${kind ? '.' + kind : ''}`, {}, kind && icon(kind === 'good' ? 'check' : 'warn'), h('span', {}, text));
}

export function enginePick(ctx) {
  const el = h('div.pg-engines', { role: 'radiogroup', 'aria-label': ctx.t('set.search') }, Object.entries(engines).map(([id, [name]]) => h('label', {},
    h('input', { type: 'radio', name: 'pg-engine', value: id, checked: id === ctx.state.settings.search, onchange: () => save(ctx, 'search', id) }), engineIcon(id), h('span', {}, name))));
  // Auch eine Übernahme aus einem anderen Browser kann die Wahl ändern.
  ctx.on('settings', (s) => { for (const e of el.querySelectorAll('input')) e.checked = e.value === s.search; });
  return el;
}

/** Zeigt, ob Pellucid Standardbrowser ist, und prüft beim Zurückkommen aus Windows neu. */
export function defaultBrowser(ctx) {
  const { call, t } = ctx, el = h('div.pg-default', { role: 'status' });
  const btn = h('button.pg-btn', { onclick: () => call('app.default_browser').catch((e) => el.replaceChildren(state('bad', t('pg.error', { why: e.message })), btn)) }, t('set.default_open'));
  const look = () => call('app.is_default').then((yes) => el.replaceChildren(yes ? state('good', t('set.default_yes')) : btn), () => el.replaceChildren(btn));
  el.append(btn);
  look();
  addEventListener('focus', look);
  const off = ctx.on('focus', (on) => on && look());
  (ctx.end ?? (() => {}))(() => { removeEventListener('focus', look); off?.(); });
  return el;
}
