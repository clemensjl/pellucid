// Texte der Oberfläche. Jedes Paket ergänzt seinen eigenen Block über `add`.
const words = { de: {}, en: {} };
let lang = 'de';
export function setLanguage(setting, system) {
  lang = (setting === 'auto' ? system : setting).toLowerCase().startsWith('de') ? 'de' : 'en';
  document.documentElement.lang = lang;
}
export function add(de, en) { Object.assign(words.de, de); Object.assign(words.en, en); }
/** t('downloads.count', {n: 3}) ersetzt {n}. */
export function t(key, values = {}) {
  return (words[lang][key] ?? words.de[key] ?? key).replace(/\{(\w+)\}/g, (_, k) => values[k] ?? '');
}
export const language = () => lang;
/** Prozentzahl, im Deutschen mit Abstand. */
export const percent = (n) => (lang === 'de' ? `${n} %` : `${n}%`);
export const keys = () => Object.keys(words.de);
