// Setup-Schritt „Extras“: drei Schalter mit den Vorgaben. Wer weitergeht, ohne etwas anzufassen, behält sie.
import '../pages/extras-texts.js';
import { h, toggle } from '../pages/kit.js';
import { save } from '../pages/rows.js';
import { EXTRAS } from '../pages/settings-extras.js';

export function extras(ctx, { onchange, onerror }) {
  const { t, state } = ctx;
  return h('div.pg-extras', {}, EXTRAS.map(([key, on]) => {
    const flip = toggle(t(`set.${key}`), state.settings[key] ?? on, (value, el) => {
      onchange();
      save(ctx, key, value).catch((e) => { el.checked = !value; onerror(e); });
    });
    return h('label.pg-extra', {}, h('span', {}, h('strong', {}, t(`set.${key}`)), h('span.pg-note', {}, t(`setup.${key}`))), flip);
  }));
}
