// Alle Symbole der Leisten und Menüs: 20er-Raster, Strich 1.5, runde Enden.
const paths = {
  back: '<path d="M11.8 4.8 6.6 10l5.2 5.2"/>',
  forward: '<path d="M8.2 4.8 13.4 10l-5.2 5.2"/>',
  reload: '<path d="M15.6 10a5.6 5.6 0 1 1-1.7-4"/><path d="M14.4 2.9v3.4H11"/>',
  stop: '<path d="m5.4 5.4 9.2 9.2M14.6 5.4l-9.2 9.2"/>',
  close: '<path d="m6.4 6.4 7.2 7.2M13.6 6.4l-7.2 7.2"/>',
  puzzle: '<path d="M4.2 8.3V6.8c0-.9.7-1.600 1.600-1.600h1.900a2 2 0 1 1 4 0h1.900c.9 0 1.600.7 1.600 1.600v1.900a2 2 0 1 1 0 4v1.900c0 .9-.7 1.600-1.600 1.600H5.800c-.9 0-1.600-.7-1.600-1.600v-2.300a2 2 0 1 0 0-4z"/>',
  plus: '<path d="M10 4.6v10.8M4.6 10h10.8"/>',
  winmin: '<path d="M5.4 10.4h9.2"/>',
  winmax: '<rect x="5.4" y="5.4" width="9.2" height="9.2" rx="2.200"/>',
  winrestore: '<rect x="4.800" y="7.400" width="7.800" height="7.800" rx="1.900"/><path d="M7.800 4.800h4.900a2.500 2.500 0 0 1 2.500 2.500v4.900"/>',
  winclose: '<path d="m5.600 5.600 8.800 8.800M14.400 5.600l-8.800 8.800"/>',
  minus: '<path d="M4.6 10h10.8"/>',
  up: '<path d="M5 12.2 10 7.4l5 4.8"/>',
  down: '<path d="m5 7.8 5 4.8 5-4.8"/>',
  lock: '<rect x="4.8" y="8.8" width="10.4" height="7.4" rx="2"/><path d="M7.2 8.8V6.9a2.8 2.8 0 0 1 5.6 0v1.9"/>',
  lockoff: '<path d="M8.300 8.800h5.300a1.600 1.600 0 0 1 1.600 1.600v5M14.300 16.200H6.400a1.600 1.600 0 0 1-1.600-1.600v-4.200a1.600 1.600 0 0 1 1-1.500M7.200 6.700a2.800 2.800 0 0 1 5.600.2v1.900"/><path d="m3.500 3.500 13 13"/>',
  warn: '<path d="M8.7 4.2 3.2 13.9a1.5 1.5 0 0 0 1.3 2.3h11a1.5 1.5 0 0 0 1.3-2.3L11.3 4.2a1.5 1.5 0 0 0-2.6 0Z"/><path d="M10 8v3.2M10 13.6v.1"/>',
  file: '<path d="M11.4 3.2H6.6a1.6 1.6 0 0 0-1.6 1.6v10.4a1.6 1.6 0 0 0 1.6 1.6h6.8a1.6 1.6 0 0 0 1.6-1.6V6.8Z"/><path d="M11.4 3.2v3.6H15"/>',
  open: '<path d="M3.400 14.600V5.800a1.400 1.400 0 0 1 1.400-1.400h3l1.700 2h4.700a1.400 1.400 0 0 1 1.400 1.400v1"/><path d="m3.400 15 1.900-5.200a1.400 1.400 0 0 1 1.300-.900h9.500a.9.9 0 0 1 .850 1.200l-1.600 4.600a1.400 1.400 0 0 1-1.300.900H4.200a.8.8 0 0 1-.8-.6Z"/>',
  reader: '<path d="M10 5.500C8.500 4.400 6.200 4 3.500 4v11c2.700 0 5 .400 6.500 1.500 1.500-1.100 3.800-1.500 6.500-1.500V4c-2.700 0-5 .400-6.500 1.500Zm0 0v11"/>',
  star: '<path d="m10 3.4 2 4.2 4.6.6-3.4 3.2.9 4.6-4.1-2.3L5.900 16l.9-4.600L3.400 8.200 8 7.600Z"/>',
  staron: '<path fill="currentColor" d="m10 3.4 2 4.2 4.6.6-3.4 3.2.9 4.6-4.1-2.3L5.900 16l.9-4.600L3.400 8.200 8 7.600Z"/>',
  shield: '<path d="M10 2.900 4.200 5v4.500c0 3.600 2.400 6.200 5.800 7.600 3.400-1.400 5.800-4 5.800-7.600V5Z"/>',
  shieldoff: '<path d="M7 4 10 2.900 15.800 5v4.500c0 1.100-.2 2.100-.6 3M13.300 15.200c-.9.800-2 1.400-3.300 1.900-3.400-1.400-5.800-4-5.800-7.600V5.600"/><path d="m3.500 3.500 13 13"/>',
  download: '<path d="M10 3.600v8.200M6.600 8.700l3.400 3.400 3.400-3.400"/><path d="M4 13.600v1.200a1.600 1.600 0 0 0 1.600 1.600h8.800a1.600 1.600 0 0 0 1.600-1.600v-1.200"/>',
  menu: '<path d="M4 6h12M4 10h12M4 14h7.500"/>',
  assistant: '<path d="M5.400 4h9.200A1.800 1.800 0 0 1 16.400 5.800v6a1.800 1.800 0 0 1-1.800 1.800H9.800L6.400 16.400v-2.800h-1a1.800 1.800 0 0 1-1.800-1.800v-6A1.800 1.800 0 0 1 5.400 4Z"/><path d="M7 7.500h6M7 10.200h3.600"/>',
  sound: '<path d="M9.400 5 6.400 7.600H4v4.800h2.400l3 2.600Z"/><path d="M12 7.800a3.200 3.200 0 0 1 0 4.400M14 5.800a6 6 0 0 1 0 8.400"/>',
  muted: '<path d="M9.400 5 6.400 7.600H4v4.800h2.400l3 2.600Z"/><path d="m12.200 8 4 4M16.200 8l-4 4"/>',
  pin: '<path d="M7.400 3.600h5.200l-.6 5 2.200 2.600H5.800L8 8.600ZM10 11.200v5.200"/>',
  globe: '<circle cx="10" cy="10" r="6.600"/><path d="M3.400 10h13.200M10 3.400c4 4.200 4 9 0 13.200M10 3.400c-4 4.200-4 9 0 13.200"/>',
  clock: '<circle cx="10" cy="10" r="6.6"/><path d="M10 6.300V10l2.500 1.700"/>',
  history: '<path d="M4.300 7.600A6.200 6.200 0 1 1 3.800 10"/><path d="M3.800 4.200v3.600h3.600M10 6.800V10l2.300 1.500"/>',
  search: '<circle cx="9" cy="9" r="5"/><path d="m12.700 12.700 3.500 3.500"/>',
  folder: '<path d="M3.400 6.200a1.600 1.600 0 0 1 1.600-1.600h2.600L9.400 6.400H15a1.600 1.600 0 0 1 1.600 1.600v5.800a1.600 1.600 0 0 1-1.600 1.600H5a1.600 1.600 0 0 1-1.600-1.600Z"/>',
  bookmarks: '<path d="M6 3.600h8v12.800l-4-3-4 3Z"/>',
  marks: '<rect x="3.400" y="4.400" width="13.200" height="11.200" rx="1.800"/><path d="M3.400 8.200h13.200M6 6.300h2.600M10.800 6.300h2.600"/>',
  trash: '<path d="M4.400 6h11.200M8 6V4.200h4V6M5.800 6l.7 9a1.500 1.500 0 0 0 1.500 1.400h4a1.500 1.500 0 0 0 1.500-1.400l.7-9"/>',
  pause: '<path d="M7.400 5v10M12.600 5v10"/>',
  play: '<path d="M7 4.800v10.400L15 10Z"/>',
  print: '<path d="M6.400 7.400V3.800h7.200v3.600M6.400 13.600H5A1.600 1.600 0 0 1 3.400 12V9A1.600 1.600 0 0 1 5 7.400h10A1.600 1.600 0 0 1 16.600 9v3a1.600 1.600 0 0 1-1.600 1.600h-1.400"/><path d="M6.400 11.400h7.200v5H6.400Z"/>',
  private: '<path d="M3 7.400c2.400-1 4.800-.8 7 .5 2.200-1.300 4.600-1.500 7-.5.3 4.300-1.400 6.900-4 6.900-1.400 0-2.200-.9-3-2-.8 1.100-1.600 2-3 2-2.600 0-4.300-2.600-4-6.900Z"/><path d="M5.900 10c.8-.5 1.600-.4 2.200.3M14.100 10c-.8-.5-1.600-.4-2.200.3"/>',
  zoom: '<circle cx="9" cy="9" r="5"/><path d="m12.700 12.700 3.500 3.500M9 7v4M7 9h4"/>',
  fullscreen: '<path d="M7.600 4H4v3.600M12.400 4H16v3.600M7.600 16H4v-3.600M12.400 16H16v-3.600"/>',
  settings: '<path d="M3.600 6.400h6M14 6.400h2.400M3.600 13.600H6M10.400 13.600h6"/><circle cx="11.800" cy="6.400" r="2.200"/><circle cx="8.200" cy="13.600" r="2.200"/>',
  mini: '<path d="M16.4 8.600V6A1.600 1.600 0 0 0 14.800 4.400H5.200A1.600 1.600 0 0 0 3.600 6v7a1.600 1.600 0 0 0 1.600 1.600h2.600"/><rect x="10" y="10.600" width="6.800" height="5" rx="1.200"/>',
  popup: '<path d="M8 4.400h7a1.600 1.600 0 0 1 1.600 1.600v5.400A1.600 1.600 0 0 1 15 13"/><rect x="3.400" y="7.600" width="9.400" height="8" rx="1.600"/><path d="m6.300 9.900 3.600 3.600M9.900 9.900l-3.600 3.600"/>',
  copy: '<rect x="7.200" y="7.200" width="9" height="9" rx="1.800"/><path d="M12.800 7.200V5.400a1.600 1.600 0 0 0-1.600-1.600H5.400a1.600 1.600 0 0 0-1.600 1.600v5.800a1.600 1.600 0 0 0 1.600 1.600h1.800"/>',
  open: '<path d="M8.600 4.600H5.800a1.600 1.600 0 0 0-1.600 1.600v8a1.600 1.600 0 0 0 1.600 1.600h8a1.600 1.600 0 0 0 1.600-1.600v-2.800"/><path d="M11.600 4h4.400v4.400M15.800 4.200 9.600 10.400"/>',
  undo: '<path d="M4 7.600h8a4 4 0 0 1 0 8H8.400"/><path d="M7.200 4.400 4 7.600l3.200 3.200"/>',
  redo: '<path d="M16 7.600H8a4 4 0 0 0 0 8h3.600"/><path d="M12.800 4.400 16 7.600l-3.200 3.200"/>',
  cut: '<circle cx="6" cy="14.200" r="2.100"/><circle cx="14" cy="14.200" r="2.100"/><path d="M7.200 12.500 13.200 3.800M12.800 12.500 6.800 3.800"/>',
  check: '<path d="m4.800 10.400 3.400 3.400 7-7.400"/>',
  camera: '<rect x="3" y="5.600" width="9.600" height="8.800" rx="1.800"/><path d="m12.600 9.200 4.400-2.600v6.800l-4.400-2.600"/>',
  mic: '<rect x="7.700" y="3.200" width="4.600" height="8.200" rx="2.300"/><path d="M5 9.600a5 5 0 0 0 10 0M10 14.600v2.200"/>',
  place: '<path d="M10 17c3.200-3.300 4.900-5.900 4.900-8.200a4.900 4.900 0 0 0-9.800 0C5.100 11.100 6.800 13.700 10 17Z"/><circle cx="10" cy="8.700" r="1.700"/>',
  bell: '<path d="M5.600 13.400V9a4.400 4.400 0 0 1 8.800 0v4.400l1.200 1H4.400ZM8.600 16.600h2.800"/>',
  clipboard: '<rect x="4.800" y="4.600" width="10.400" height="11.800" rx="1.800"/><path d="M7.800 4.600a2.200 2.200 0 0 1 4.400 0v1.600H7.800Z"/>',
  tab: '<path d="M3.400 14.800V6.600a1.600 1.600 0 0 1 1.600-1.600h4.200a1.600 1.600 0 0 1 1.600 1.600v1.800H15a1.600 1.600 0 0 1 1.600 1.600v4.800Z"/>',
  start: '<rect x="4" y="4" width="12" height="12" rx="3"/><path d="M4.200 12.400 12.400 4.200M8.600 15.800l7.200-7.200"/>',
  group: '<rect x="3.400" y="3.400" width="13.200" height="13.200" rx="3.200" stroke-dasharray="2.600 2.500"/><rect x="7" y="7" width="6" height="6" rx="1.600"/>',
  shelf: '<path d="M3.600 11.200h3.600l1.200 2h3.200l1.200-2h3.600"/><path d="M5.600 4.600h8.800l2 6.600v2.800a1.600 1.600 0 0 1-1.600 1.600H5.200a1.600 1.600 0 0 1-1.600-1.600v-2.800Z"/>',
  pen: '<path d="M4.400 15.600l.7-3.100 7.700-7.700a1.700 1.700 0 0 1 2.400 2.400l-7.700 7.700Z"/>',
  split: '<rect x="3.400" y="4.400" width="13.200" height="11.200" rx="2"/><path d="M10 4.400v11.200"/>',
  swap: '<path d="M4 7.400h11.600M12.800 4.600l2.800 2.800-2.800 2.800M16 12.800H4.400M7.200 10l-2.800 2.800 2.800 2.800"/>',
  sun: '<circle cx="10" cy="10" r="3.200"/><path d="M10 3v1.600M10 15.400V17M3 10h1.600M15.400 10H17M5.100 5.100l1.100 1.100M13.800 13.800l1.100 1.100M14.900 5.100l-1.100 1.100M6.200 13.800l-1.100 1.100"/>',
  moon: '<path d="M15.800 11.800A6.400 6.400 0 0 1 8.200 4.200a6.400 6.400 0 1 0 7.600 7.600Z"/>',
  tools: '<path d="M12.300 3.500a4 4 0 0 0-3.600 5.500l-5.200 5.200a1.600 1.600 0 0 0 2.300 2.300l5.200-5.200a4 4 0 0 0 5.300-4.900l-2.400 2.300-2.300-.4-.4-2.300 2.300-2.400a4 4 0 0 0-1.200-.1Z"/>',
  help: '<circle cx="10" cy="10" r="7.5"/><path d="M7.8 7.5a2.3 2.3 0 1 1 3.6 1.9Q10 10.3 10 11.6M10 14h.01"/>',
  tasks: '<rect x="3.500" y="3.500" width="13" height="13" rx="2.500"/><path d="M7 13v-2.500M10 13V7M13 13V9"/>',
  code: '<path d="m7.200 6.200-3.800 3.800 3.800 3.800M12.800 6.200l3.800 3.800-3.800 3.800"/>',
  quit: '<path d="M10 3.600v6.200M6.400 5.600a5.900 5.900 0 1 0 7.200 0"/>',
};
// Suchmaschinen, vereinfacht nachgezeichnet, damit sie bei 20 Pixeln klar bleiben.
const engines = {
  google: '<g fill="none" stroke-width="3.100"><path stroke="#4285f4" d="M10.200 10h6.200a6.400 6.400 0 0 1-2 4.700"/><path stroke="#34a853" d="M14.500 14.600A6.400 6.400 0 0 1 4.400 13"/><path stroke="#fbbc05" d="M4.500 13.200a6.400 6.400 0 0 1 0-6.400"/><path stroke="#ea4335" d="M4.400 7a6.400 6.400 0 0 1 10-1.600"/></g>',
  duckduckgo: '<circle cx="10" cy="10" r="8.400" fill="#de5833"/><path fill="#fff" d="M7 5.600c2.200-1.400 5-.2 5.300 2.700.2 2 .1 3.400.7 6.400l.4 2.900a8.400 8.400 0 0 1-4.700.7C7.800 14.600 6.100 9 7 5.600Z"/><circle cx="9.300" cy="8.200" r=".95" fill="#2d4f8e"/><path fill="#fdd20a" d="M10 10.200c1.700-.5 4-.6 5.200 0-.9 1-3.300 1.600-5.200 1.500-.7-.4-.7-1.200 0-1.500Z"/>',
  bing: '<path fill="#1b8fd6" d="m5 2.200 3.400 1.200v11.400L5 16.700Z"/><path fill="#22b8cf" d="m9.200 7.300 6 2.300c.9.400 1.300 1 1.300 1.900 0 .8-.4 1.500-1.200 2L8.700 17.800 5 16.700l5.900-3.400Z"/>',
  brave: '<path fill="#f1562b" d="m6.400 2.400h7.200l1.300 1.500 1.500.2.500 2.300-1.300 5.800c-.3 1.200-.9 2-1.900 2.700L10 17.800l-3.700-2.900c-1-.7-1.600-1.500-1.900-2.700L3.100 6.400l.5-2.300 1.500-.2Z"/><path fill="#fff" d="m10 5.200 2.300-.4 1.700 2-1.600 2.700.6 1.500L10 13.900 7 11l.6-1.500L6 6.800l1.700-2Z"/>',
  ecosia: '<circle cx="10" cy="10" r="8.400" fill="#1f7a5a"/><path fill="#d7eb80" d="M10 4.200a3.200 3.200 0 0 1 3 2.200 2.900 2.900 0 0 1-.6 5.700h-1.500v3.300H9.100v-3.300H7.600A2.900 2.900 0 0 1 7 6.400a3.200 3.200 0 0 1 3-2.200Z"/>',
  startpage: '<circle cx="8.800" cy="8.800" r="5.300" fill="none" stroke="#6573ff" stroke-width="2.700"/><path stroke="#202945" stroke-width="2.900" stroke-linecap="round" d="m13 13 3.600 3.600"/>',
};
const cache = new Map();
function make(key, inner, cls) {
  if (!cache.has(key)) {
    const tpl = document.createElement('template');
    tpl.innerHTML = `<svg class="${cls}" viewBox="0 0 20 20" aria-hidden="true">${inner}</svg>`;
    cache.set(key, tpl.content.firstChild);
  }
  return cache.get(key).cloneNode(true);
}
export const icon = (name) => make(name, paths[name] ?? paths.globe, 'ic');
export const engine = (name) => make(`engine-${name}`, engines[name] ?? engines.google, 'engine');

