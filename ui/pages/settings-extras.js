// Gruppe „Extras“ in den Einstellungen. Jede neue Funktion, die man abschalten kann, bekommt hier eine Zeile.
import './extras-texts.js';
import { locale } from './kit.js';

/** Schlüssel und Vorgabe wie in crates/store/src/settings.rs. */
export const EXTRAS = [['preload', true], ['turbo', false], ['reader', false]];
const WORDS = {
  preload: 'schneller tempo prefetch faster speed links',
  turbo: 'spiel game gaming ram speicher memory leistung performance',
  reader: 'lesen artikel vorlesen read aloud article ansicht',
};

/** `flip` und `ctx` kommen von der Einstellungsseite. */
export const extras = (ctx, flip) => EXTRAS.map(([key, on]) => {
  const row = flip(key, key, on, WORDS[key]);
  if (key === 'turbo') last(ctx, row);
  return row;
});

function last({ call, t, state }, row) {
  if (!state.settings.turbo) return;
  call('turbo.status').then(({ freed }) => {
    if (!(freed >= 1e6)) return;
    const big = freed >= 1e9;
    const n = `${(freed / (big ? 1e9 : 1e6)).toLocaleString(locale(), { maximumFractionDigits: big ? 1 : 0 })} ${big ? 'GB' : 'MB'}`;
    row.querySelector('.pg-note').append(` ${t('set.turbo_last', { n })}`);
  }, () => {});
}
