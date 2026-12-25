import { h, empty, toast } from './kit.js';
import { frame, group, pageRow, lift } from './list.js';
import { state as line } from './rows.js';

export function render(root, ctx) {
  const { call, t } = ctx;
  let all = [], query = '';
  const body = frame(root, ctx, { title: t('bookmarks.title'), find: t('bookmarks.search'), oninput: (q) => { query = q; draw(); } });

  function draw() {
    const q = query.toLowerCase(), hits = all.filter((b) => `${b.title} ${b.url} ${b.folder ?? ''}`.toLowerCase().includes(q));
    if (!hits.length) {
      return body.replaceChildren(query ? empty('search', t('pg.none'), t('pg.none_text', { q: query }))
        : h('div', {}, empty('star', t('bookmarks.empty'), t('bookmarks.empty_text')), h('div', { style: 'text-align:center;margin-top:-52px' }, h('button.pg-btn', { onclick: () => ctx.go('pellucid:settings') }, t('bookmarks.import')))));
    }
    const folders = Map.groupBy(hits, (b) => b.folder || '');
    // Ohne Ordner zuerst, der Rest nach Namen.
    const names = [...folders.keys()].sort((a, b) => (a ? 1 : 0) - (b ? 1 : 0) || a.localeCompare(b));
    body.replaceChildren(...names.map((name) => {
      const g = group(name || (names.length > 1 ? t('bookmarks.none_folder') : t('bookmarks.title')));
      g.rows.append(...folders.get(name).map((b) => pageRow(ctx, b, t('bookmarks.delete', { title: b.title || b.url }), (el) => {
        const back = lift(el), before = all;
        all = all.filter((o) => o !== b);
        if (!all.length) draw();
        const undo = () => { all = before; el.isConnected ? back() : draw(); };
        const failed = (e) => toast(ctx, t('pg.error', { why: e.message }));
        call('bookmark.set', { url: b.url, on: false }).then(
          () => toast(ctx, t('bookmarks.deleted'), { undo: () => call('bookmark.set', { ...b, on: true }).then(undo, failed) }),
          (e) => { undo(); failed(e); });
      })));
      return g.el;
    }));
  }
  const load = () => call('bookmark.list').then((list) => { all = list ?? []; draw(); }, (e) => body.replaceChildren(line('bad', t('pg.error', { why: e.message })), h('button.pg-btn', { onclick: load }, t('pg.retry'))));
  load();
}
