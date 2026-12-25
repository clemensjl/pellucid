// Umzug aus anderen Browsern: dieselbe Liste im Setup und in den Einstellungen.
import sheet from './import.css' with { type: 'css' };
import './import-texts.js';
import { h, icon, style, busy, num } from './kit.js';
import { state as line } from './rows.js';
import { engineName } from './engines.js';
import { on } from '../ipc.js';
style(sheet);

// Eine Übernahme läuft in der App weiter, auch wenn die Seite wechselt. Darum liegt ihr Stand hier und nicht in der Liste.
let job = null;
const results = new Map(), lists = new Set();
on('import.progress', (p) => { if (job?.id === p.id) { Object.assign(job, p); lists.forEach((l) => l.progress()); } });

function count(t, r, what) {
  const part = (key, n) => t(n === 1 ? `import.${key}_one` : `import.${key}`, { n: num(n) });
  return [what.includes('bookmarks') && part('bookmarks', r.bookmarks), what.includes('history') && part('history', r.history)].filter(Boolean).join(', ');
}
const reason = (t, code) => { const text = t(`import.why_${code}`); return text.startsWith('import.') ? t('import.why_other', { why: code }) : text; };

/** Ergebnis als Zeilen: was da ist, was fehlt und warum. */
function outcome(t, { r, error, what }) {
  if (error) return [line(error === 'cancelled' ? '' : 'bad', reason(t, error))];
  const done = r.bookmarks + r.history, fresh = r.new_bookmarks + r.new_history;
  const text = [done ? t(fresh ? 'import.done' : 'import.same', { what: count(t, r, what) }) : !r.missing.length && !r.search && t('import.nothing'),
    r.capped && t('import.capped', { n: num(r.history) }), r.search && t('import.search_done', { name: engineName(r.search) })].filter(Boolean).join(' ');
  return [text && line(done || r.search ? 'good' : '', text), ...r.missing.map((m) => line('bad', `${t(`import.no_${m.what}`)} ${reason(t, m.why)}`))].filter(Boolean);
}

/**
 * Die Liste. `open` klappt den ersten Browser gleich auf, `onstate` meldet "busy", "done" oder "idle".
 */
