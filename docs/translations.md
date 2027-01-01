# Translate Pellucid

The interface supports German and English. To fix a sentence, search for the visible text under [ui](../ui). Most features register their own strings when they load.

| Area | Dictionary |
| --- | --- |
| Tabs and toolbar | [bar/words.js](../ui/bar/words.js) |
| First launch | [setup/texts.js](../ui/setup/texts.js) |
| Settings | [pages/settings-texts.js](../ui/pages/settings-texts.js) |
| Assistant | [assistant/texts.js](../ui/assistant/texts.js) |
| App errors | [error-words.js](../ui/error-words.js) |

## Add a string

Use the nearest existing `add` block. German comes first, English second. In a new file under `ui/pages`, a complete example would be

```js
import { add, t } from '../i18n.js';

add({
  'example.remaining': 'Noch offen: {n}',
}, {
  'example.remaining': 'Still open: {n}',
});
button.textContent = t('example.remaining', { n: count });
```

Keep the key and placeholder names identical in both objects. You can move placeholders within a sentence. Translate tooltips and accessible names along with the visible label. Use short phrases that fit narrow windows and keep punctuation inside the translation. Avoid building a sentence from fragments that assume a particular word order.

The shared [language helper](../ui/i18n.js) falls back to German and then to the key itself. Separate windows load their own dictionaries. Import a dictionary wherever it is needed, including the overlay if a menu uses it.

## Check a change

Run `node tools/test_translations.mjs` with a current Node.js installation. It reads literal bilingual `add` blocks, checks their keys and placeholders, and looks for missing literal `t('key')` references. It cannot verify dynamic keys, inline language choices, strings in Rust or the order in which modules load.

Run `python tools/vorschau.py 8801` from the repository root and compare the [German](http://127.0.0.1:8801/?tab=pellucid:settings) and [English](http://127.0.0.1:8801/?en&tab=pellucid:settings) previews. Add `&setup` to check first launch. Include a narrow window and use the keyboard to reach your change.

## Propose another language

Open an issue with the locale code and offer to review a sample screen. A third language requires extending the dictionaries and the checker together, plus the language options in setup, settings and [store validation](../crates/store/src/settings.rs). Account for system language detection, dates, number formatting and native Windows messages. A translated dictionary alone does not enable a locale.
