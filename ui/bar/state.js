/** Der lebendige Zustand der Oberfläche. app.js füllt ihn, alle anderen lesen. */
export const state = { brand: '', version: '', language: 'de', settings: {}, tabs: [], active: 0, win: { buttons: { w: 138, h: 31 } }, blocked_total: 0, focused: true };
export const activeTab = () => state.tabs.find((t) => t.id === state.active);
export const internal = (t) => !t || t.url.startsWith('pellucid:');
