// Eine Website während des Setups: Es tritt zur Seite und bleibt oben als Leiste mit der echten Adresse stehen.
// Regel statt Einzelfälle: Das Setup verdeckt nur den Tab, in dem es begonnen hat. Steht ein anderer vorn, ist er zu sehen.
import { h } from '../pages/kit.js';
import { icon } from '../bar/icons.js';

const HEIGHT = 90; // wie Tabs und Adressleiste, damit danach nichts springt

export function aside(root, page, ctx) {
  const { t, state, call } = ctx;
  let home = state.active, login = null, bar = null;
  const main = document.getElementById('main');

  function draw() {
    if (!state.tabs.some((x) => x.id === home)) home = state.active;
    const tab = state.tabs.find((x) => x.id === state.active);
    if (!tab || tab.id === home) return back();
    const first = !bar;
    if (first) {
      bar = h('div.pg-aside', { role: 'region' });
      root.append(bar);
      page.hidden = true;
      // Lädt die Website nicht, steht dort eine eigene Seite mit „Nochmal“.
      main.inert = false;
      ctx.cover(HEIGHT);
    }
    const text = t(login ? 'setup.aside_gpt' : 'setup.aside'), label = t(login ? 'setup.aside_cancel' : 'setup.aside_back');
    bar.setAttribute('aria-label', text);
    if (first || bar.dataset.text !== text) {
      bar.dataset.text = text;
      bar.replaceChildren(h('p', { role: 'status' }, text), h('div.pg-aside-row', {}, h('div.pg-aside-url'), h('button.pg-btn', { onclick: () => call(...(login ? ['ai.sign_in_cancel'] : ['tab.select', { id: home }])) }, label)));
    }
    address(bar.querySelector('.pg-aside-url'), tab);
  }
  /** Der Name der Website bleibt immer lesbar, gekürzt wird davor und dahinter. */
  function address(el, tab) {
    let host = '', rest = tab.url;
    try { const u = new URL(tab.url); host = u.host; rest = u.pathname + u.search; } catch { /* eigene Seite */ }
    el.title = tab.url;
    const bad = tab.safety && tab.safety !== 'secure';
    el.replaceChildren(icon(bad ? 'lockoff' : tab.safety ? 'lock' : 'globe'), ...(bad ? [h('span.pg-aside-open', {}, t('addr.insecure'))] : []), h('strong', {}, h('span', {}, host)), h('span', {}, rest === '/' ? '' : rest));
  }
  function back() {
    if (!bar) return;
    bar.remove(); bar = null;
    page.hidden = false; main.inert = true;
    ctx.cover(0);
    call('app.focus', { to: 'bar' });
    page.querySelector('#pg-setup-title')?.focus({ preventScroll: true });
  }
  const offs = [ctx.on('tabs', draw), ctx.on('tab', draw), ctx.on('ai.sign_in', (d) => { login = d.tab; draw(); })];
  draw();
  return () => offs.forEach((f) => f());
}
