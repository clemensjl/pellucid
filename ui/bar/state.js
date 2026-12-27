/** Der lebendige Zustand der Oberfläche. app.js füllt ihn, alle anderen lesen. */
export const state = { brand: '', version: '', language: 'de', settings: {}, tabs: [], active: 0, groups: [], aside: [], split: [], closed: 0, win: {}, blocked_total: 0, private: false, extensions: { list: [], news: null }, focused: true };
export const activeTab = () => state.tabs.find((t) => t.id === state.active);
/** Erweiterung, der diese Seite gehört. */
export const extensionOf = (url = '') => state.extensions.list.find((e) => url.startsWith(`chrome-extension://${e.id}/`));
export const internal = (t) => !t || t.url.startsWith('pellucid:');
