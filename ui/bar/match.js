// Vergleicht Getipptes mit Adressen aus dem Verlauf. Groß und klein zählt überall außer im Namen des Servers.

const SCHEME = /^https?:\/\//i;
/** Ohne Protokoll, der Server klein geschrieben, eine leere Startseite immer mit Schrägstrich. */
function split(url) {
  const rest = url.trim().replace(SCHEME, '');
  const n = rest.search(/[/?#]/);
  return n < 0 ? [rest.toLowerCase(), '/'] : [rest.slice(0, n).toLowerCase(), rest.slice(n)];
}
/** Dieselbe Seite, für Titel und Bild. `www.`, http statt https und ein Schrägstrich am Ende zählen nicht. */
export function alike(a, b) {
  const [[x, p], [y, q]] = [split(a), split(b)];
  return x.replace(/^www\./, '') === y.replace(/^www\./, '') && p.replace(/\/$/, '') === q.replace(/\/$/, '');
}
/** Was bei Enter aufgeht, wenn `url` als Treffer zu dieser getippten Adresse passt. Nur ein fehlendes Protokoll darf der Verlauf ergänzen. */
export function target(typed, url) {
  if (SCHEME.test(typed.trim())) return typed.trim();
  const [[x, p], [y, q]] = [split(typed), split(url)];
  return x === y && p === q ? url : typed.trim();
}
/** Darf `fill` hinter dem Getippten weiterschreiben? Dann geht `url` auf, also muss beides zusammenpassen. */
export function continues(typed, fill, url) {
  const text = typed.trimStart();
  if (fill.length <= text.length || !fill.toLowerCase().startsWith(text.toLowerCase())) return false;
  const scheme = SCHEME.exec(fill)?.[0].toLowerCase();
  if (scheme && !url.toLowerCase().startsWith(scheme)) return false;
  const path = /^(?:https?:\/\/)?[^/?#]*/i.exec(text)[0].length;
  return fill.slice(path, text.length) === text.slice(path);
}
