// Suchen auf der Seite: Das Adressfeld wird für die Dauer zum Suchfeld.
import { call, on } from '../ipc.js';
import { t } from '../i18n.js';
import { icon } from './icons.js';

const box = document.getElementById('address');
let root = null, last = '', ask = 0, tell = () => {};
// F3 in der Seite springt weiter, ohne dass die Leiste gefragt hat.
on('find', (r) => { if (root) tell(r); });

export function open() {
  call('app.focus', { to: 'bar' });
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
  box.classList.add('finding');
  box.append(root);
  input.focus();
  input.select();
  if (last) look();
}
export function close(toPage = false) {
  if (!root) return;
  ask++;
  root.remove();
  root = null;
  box.classList.remove('finding');
  call('page.find', { text: '' }).catch(() => {});
  if (toPage) call('app.focus', { to: 'page' });
}
