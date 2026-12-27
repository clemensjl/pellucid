// Browserdaten löschen: Zeitraum und Auswahl.
import { h, ask, choice, toast } from './kit.js';

/** Eine Zeile je Art. Neue Arten: hier eintragen, `set.clear_<id>` und `set.clear_<id>_text` in settings-texts.js, `CLEAR` in crates/app/src/page/mod.rs. */
const KINDS = ['history', 'cookies', 'cache', 'passwords', 'permissions'];
/** Arten ohne Zeitangabe. Sie lassen sich nur ganz löschen und stehen darum nur bei „Alles“ zur Wahl. */
const TIMELESS = ['permissions'];

const HOURS = [[1, 'range.hour'], [24, 'range.day'], [168, 'range.week'], [0, 'range.all']];
/** Auswahl des Zeitraums. `since()` gibt den Beginn in ms seit 1970, 0 heißt alles. */
export function range(t, change = () => {}) {
  let hours = 1;
  return { el: choice(t('range.title'), HOURS.map(([n, key]) => [n, t(key)]), hours, (v) => { hours = v; change(); }), since: () => (hours ? Date.now() - hours * 36e5 : 0) };
}

export async function clear(ctx) {
  const { call, t } = ctx, time = range(t, () => fit());
  const boxes = KINDS.map((id) => h('input', { type: 'checkbox', id: `pg-clear-${id}` }));
  const notes = KINDS.map((id) => h('small', {}, t(`set.clear_${id}_text`)));
  function fit() {
    KINDS.forEach((id, i) => {
      if (!TIMELESS.includes(id)) return;
      boxes[i].disabled = time.since() > 0;
      if (boxes[i].disabled) boxes[i].checked = false;
      notes[i].textContent = t(boxes[i].disabled ? 'set.clear_whole' : `set.clear_${id}_text`);
    });
  }
  fit();
  const ok = await ask({
    title: t('set.clear_q'), yes: t('set.clear_yes'), no: t('pg.cancel'),
    body: h('div', {}, h('div.pg-range', {}, time.el), KINDS.map((id, i) => h('label.pg-check', {}, boxes[i], h('span', {}, t(`set.clear_${id}`)), notes[i]))),
  });
  if (!ok) return;
  const what = KINDS.filter((_, i) => boxes[i].checked);
  if (!what.length) return toast(ctx, t('set.clear_nothing'));
  call('data.clear', { what, since: time.since() }).then(() => toast(ctx, t('set.clear_done')), (e) => toast(ctx, t('pg.error', { why: e.message })));
}
