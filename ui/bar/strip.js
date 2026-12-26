// Die festen Teile der Tab-Leiste. Eigene Datei, weil `tabs.js`, `drag.js` und `groups.js` sich gegenseitig brauchen.
const $ = (id) => document.getElementById(id);
export const strip = $('strip'), run = $('run'), lit = $('lit'), bar = $('tabs');
export const els = new Map(); // Tab → Element
/** Schreibt nur, was sich geändert hat. */
export const set = (el, key, value, write) => {
  el.was ??= {};
  if (el.was[key] === value) return;
  el.was[key] = value;
  write(value);
};
