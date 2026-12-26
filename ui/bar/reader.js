// Knopf für den Lesemodus in der Adressleiste. Lädt nur, wenn er eingeschaltet ist, und erscheint nur bei Artikeln.
import { call, on } from '../ipc.js';
import { t, add } from '../i18n.js';
import { state } from './state.js';
import { icon } from './icons.js';

add({ 'reader.open': 'Lesemodus', 'reader.close': 'Lesemodus beenden' }, { 'reader.open': 'Reading mode', 'reader.close': 'Leave reading mode' });

const pages = new Map();
const button = document.createElement('button');
button.id = 'reader';
button.className = 'mini';
button.hidden = true;
button.append(icon('reader'));
button.onclick = () => call('reader.toggle').catch((e) => console.warn(e.message));
// Wer hinzeigt, drückt gleich. Dann steht der Artikel schon bereit.
for (const kind of ['pointerenter', 'focus']) button.addEventListener(kind, () => { if (button.ariaPressed !== 'true') call('reader.prepare').catch(() => {}); });
document.getElementById('star').before(button);

export function draw() {
  const page = pages.get(state.active);
  button.hidden = !state.settings.reader || !(page?.article || page?.open);
  button.ariaPressed = String(!!page?.open);
  button.title = button.ariaLabel = t(page?.open ? 'reader.close' : 'reader.open');
}
on('reader', (d) => { pages.set(d.tab, d); draw(); });
on('tabs', (d) => { for (const id of pages.keys()) if (!d.tabs.some((x) => x.id === id)) pages.delete(id); draw(); });
call('reader.status').then((all) => { for (const d of all) pages.set(d.tab, d); draw(); }, () => {});