/** Bild der Website, ersatzweise der erste Buchstabe ihrer Adresse. */
export function siteIcon(src, url) {
  if (/^pellucid:/.test(url)) return icon({ settings: 'settings', history: 'history', bookmarks: 'bookmarks', downloads: 'download', extensions: 'puzzle' }[url.slice(9)] ?? 'start');
  const letter = () => {
    if (/^chrome-extension:/.test(url)) return icon('puzzle');
    const s = document.createElement('span');
    s.className = 'letter';
    s.textContent = [...hostOf(url)][0]?.toUpperCase() ?? '';
    return s.textContent ? s : icon('globe');
  };
  // Nur eigene Kopien. Von der Website selbst holt die Oberfläche nichts.
  if (!/^(\/icon\/|data:)/.test(src)) return letter();
  const img = new Image(16, 16);
  img.alt = '';
  img.decoding = 'async';
  img.draggable = false;
  img.onerror = () => img.replaceWith(letter());
  img.src = src;
  return img;
}
export function hostOf(url) {
  try { return new URL(url).hostname.replace(/^www\./, ''); } catch { return ''; }
}
/** Wem die Seite gehört, für Leiste und Tab. Was hinter ? oder # steht, wählt die Seite selbst: Dort stünde sonst ein fremder Name. */
export const ownerOf = (url) => hostOf(url.replace(/^blob:/, '')) || url.split(/[?#]/)[0];
