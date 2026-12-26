import { h, empty, toast, ask, debounce } from './kit.js';
import { range } from './clear.js';
import { frame, group, dayName, pageRow, closedRow, lift } from './list.js';
import { state as line } from './rows.js';

const PAGE = 100;

export function render(root, ctx) {
  const { call, t } = ctx;
  let query = '', turn = 0, offset = 0, last = null, live = 0, deleting;
  const end = h('div', { style: 'height:1px' });
  const body = frame(root, ctx, {
    title: t('history.title'), find: t('history.search'), oninput: debounce((q) => { query = q; load(true); closed(); }, 120),
    act: !ctx.state.private && h('button.pg-btn', { onclick: clear }, t('history.clear')),
  });
  // Was in diesem Fenster zuging, steht über dem Verlauf. Beim Suchen stört es.
  const recent = h('div');
  body.before(recent);
  let few = 5, drawn = 0;
  async function closed() {
    const mine = ++drawn, list = query ? [] : await call('tab.closed').catch(() => []);
    if (mine !== drawn) return;
    if (!list.length) return recent.replaceChildren();
    const day = group(t('history.closed'));
    day.rows.append(...list.slice(0, few).map((c) => closedRow(ctx, c)), ...(list.length > few ? [h('button.pg-btn', { onclick: () => { const at = few; few = Infinity; closed().then(() => recent.querySelectorAll('.pg-item-main')[at]?.focus()); } }, t('history.closed_all'))] : []));
    recent.replaceChildren(day.el);
  }
  ctx.on('tabs', debounce(closed, 80));
  closed();
  const watch = new IntersectionObserver(([e]) => e.isIntersecting && load(), { root, rootMargin: '600px' });
  ctx.end(() => watch.disconnect());

  async function load(fresh) {
    // Läuft gerade ein Löschen, käme der Eintrag sonst mit der neuen Liste zurück.
    if (fresh) await deleting;
    const mine = ++turn;
    watch.unobserve(end);
    if (fresh) offset = 0;
    let list;
    try { list = await call('history.list', { query, offset, limit: PAGE }) ?? []; } catch (e) {
      if (mine === turn) body.replaceChildren(line('bad', t('pg.error', { why: e.message })), h('button.pg-btn', { onclick: () => load(true) }, t('pg.retry')));
      return;
    }
    if (mine !== turn) return;
    if (fresh) { body.replaceChildren(); last = null; live = 0; }
    offset += list.length; live += list.length;
    for (const e of list) {
      const day = dayName(e.time, t);
      if (last?.day !== day) { last = { day, ...group(day) }; body.append(last.el); }
      last.rows.append(pageRow(ctx, e, t('history.delete', { title: e.title || e.url }), (el) => {
        const back = lift(el);
        live--;
        if (!live) none();
        const show = () => { body.querySelector('.pg-empty')?.remove(); live++; back(); };
        const failed = (x) => toast(ctx, t('pg.error', { why: x.message }));
        deleting = call('history.delete', { id: e.id }).then((gone) => {
          offset--;
          toast(ctx, t('history.deleted'), { undo: gone && (() => call('history.restore', gone).then(({ id }) => {
            // Wurde inzwischen gesucht, ist die Zeile weg und die Liste kommt neu.
            if (!el.isConnected) return load(true);
            e.id = id; offset++; show();
          }, failed)) });
        }, (x) => { show(); failed(x); });
      }));
    }
    if (!live) none();
    if (list.length === PAGE) { body.append(end); watch.observe(end); } else end.remove();
  }
  const none = () => body.append(query ? empty('search', t('pg.none'), t('pg.none_text', { q: query })) : ctx.state.private ? empty('clock', t('private.no_history'), t('private.no_history_text')) : empty('clock', t('history.empty'), t('history.empty_text')));

  async function clear() {
    const time = range(t);
    const ok = await ask({ title: t('history.clear_q'), yes: t('history.clear_yes'), no: t('pg.cancel'),
      body: h('div', {}, h('p.pg-note', {}, t('history.clear_body')), h('div.pg-range', {}, time.el)) });
    if (!ok) return;
    call('history.clear', { since: time.since() }).then(async () => { await load(true); toast(ctx, t('history.cleared')); }, (e) => toast(ctx, t('pg.error', { why: e.message })));
  }
  load(true);
}
