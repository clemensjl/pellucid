// Einziger Weg zur App. Vertrag: docs/ipc.md
let next = 1;
const waiting = new Map();
const listeners = new Map();
const host = window.chrome.webview;

host.addEventListener('message', ({ data }) => {
  if (data.event) {
    const tell = () => { for (const f of listeners.get(data.event) ?? []) f(data.data); };
    const error = data.data?.error;
    if (coded(error?.message)) worded(error.message, (text) => { error.message = text; tell(); }); else tell();
    return;
  }
  const w = waiting.get(data.id);
  if (!w) return;
  waiting.delete(data.id);
  const fail = (text) => w.reject(new Error(text));
  if (!('err' in data)) w.resolve(data.ok); else if (coded(data.err)) worded(data.err, fail); else fail(data.err);
});

// Fehler kommen als Kennung. Die Sätze dazu laden erst, wenn es einen gibt.
const coded = (text) => typeof text === 'string' && text.startsWith('err.');
const worded = (text, then) => import('/error-words.js').then((m) => m.plain(text), () => text).then(then);

export function call(cmd, args = {}) {
  const id = next++;
  return new Promise((resolve, reject) => {
    waiting.set(id, { resolve, reject });
    host.postMessage({ id, cmd, args });
  });
}

export function on(event, f) {
  if (!listeners.has(event)) listeners.set(event, new Set());
  listeners.get(event).add(f);
  return () => listeners.get(event).delete(f);
}
