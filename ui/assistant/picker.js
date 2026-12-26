// Fußzeile: wohin die Fragen gehen, und der Wechsel von Anbieter und Modell.
import { el, icon, plain, hostOf } from './dom.js';
import { inWords } from '../error-words.js';

export const USAGE = 'https://chatgpt.com/settings/usage';

const LOCAL = ['ollama', 'lmstudio'];
export const isLocal = (id) => LOCAL.includes(id);
export const providerName = (p) => p?.name ?? '';

export function createPicker(ctx, { close, settings, changed }) {
  const { call, t } = ctx;
  let providers = null, models = [], from = '', problem = '';
  const ai = () => ctx.settings.ai ?? {};
  const chosen = () => providers?.find((p) => p.id === ai().provider);

  const label = el('span', { class: 'as-foot-text' });
  const button = el('button', { type: 'button', class: 'as-foot', title: t('as.switch'), 'aria-haspopup': 'dialog', 'aria-expanded': 'false', onclick: () => (panel.hidden ? show() : hide(true)) }, label, icon('chevron'));
  const panel = el('div', { class: 'as-picker', role: 'dialog', 'aria-label': t('as.switch'), hidden: true });

  function draw() {
    const p = chosen();
    const model = ai().model;
    if (!providers) label.textContent = '\u00a0';
    else if (!p) label.textContent = t('as.no_provider');
    else {
      let who = providerName(p);
      if (p.id === 'compatible' && hostOf(ai().base_url)) who = hostOf(ai().base_url);
      if (model) who += `, ${models.find((m) => m.id === model)?.name ?? model}`;
      label.textContent = p.id === 'codex' ? t('as.plan', { name: who }) : t(isLocal(p.id) ? 'as.local' : 'as.to', { name: who });
    }
    if (!panel.hidden) fill();
  }
  async function refresh() {
    try { providers = inWords(await call('ai.providers')); } catch { providers ??= []; }
    draw();
    changed();
    loadModels();
  }
  async function loadModels() {
    const p = chosen();
    if (p?.state !== 'ready') { models = []; from = ''; return draw(); }
    if (from === p.id && models.length) return;
    const id = from = p.id;
    models = []; problem = '';
    let list = [];
    try { list = await call('ai.models', { provider: id }); } catch (e) { problem = e.message; }
    if (from !== id) return;
    models = list ?? [];
    if (!models.length && !problem) problem = t('as.no_models');
    draw();
  }
  async function set(change) {
    ctx.settings = await call('settings.set', { key: 'ai', value: { ...ai(), ...change } });
    draw();
  }

  const option = (text, side, on, pick) => el('button', { type: 'button', class: 'as-item', role: 'radio', 'aria-checked': String(on), onclick: pick },
    el('span', { class: 'as-item-text', text }), el('span', { class: 'as-item-side', text: side }), on && icon('check'));
  let query = '';
  function fill() {
    const at = panel.contains(document.activeElement) ? document.activeElement.dataset.key : null;
    const scroll = panel.querySelector('.as-models')?.scrollTop ?? 0;
    const p = chosen();
    const keyed = (node, key) => { node.dataset.key = key; return node; };
    const who = el('div', { class: 'as-list', role: 'radiogroup', 'aria-label': t('as.provider') }, ...(providers ?? []).map((x) => {
      const ready = x.state === 'ready';
      const node = keyed(option(providerName(x), ready ? '' : t(`as.state.${x.state}`), x.id === p?.id, async () => {
        if (!ready) { hide(); return settings(); }
        await set({ provider: x.id, model: x.id === ai().provider ? ai().model : '' });
        changed();
        loadModels();
      }), `p:${x.id}`);
      node.toggleAttribute('data-off', !ready);
      return node;
    }));
    const hits = models.filter((m) => plain(`${m.name} ${m.id}`).includes(plain(query)));
    const search = models.length > 10 && keyed(el('input', { class: 'as-search', type: 'search', 'aria-label': t('as.model_search'), placeholder: t('as.model_search') }), 'search');
    if (search) { search.value = query; search.addEventListener('input', () => { query = search.value; fill(); }); }
    const list = el('div', { class: 'as-list as-models', role: 'radiogroup', 'aria-label': t('as.model') },
      !query && keyed(option(t('as.default_model'), '', !ai().model, () => set({ model: '' })), 'm:'),
      ...hits.slice(0, 200).map((m) => keyed(option(m.name || m.id, '', m.id === ai().model, () => set({ model: m.id })), `m:${m.id}`)),
      (problem || (query && !hits.length)) && el('p', { class: 'as-none', text: problem || t('as.no_models') }));
    panel.replaceChildren(el('h3', { text: t('as.provider') }), who, ...(p?.state === 'ready' ? [el('h3', { text: t('as.model') }), ...(search ? [search] : []), list] : []),
      ...(p?.id === 'codex' && p.state === 'ready' ? [el('button', { type: 'button', class: 'as-quiet as-manage', text: t('as.usage'), onclick: () => { hide(); ctx.newTab(USAGE); } })] : []),
      el('button', { type: 'button', class: 'as-quiet as-manage', text: t('as.manage'), onclick: () => { hide(); settings(); } }));
    list.scrollTop = scroll;
    if (at) [...panel.querySelectorAll('[data-key]')].find((n) => n.dataset.key === at)?.focus();
  }
  // Pfeiltasten in den beiden Listen
  panel.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    const all = [...panel.querySelectorAll('.as-item')], i = all.indexOf(document.activeElement);
    e.preventDefault();
    all[(i + (e.key === 'ArrowDown' ? 1 : all.length - 1)) % all.length]?.focus();
  });
  function show() {
    query = '';
    panel.hidden = false;
    button.setAttribute('aria-expanded', 'true');
    fill();
    (panel.querySelector('[aria-checked="true"]') ?? panel.querySelector('button'))?.focus();
    refresh();
  }
  function hide(back) {
    if (panel.hidden) return;
    panel.hidden = true;
    button.setAttribute('aria-expanded', 'false');
    if (back) close();
  }
  document.addEventListener('pointerdown', (e) => { if (!panel.hidden && !panel.contains(e.target) && !button.contains(e.target)) hide(); });
  panel.addEventListener('focusout', (e) => { if (e.relatedTarget && !panel.contains(e.relatedTarget) && e.relatedTarget !== button) hide(); });

  return {
    foot: button, panel, draw, refresh, show, hide,
    visible: () => !panel.hidden,
    provider: chosen,
    /** Anbieter, der noch eingerichtet werden muss. `{}`: gar keiner gewählt. */
    missing: () => {
      if (!providers) return null;
      const p = chosen();
      return !p ? {} : ['no_key', 'missing', 'signed_out'].includes(p.state) ? p : null;
    },
    /** Wohin eine Anfrage ginge. Fragt beim ersten Mal nach, die Spalte muss dafür nicht offen sein. */
    target: async () => { if (!providers) await refresh(); const p = chosen(); return p ? { name: providerName(p), local: isLocal(p.id) } : null; },
  };
}
