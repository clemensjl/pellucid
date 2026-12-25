// Einziger Weg zur App. Vertrag: docs/ipc.md
let next = 1;
const waiting = new Map();
const listeners = new Map();
const host = window.chrome.webview;

host.addEventListener('message', ({ data }) => {
  if (data.event) {
    for (const f of listeners.get(data.event) ?? []) f(data.data);
    return;
  }
  const w = waiting.get(data.id);
  if (!w) return;
  waiting.delete(data.id);
  'err' in data ? w.reject(new Error(data.err)) : w.resolve(data.ok);
});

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
