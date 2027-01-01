// Der Menüeintrag bleibt auch nach „Später“ erreichbar.
import { call, on } from '../ipc.js';
import { add, t, language } from '../i18n.js';
import * as float from './float.js';
import { state } from './state.js';
import sheet from './update.css' with { type: 'css' };
document.adoptedStyleSheets.push(sheet);

add({
  'up.menu_ready': 'Auf {version} aktualisieren', 'up.menu_ready_hint': 'startet neu', 'up.menu_running': 'Wird aktualisiert …',
  'up.menu_manual': 'Version {version} herunterladen', 'up.menu_back': 'Update hat nicht geklappt', 'up.dot': '{menu}, Update verfügbar', 'up.dot_back': '{menu}, Update hat nicht geklappt',
}, {
  'up.menu_ready': 'Update to {version}', 'up.menu_ready_hint': 'restarts', 'up.menu_running': 'Updating…',
  'up.menu_manual': 'Download version {version}', 'up.menu_back': 'Update failed', 'up.dot': '{menu}, update available', 'up.dot_back': '{menu}, update failed',
});

let now = {};
/** Einträge für das Menü, leer ohne Update. */
export function items() {
  const { phase, version, back } = now;
  // Ohne Version wird Pellucid nur eingerichtet, das ist kein Update.
  const item = phase === 'installing' && version ? { label: t('up.menu_running'), off: true }
    : phase === 'ready' ? { label: t('up.menu_ready', { version }), hint: t('up.menu_ready_hint') }
      : phase === 'manual' ? { label: t('up.menu_manual', { version }) }
        : back ? { label: t('up.menu_back') } : null;
  return item ? [{ id: 'update', icon: now.back && !version ? 'warn' : 'download', ...item }, { sep: true }] : [];
}
export function pick(ctx) {
  if (now.phase === 'ready') call('update.install');
  else ctx.newTab(now.phase === 'manual' ? now.url : 'pellucid:settings');
}
/** Name des Menüknopfs, damit der Punkt auch ohne Augen auffällt. */
export function label() {
  const menu = t('bar.menu');
  return items().length ? t(now.back && !now.version ? 'up.dot_back' : 'up.dot', { menu }) : menu;
}
export function start(show) {
  let announced = '', timer;
  const prompt = () => {
    const { phase, version, notes } = now;
    if (phase !== 'ready' || !version || announced === version || state.private) return;
    if (!state.settings.setup_done || !state.focused || state.win.fullscreen || state.win.page_fullscreen ||
        float.occupied() || document.querySelector('dialog[open], input:focus, textarea:focus, [contenteditable]:focus')) {
      timer = setTimeout(prompt, 15000);
      return;
    }
    announced = version;
    float.open('upgrade', {
      at: document.getElementById('menu'), align: 'end', w: Math.min(380, innerWidth - 16), h: 370,
      data: { version, notes: notes?.[language()] || notes?.en || '' },
      onPick: ({ install }) => {
        if (install && now.phase === 'ready' && now.version === version) call('update.install');
      },
    });
  };
  const draw = (d) => {
    now = d;
    show(items().length > 0);
    clearTimeout(timer);
    if (d.phase === 'ready') timer = setTimeout(prompt, 1000);
    else if (float.showing('upgrade')) float.close();
  };
  on('update', draw);
  call('update.status').then(draw, () => {});
}
