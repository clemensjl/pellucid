// Platz der Webseite im Hauptfenster, solange ihr Video im Mini-Player läuft: ein ruhiges Standbild und der Weg zurück.
import sheet from './stay.css' with { type: 'css' };
import { icon } from '../bar/icons.js';
document.adoptedStyleSheets.push(sheet);

let box = null;
export function show(main, { tab, on, still }, { state, call, t }) {
  if (box?.dataset.tab === String(tab) || on) { box?.remove(); box = null; }
  if (!on || tab !== state.active) return;
  box = document.createElement('div');
  box.id = 'mini-stay';
  box.dataset.tab = tab;
  if (still) {
    const img = new Image();
    img.alt = '';
    img.src = `data:image/jpeg;base64,${still}`;
    box.append(img);
  }
  const note = document.createElement('p'), back = document.createElement('button');
  note.textContent = t('mini.here');
  back.textContent = t('mini.back');
  back.onclick = () => call('mini.back');
  const card = document.createElement('div');
  card.append(icon('mini'), note, back);
  box.append(card);
  main.append(box);
}
