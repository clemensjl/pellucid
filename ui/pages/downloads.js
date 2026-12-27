import { h, icon, empty, toast, flush, hostOf, locale } from './kit.js';
import { frame, group, dayName, lift } from './list.js';
import { state as line } from './rows.js';

const size = (n) => { let i = 0; while (n >= 1000 && i < 4) { n /= 1024; i++; } return `${n.toLocaleString(locale(), { maximumFractionDigits: i > 1 && n < 100 ? 1 : 0 })} ${['B', 'KB', 'MB', 'GB', 'TB'][i]}`; };

export function render(root, ctx) {
  const { call, t } = ctx;
  let all = [], query = '';
  const body = frame(root, ctx, { title: t('downloads.title'), find: t('downloads.search'), oninput: (q) => { query = q; draw(); } });
  const run = (cmd, id) => call(cmd, { id }).catch((e) => toast(ctx, t('pg.error', { why: e.message })));
  const act = (ic, key, f) => h('button.pg-round', { 'aria-label': t(key), title: t(key), 'data-act': key, onclick: f }, icon(ic));

  function row(d) {
    const live = d.state === 'running' || d.state === 'paused', part = d.total > 0 ? Math.min(1, d.received / d.total) : 0;
    const info = live ? `${d.total > 0 ? t('downloads.of', { a: size(d.received), b: size(d.total) }) : size(d.received)}${d.state === 'paused' ? `, ${t('downloads.paused')}` : d.unknown ? `, ${t('downloads.unknown')}` : ''}`
      : d.state === 'failed' ? t('downloads.failed') : `${size(d.total || d.received)}, ${d.instead ? t('downloads.instead', { dir: d.instead }) : hostOf(d.url)}`;
    const el = h('div.pg-item.pg-file', { 'data-id': d.id },
      h('button.pg-item-main', { title: d.name, disabled: d.state !== 'done', onclick: () => run('download.open', d.id) }, icon('file'),
        h('div', {}, h('span.pg-item-title', {}, d.name), live && h('div.pg-bar' + (d.state === 'paused' ? '.paused' : ''), { role: 'progressbar', 'aria-label': d.name, 'aria-valuenow': Math.round(part * 100), 'aria-valuemin': 0, 'aria-valuemax': 100 }, h('i', { style: `scale:${part} 1` })),
          h(`span.pg-item-host${d.state === 'failed' ? '.bad' : ''}`, {}, info))),
      d.unknown && h('button.pg-btn', { title: t('downloads.review_text'), 'data-act': 'review', onclick: () => run('download.review') }, t('downloads.review')),
      d.state === 'running' && !d.unknown && act('pause', 'downloads.pause', () => run('download.pause', d.id)),
      d.state === 'paused' && act('play', 'downloads.resume', () => run('download.resume', d.id)),
      d.state === 'failed' && act('retry', 'downloads.again', () => run('download.resume', d.id).then((list) => { if (list) { all = list; draw(); } })),
      d.state === 'done' && act('folder', 'downloads.folder', () => run('download.folder', d.id)),
      live ? act('close', 'downloads.cancel', () => run('download.cancel', d.id)) : h('button.pg-round', { 'aria-label': t('downloads.remove', { name: d.name }), title: t('pg.delete'), 'data-act': 'remove', onclick: () => {
        const back = lift(el);
        all = all.filter((o) => o.id !== d.id);
        if (!shown().length) draw();
        const undo = (list) => { all = list; el.isConnected ? back() : draw(); };
        const failed = (e) => { load(); toast(ctx, t('pg.error', { why: e.message })); };
        call('download.remove', { id: d.id }).then(() => toast(ctx, t('downloads.removed'), { undo: () => call('download.restore', { id: d.id }).then(undo, failed) }), failed);
      } }, icon('close')));
    return el;
  }
  const shown = () => all.filter((d) => `${d.name} ${d.url}`.toLowerCase().includes(query.toLowerCase()));

  function draw() {
    const hits = shown();
    if (!hits.length) return body.replaceChildren(query ? empty('search', t('pg.none'), t('pg.none_text', { q: query })) : h('div', {}, empty('folder', t('downloads.empty'), t('downloads.empty_text')),
      h('div', { style: 'text-align:center;margin-top:-52px' }, h('button.pg-btn', { onclick: () => run('download.folder') }, t('downloads.open_folder')))));
    const live = (d) => d.state === 'running' || d.state === 'paused';
    const parts = Map.groupBy(hits, (d) => (live(d) ? t('downloads.running') : d.time ? dayName(d.time, t) : t('downloads.earlier')));
    const first = t('downloads.running');
    const act = document.activeElement?.closest?.('.pg-file'), key = document.activeElement?.dataset?.act;
    body.replaceChildren(...[...parts].sort(([a], [b]) => (b === first) - (a === first)).map(([name, list]) => { const g = group(name); g.rows.append(...list.map(row)); return g.el; }));
    if (act) { const r = body.querySelector(`[data-id="${CSS.escape(act.dataset.id)}"]`); (r?.querySelector(`[data-act="${key}"]`) ?? r?.querySelector('.pg-round'))?.focus(); }
  }
  const load = () => call('download.list').then((list) => { all = list ?? []; draw(); }, (e) => body.replaceChildren(line('bad', t('pg.error', { why: e.message })), h('button.pg-btn', { onclick: load }, t('pg.retry'))));
  ctx.on('download', (d) => {
    if (!d?.id) return load();
    const i = all.findIndex((o) => o.id === d.id), was = all[i];
    i < 0 ? all.unshift(d) : (all[i] = { ...was, ...d });
    // Nur Fortschritt: die eine Zeile tauschen, damit unter dem Zeiger nichts springt.
    const el = body.querySelector(`[data-id="${CSS.escape(String(d.id))}"]`);
    if (el && was?.state === all[i].state && was.unknown === all[i].unknown && !el.contains(document.activeElement)) {
      const now = row(all[i]);
      const bar = el.querySelector('.pg-bar i'), next = now.querySelector('.pg-bar i');
      if (bar && next) { bar.style.scale = next.style.scale; el.querySelector('.pg-bar').setAttribute('aria-valuenow', now.querySelector('.pg-bar').getAttribute('aria-valuenow')); el.querySelector('.pg-item-host').textContent = now.querySelector('.pg-item-host').textContent; }
    } else draw();
  });
  ctx.end(flush);
  load();
}
