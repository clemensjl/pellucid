import { h, empty, toast, flush, ask, choice, debounce } from './kit.js';
import { frame, group, dayName, pageRow, lift } from './list.js';
import { state as line } from './rows.js';

const PAGE = 100;

export function render(root, ctx) {
  const { call, t } = ctx;
  let query = '', turn = 0, offset = 0, last = null, live = 0;
  const end = h('div', { style: 'height:1px' });
  const body = frame(root, ctx, {
    title: t('history.title'), find: t('history.search'), oninput: debounce((q) => { query = q; load(true); }, 120),
    act: h('button.pg-btn', { onclick: clear }, t('history.clear')),
  });
  const watch = new IntersectionObserver(([e]) => e.isIntersecting && load(), { root, rootMargin: '600px' });
  ctx.end(() => watch.disconnect());

  async function load(fresh) {
    // Ein noch offenes Löschen zuerst ausführen, sonst käme der Eintrag mit der neuen Liste zurück.
    if (fresh) await flush();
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
        toast(ctx, t('history.deleted'), {
          undo: () => { body.querySelector('.pg-empty')?.remove(); live++; back(); },
          commit: () => call('history.delete', { id: e.id }).then(() => { offset--; }, (x) => { live++; back(); toast(ctx, t('pg.error', { why: x.message })); }),
        });
      }));
    }
    if (!live) none();
    if (list.length === PAGE) { body.append(end); watch.observe(end); } else end.remove();
  }
  const none = () => body.append(query ? empty('search', t('pg.none'), t('pg.none_text', { q: query })) : empty('clock', t('history.empty'), t('history.empty_text')));

  async function clear() {
    let hours = 1;
    const ok = await ask({ title: t('history.clear_q'), yes: t('history.clear_yes'), no: t('history.clear_no'),
      body: h('div', {}, h('p.pg-note', {}, t('history.clear_body')), h('div.pg-range', {}, choice(t('history.range'), [[1, t('history.hour')], [24, t('history.day')], [0, t('history.all')]], 1, (v) => { hours = v; }))) });
    if (!ok) return;
    call('history.clear', { since: hours ? Date.now() - hours * 36e5 : 0 }).then(async () => { await load(true); toast(ctx, t('history.cleared')); }, (e) => toast(ctx, t('pg.error', { why: e.message })));
  }
  load(true);
}