export function importer(ctx, { open = false, onstate } = {}) {
  const { call, t, state } = ctx;
  const el = h('div.pg-move', {}), items = new Map();
  const list = h('div.pg-move-list'), status = h('div', { role: 'status' });

  async function start(id, what, cmd, args) {
    if (job) return items.get(id)?.say([line('bad', reason(t, 'running'))]);
    job = { id, share: 0, bookmarks: 0, history: 0, what };
    results.delete(id);
    const all = (f) => lists.forEach((l) => f(l));
    all((l) => l.show(id));
    try {
      results.set(id, { what, r: await call(cmd, args) });
      dispatchEvent(new Event('bookmarks-change'));
    } catch (e) { results.set(id, { what, error: e.message }); }
    job = null;
    all((l) => l.show(id));
  }

  /** Balken mit Abbrechen, solange dieser Eintrag an der Reihe ist. */
  function bar() {
    const fill = h('i'), text = h('span.pg-note');
    const track = h('div.pg-move-bar', { role: 'progressbar', 'aria-label': t('import.running'), 'aria-valuemin': 0, 'aria-valuemax': 100 }, fill);
    const stop = h('button.pg-btn', { onclick: () => { stop.disabled = true; stop.textContent = t('import.stopping'); call('import.cancel'); } }, t('import.cancel'));
    const box = h('div.pg-move-run', {}, track, h('div.pg-move-run-row', {}, text, stop));
    box.update = () => {
      fill.style.scale = `${job.share} 1`;
      track.setAttribute('aria-valuenow', Math.round(job.share * 100));
      text.textContent = job.bookmarks + job.history ? count(t, job, job.what) : t('import.running');
    };
    box.update();
    return box;
  }

  /** Ein Eintrag der Liste: Kopf, darunter Lauf oder Ergebnis. `head` wird während des Laufs ausgeblendet, wo es stört. */
  function item(id, ...parts) {
    const out = h('div.pg-move-out', { role: 'status' });
    const box = h('section.pg-move-item', { 'data-id': id }, ...parts, out);
    let run = null;
    const self = {
      el: box, say: (nodes) => out.replaceChildren(...nodes),
      progress: () => run?.update(),
      show() {
        const mine = job?.id === id;
        box.classList.toggle('busy', mine);
        const details = box.querySelector('details');
        if (mine && details) details.open = false;
        if (mine) { out.replaceChildren(run = bar()); return; }
        run = null;
        out.replaceChildren(...(results.has(id) ? outcome(t, results.get(id)) : []));
      },
    };
    items.set(id, self);
    self.show();
    return box;
  }

  const check = (label, checked, onchange) => { const box = h('input', { type: 'checkbox', checked, onchange }); return [box, h('label.pg-move-check', {}, box, h('span', {}, label))]; };

  function browser(s, first) {
    const letter = h('span.pg-move-icon', { 'aria-hidden': 'true' }, s.icon ? h('img', { alt: '', src: s.icon }) : [...s.name][0]?.toUpperCase());
    const about = [s.default && t('import.default'), s.profiles.length > 1 ? t('import.profiles', { n: num(s.profiles.length) })
      : t(s.what.includes('history') ? 'import.has_both' : s.what.length ? 'import.has_bookmarks' : 'import.has_none')].filter(Boolean).join(', ');
    const names = h('span.pg-move-names', {}, h('strong', {}, s.name), h('span.pg-note', {}, about));
    if (!s.what.length) return item(s.id, h('div.pg-move-head', {}, letter, names));

    const profiles = s.profiles.map((p) => [p, ...check(p.name, p.main, () => engine())]);
    const what = s.what.map((k) => [k, ...check(t(`import.what_${k}`), true)]);
    const [searchBox, searchLabel] = check('', true);
    const chosen = () => profiles.filter(([, box]) => box.checked).map(([p]) => p);
    // Nur anbieten, was sich wirklich ändert.
    function engine() {
      const id = chosen().find((p) => p.search)?.search;
      searchLabel.hidden = !id || id === state.settings.search;
      searchLabel.lastChild.textContent = t('import.what_search', { name: engineName(id) });
    }
    engine();
    const group = (label, boxes) => h('fieldset', {}, h('legend', {}, label), h('div.pg-move-checks', {}, boxes));
    const hint = h('p.pg-note.pg-move-hint', { role: 'alert' });
    const go = h('button.pg-btn.main', { onclick: () => {
      const kinds = what.filter(([, box]) => box.checked).map(([k]) => k), search = !searchLabel.hidden && searchBox.checked;
      hint.textContent = !chosen().length ? t('import.pick_profile') : !kinds.length && !search ? t('import.pick_what') : '';
      if (!hint.textContent) start(s.id, kinds, 'import.run', { id: s.id, profiles: chosen().map((p) => p.id), what: search ? [...kinds, 'search'] : kinds });
    } }, t('import.go'));
    return item(s.id, h('details', { name: 'pg-move', open: first && open && !results.has(s.id) && !job },
      h('summary.pg-move-head', {}, letter, names, icon('down')),
      h('div.pg-move-body', {}, profiles.length > 1 && group(t('import.which'), profiles.map((p) => p[2])), group(t('import.what'), [...what.map((w) => w[2]), searchLabel]), h('div.pg-move-act', {}, go, hint))));
  }

  function file() {
    const btn = h('button.pg-btn', { onclick: () => {
      const before = results.get('file');
      busy(btn, t('import.file_open'), () => start('file', ['bookmarks'], 'import.file', { title: t('import.file_title'), kind: t('import.file_kind') }))
        // Die Auswahl zu schließen ist kein Abbruch einer Übernahme.
        .then(() => { if (results.get('file')?.error === 'cancelled') { before ? results.set('file', before) : results.delete('file'); lists.forEach((l) => l.show('file')); } });
    } }, t('import.file_go'));
    return item('file', h('div.pg-move-head', {}, h('span.pg-move-icon', {}, icon('file')), h('span.pg-move-names', {}, h('strong', {}, t('import.file')), h('span.pg-note', {}, t('import.file_text'))), btn));
  }

  const guide = (open) => h('details.pg-move-guide', { open }, h('summary', {}, t('import.guide'), icon('down')),
    h('dl', {}, ['chrome', 'edge', 'firefox', 'opera', 'vivaldi', 'brave', 'safari'].map((k) => h('div', {}, h('dt', {}, t(`import.${k}`)), h('dd', {}, t(`import.${k}_how`))))));

  function draw(found) {
    const any = found.some((s) => s.what.length);
    status.replaceChildren(any ? '' : h('p.pg-move-none', {}, t(found.length ? 'import.none_readable' : 'import.none')));
    list.replaceChildren(...found.map((s, i) => browser(s, i === 0)), file());
    el.replaceChildren(status, list, guide(!any), h('p.pg-note.pg-move-pass', {}, t('import.passwords')));
  }
  function look() {
    status.replaceChildren(h('p.pg-note', {}, t('import.looking')));
    list.replaceChildren(...[0, 1, 2].map(() => h('div.pg-move-item.ghost', { 'aria-hidden': 'true' }, h('div.pg-move-head', {}, h('span.pg-move-icon'), h('span.pg-move-names', {}, h('i'), h('i'))))));
    el.replaceChildren(status, list);
    call('import.sources').then((found) => draw(found ?? []), (e) => {
      status.replaceChildren(line('bad', t('pg.error', { why: e.message })), h('button.pg-btn', { onclick: look }, t('pg.retry')));
      list.replaceChildren(file());
    });
  }

  const tell = () => onstate?.(job ? 'busy' : [...results.values()].some((r) => r.r) ? 'done' : 'idle');
  const self = { progress: () => items.get(job?.id)?.progress(), show: (id) => { items.get(id)?.show(); tell(); } };
  lists.add(self);
  (ctx.end ?? (() => {}))(() => lists.delete(self));
  look();
  tell();
  return el;
}
