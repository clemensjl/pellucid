// Suchen auf der Seite: ein eigenes Feld oben rechts über der Seite, die Adresse bleibt stehen.
// Webseiten liegen über der Oberfläche. `layout.find` spart in der Seite genau den Platz dieses Feldes aus.
// Die PDF-Anzeige hat dort ihre eigenen Knöpfe, für sie wird wie bisher das Adressfeld zum Suchfeld.
import { call, on } from '../ipc.js';
import { t } from '../i18n.js';
import { icon } from './icons.js';
import { activeTab, internal } from './state.js';
import { seat } from './split.js';

const box = document.getElementById('address');
const RIGHT = 24, TOP = 8; // rechts bleibt der Rollbalken frei
let root = null, over = null, where = 0, last = '', ask = 0, tell = () => {};
// F3 in der Seite springt weiter, ohne dass die Leiste gefragt hat.
on('find', (r) => { if (root) tell(r); });
// Auf einer neuen Seite gilt die alte Suche nicht mehr.
// Eigene Seiten und Fehlerseiten zeichnet die Oberfläche selbst, sie räumen dabei den Platz leer.
on('tab', (d) => { if (over?.tab === d.id && (d.loading && plain(d.url) !== over.url || internal(d) || !!d.error !== over.error)) close(); });
on('win', (d) => { if (over && d.page_fullscreen) close(); });
const plain = (url) => url.split('#')[0];
function room() {
  const box = root?.getBoundingClientRect();
  if (over && box?.width) call('layout.find', { tab: over.tab, top: TOP, right: RIGHT, w: box.width, h: box.height, round: parseFloat(getComputedStyle(root).borderTopLeftRadius) });
}

export async function open() {
  call('app.focus', { to: 'bar' });
  const tab = activeTab(), pdf = !root && await call('page.is_pdf', { id: tab.id }).catch(() => false);
  if (activeTab()?.id !== tab.id) return;
  if (root) { const i = root.querySelector('input'); i.focus(); i.select(); return; }
  root = document.createElement('div');
  root.id = 'find';
  root.setAttribute('role', 'search');
  const input = document.createElement('input');
  input.type = 'text';
  input.spellcheck = false;
  input.value = last;
  input.placeholder = input.ariaLabel = t('find.label');
  const count = document.createElement('output');
  const button = (name, key, act) => {
    const b = document.createElement('button');
    b.className = 'mini';
    b.append(icon(name));
    b.title = b.ariaLabel = t(key);
    b.onclick = act;
    return b;
  };
  const look = async (next) => {
    last = input.value;
    const my = ++ask;
    let r = { current: 0, total: 0 };
    try { r = (await call('page.find', next ? { text: last, next } : { text: last })) ?? r; } catch { /* zählt als kein Treffer */ }
    if (my === ask && root) tell(r);
  };
  tell = (r) => {
    count.textContent = !last ? '' : r.total ? t('find.count', { n: r.current, total: r.total }) : t('find.none');
    root.classList.toggle('none', !!last && !r.total);
  };
  input.addEventListener('input', () => look());
  root.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') close(true);
    else if (e.key === 'Enter' && e.target === input) look(e.shiftKey ? -1 : 1);
    else return;
    e.preventDefault();
  });
  root.append(icon('search'), input, count, button('up', 'find.prev', () => look(-1)), button('down', 'find.next', () => look(1)), button('close', 'find.close', () => close(true)));
  where = tab.id;
  over = pdf ? null : { tab: tab.id, url: plain(tab.url), error: !!tab.error, sizes: new ResizeObserver(room) };
  if (over) {
    root.className = 'over';
    root.style.top = `${TOP}px`;
    root.style.right = `${RIGHT}px`;
    seat(tab.id).append(root);
    // Meldet sich erst, wenn das Feld seinen Platz hat. Vorher wäre in der Seite ein Loch.
    over.sizes.observe(root);
  } else {
    box.classList.add('finding');
    box.append(root);
  }
  input.focus();
  input.select();
  if (last) look();
}
/** Räumt nur das Adressfeld, ein Feld über der Seite stört dort nicht. */
export const yieldAddress = () => { if (!over) close(); };
export function close(toPage = false) {
  if (!root) return;
  ask++;
  const old = root;
  root = null;
  if (over) {
    over.sizes.disconnect();
    over = null;
    // Erst schließt sich die Seite wieder, dann geht das Feld.
    call('layout.find', {}).catch(() => {}).finally(() => old.remove());
  } else {
    old.remove();
    box.classList.remove('finding');
  }
  // Beim Tabwechsel ist schon der nächste Tab vorn.
  call('page.find', { id: where, text: '' }).catch(() => {});
  if (toPage) call('app.focus', { to: 'page' });
}
