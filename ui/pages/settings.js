// Einstellungen: eine Seite, durchsuchbar, jede Änderung gilt sofort.
import sheet from './settings.css' with { type: 'css' };
import './settings-texts.js';
import { h, icon, style, toggle, select, choice, busy, toast, empty, num, locale } from './kit.js';
import { importer } from './import.js';
import { clear } from './clear.js';
import { save, enginePick, defaultBrowser, state as line } from './rows.js';
import { updates } from './update.js';
import { extras } from './settings-extras.js';
import { percent, setLanguage } from '../i18n.js';
style(sheet);

export function render(root, ctx) {
  const { state, call, t } = ctx;
  let query = '';
  root.classList.add('pg-doc');

  /** Speichert und sagt Bescheid, wenn es nicht ging; das Bedienelement springt dann zurück. */
  const set = (key, value, undo) => save(ctx, key, value).catch((e) => { undo?.(); toast(ctx, t('pg.error', { why: e.message })); });
  const notePrefix = 'setting-note-' + ctx.state.active + '-';
  let nextNote = 0;
  const row = (id, control, { wide, words = '' } = {}) => {
    const note = notePrefix + ++nextNote;
    const field = control.matches('select,input,button') ? control : control.querySelector('select');
    if (field) field.setAttribute('aria-describedby', note);
    return h(`div.pg-row${wide ? '.wide' : ''}`, { 'data-id': id, 'data-find': `${t(`set.${id}`)} ${t(`set.${id}_text`)} ${words}`.toLowerCase() },
      h('div.pg-row-text', {}, h('h3', {}, t(`set.${id}`)), h('p.pg-note', { id: note }, t(`set.${id}_text`))), control);
  };
  const flip = (id, key, fallback = true, words = '') => row(id, toggle(t(`set.${id}`), state.settings[key] ?? fallback, (on, el) => set(key, on, () => { el.checked = !on; })), { words });

  /** Im privaten Fenster fehlt, was hier nichts bewirkt oder nur zum normalen gehört. */
  function groups() {
    const all = everything();
    if (!state.private) return all;
    const not = ['restore', 'default', 'import', 'theme', 'tint', 'clear', 'variant', 'passwords'].map((id) => t(`set.${id}`));
    return all.map(([id, rows]) => [id, rows.filter((r) => r && !not.includes(r.querySelector('h3')?.textContent))]).filter(([id, rows]) => id !== 'ai' && rows.length);
  }
  function everything() {
    const s = state.settings;
    return [
      ['general', [
        flip('restore', 'restore'),
        row('search', enginePick(ctx), { wide: true, words: 'google duckduckgo bing brave ecosia startpage' }),
        flip('suggest', 'search_suggest'),
        row('default', defaultBrowser(ctx), { words: 'windows standard default' }),
        folder(),
        flip('ask', 'download_ask', false, 'speichern unter download herunterladen save as'),
        row('import', importer(ctx), { wide: true, words: 'chrome edge firefox comet brave opera vivaldi arc safari zephium lesezeichen bookmarks verlauf history import datei file html passwort password umziehen' }),
        row('language', select(t('set.language'), [['auto', t('set.language_auto')], ['de', 'Deutsch'], ['en', 'English']], s.language, async (v) => {
          await set('language', v); setLanguage(v, state.language); draw(); root.querySelector('[data-id="language"] select')?.focus();
        }), { words: 'sprache language deutsch english' }),
      ]],
      ['look', [
        row('theme', choice(t('set.theme'), [['auto', t('set.theme_auto')], ['light', t('set.theme_light')], ['dark', t('set.theme_dark')]], s.theme, (v) => set('theme', v, draw)), { words: 'dark mode dunkel hell light nacht' }),
        flip('tint', 'tint'),
        flip('bar', 'bookmark_bar', false),
        flip('sidebar', 'tab_sidebar', false, 'vertical tabs vertikal seitenleiste sidebar'),
      ]],
      ['access', [
        row('ui_zoom', select(t('set.ui_zoom'), [100, 110, 125, 150, 175, 200].map((n) => [n, percent(n)]), s.ui_zoom ?? 100, (v) => set('ui_zoom', Number(v), draw)), { words: 'zoom skalierung schriftgröße text size scale font' }),
        flip('reduce_motion', 'reduce_motion', false, 'animation'),
        flip('opaque', 'opaque', false, 'glas glass contrast kontrast'),
      ]],
      ['guard', [
        flip('shield', 'shield'),
        lists(),
        flip('passwords', 'save_passwords', true, 'passwort kennwort password formular adresse autofill ausfüllen speichern save'),
        row('clear', h('button.pg-btn', { onclick: () => clear(ctx) }, t('set.clear_go')), { words: 'cookies cache verlauf history passwort password berechtigungen kamera permissions löschen delete' }),
      ]],
      ['tabs', [
        flip('mini', 'mini_player'),
        row('performance', h('button.pg-btn', { onclick: () => ctx.newTab('pellucid:performance') }, t('tab.performance')), { words: 'task manager ram speicher memory' }),
        row('sleep', select(t('set.sleep'), [[0, t('set.sleep_never')], [15, t('set.minutes', { n: 15 })], [30, t('set.minutes', { n: 30 })], [60, t('set.hour')]], s.sleep_minutes ?? 30, (v) => set('sleep_minutes', Number(v), draw)), { words: 'ram speicher memory' }),
      ]],
      ['extras', extras(ctx, flip)],
      ['ai', [
        row('variant', choice(t('set.variant'), [['lite', 'Lite'], ['ai', t('setup.ai')]], s.variant, (v) => set('variant', v).then(draw)), { words: 'ki ai lite claude openai ollama assistent assistant' }),
        s.variant === 'ai' && more(),
      ]],
      ['about', [h('div.pg-about', { 'data-find': `${t('set.about')} version lizenz license ${state.brand}`.toLowerCase() },
        h('p.pg-about-name', {}, h('img', { src: '/logo.svg', alt: '', width: 32, height: 32 }), h('span', {}, h('strong', {}, state.brand), ` ${state.version}`)), h('p.pg-note.pg-text', {}, t('set.about_text')),
        h('details', {}, h('summary.pg-note', {}, t('set.about_more')), h('p.pg-note.pg-text', {}, t('set.about_tech'))),
        h('p', {}, h('button.pg-btn', { onclick: () => ctx.newTab('pellucid:support') }, t('tab.support'))),
        h('p', {}, h('button.pg-btn', { onclick: () => ctx.go('pellucid:licenses') }, t('licenses.title')))), ...(state.private ? [] : updates(ctx))]],
    ];
  }

  /** Der KI-Teil liegt in einer eigenen Datei und wird in Lite nicht geladen. */
  function more() {
    const el = h('div', { 'data-find': 'ki ai anbieter provider modell model schlüssel key kurzbefehle commands claude openai codex ollama lm studio' });
    import('./settings-ai.js').then((m) => el.isConnected && el.append(...m.rows(ctx)), (e) => el.append(line('bad', t('pg.error', { why: e.message }))));
    return el;
  }

  /** Zeigt den Ordner selbst statt einer Beschreibung. */
  function folder() {
    const at = h('p.pg-note.pg-path', {}, '\u00a0');
    call('download.dir').then((dir) => {
      at.textContent = dir;
      // Bei einem Netzlaufwerk ohne Antwort dauert das eine Weile.
      call('download.away').then((to) => { if (to) at.after(line('bad', t('set.downloads_away', { dir: to }))); }, () => {});
    }, () => { at.textContent = t('set.downloads_text'); });
    const again = () => { draw(); [...root.querySelectorAll('[data-id="downloads"] button')].at(-1)?.focus(); };
    const pick = h('button.pg-btn', { onclick: () => busy(pick, t('set.downloads_wait'), () => call('download.choose')).then((all) => { if (all) { state.settings = all; again(); } }, (e) => toast(ctx, t('pg.error', { why: e.message }))) }, t('set.downloads_go'));
    const el = row('downloads', h('div.pg-act', {}, state.settings.download_dir && h('button.pg-btn', { onclick: () => set('download_dir', '').then(again) }, t('set.downloads_reset')), pick), { words: 'ordner speicherort herunterladen folder location save' });
    el.dataset.id = 'downloads';
    at.id = el.querySelector('.pg-note').id;
    el.querySelector('.pg-note').replaceWith(at);
    return el;
  }

  function lists() {
    const text = h('p.pg-note', {}, ' ');
    const btn = h('button.pg-btn', { onclick: () => busy(btn, t('set.lists_running'), () => call('shield.update')).then((r) => { toast(ctx, t(r?.changed ? 'set.lists_new' : 'set.lists_same')); look(); }, (e) => toast(ctx, t('pg.error', { why: e.message }))) }, t('set.lists_go'));
    const look = () => call('shield.info').then((i) => {
      text.textContent = i?.updated ? t('set.lists_when', { when: new Date(i.updated).toLocaleString(locale(), { dateStyle: 'long', timeStyle: 'short' }), n: num(i.total) }) : t('set.lists_text');
    }).catch(() => { text.textContent = t('set.lists_text'); });
    look();
    return h('div.pg-row', { 'data-find': `${t('set.lists')} filter easylist update`.toLowerCase() }, h('div.pg-row-text', {}, h('h3', {}, t('set.lists')), text), btn);
  }

  const body = h('div.pg-doc-in');
  function draw() {
    const at = root.scrollTop;
    const find = h('input.pg-input', { type: 'search', value: query, placeholder: t('set.find'), 'aria-label': t('set.find'), oninput: (e) => { query = e.target.value; filter(); } });
    body.replaceChildren(
      h('header.pg-head', {}, h('div', {}, h('h1', {}, t('set.title')), h('p.pg-note', {}, t(state.private ? 'private.settings' : 'set.title_text'))), h('div.pg-find', {}, icon('search'), find)),
      ...groups().map(([id, rows]) => h('section.pg-group', { 'aria-labelledby': `pg-g-${id}` }, h('h2', { id: `pg-g-${id}` }, t(`set.${id}`)), h('div.pg-rows', {}, rows))),
      h('div.pg-nothing', { role: 'status' }));
    filter();
    root.scrollTop = at;
  }
  function filter() {
    const q = query.trim().toLowerCase();
    let any = false;
    for (const g of body.querySelectorAll('.pg-group')) {
      const whole = g.querySelector('h2').textContent.toLowerCase().includes(q);
      let some = false;
      for (const r of g.querySelectorAll('[data-find]')) { const hit = whole || r.dataset.find.includes(q); r.hidden = !hit; some ||= hit; }
      g.hidden = !some; any ||= some;
    }
    body.querySelector('.pg-nothing').replaceChildren(...(any ? [] : [empty('search', t('pg.none'), t('pg.none_text', { q: query.trim() }))]));
  }
  root.append(body);
  draw();
  /** Bringt die Zeile aus der Schnellsuche in die Mitte. Teile der KI laden etwas später, darum mehrere Versuche. */
  const jump = (tries = 20) => {
    if (!state.row || !body.isConnected) return;
    const row = [...body.querySelectorAll('.pg-row h3')].find((x) => x.textContent === state.row)?.closest('.pg-row');
    if (!row) { if (tries) setTimeout(jump, 50, tries - 1); else state.row = ''; return; }
    state.row = '';
    if (query) { query = ''; body.querySelector('.pg-find input').value = ''; filter(); }
    row.scrollIntoView({ block: 'center' });
    row.querySelector('button, input, select, textarea')?.focus({ preventScroll: true });
    row.classList.remove('pg-here'); void row.offsetWidth; row.classList.add('pg-here');
  };
  ctx.on('settings.row', () => jump());
  jump();
}
