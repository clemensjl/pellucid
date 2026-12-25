import { call, on } from './ipc.js';
const $ = (s) => document.querySelector(s);
let tabs = [], active = 0;
function draw() {
  $('#tabs').replaceChildren(...tabs.map((t) => {
    const b = document.createElement('button');
    b.textContent = (t.title || t.url).slice(0, 24); b.ariaCurrent = t.id === active;
    b.onclick = () => call('tab.select', { id: t.id }); return b;
  }));
  const t = tabs.find((t) => t.id === active);
  if (t && document.activeElement !== $('#addr')) $('#addr').value = t.url;
}
on('tabs', (d) => { ({ tabs, active } = d); draw(); });
on('tab', (t) => { tabs = tabs.map((o) => (o.id === t.id ? t : o)); draw(); });
on('blocked', (d) => { $('#n').textContent = d.count; });
on('focus.address', () => $('#addr').select());
$('#addr').onkeydown = (e) => e.key === 'Enter' && call('nav.go', { text: $('#addr').value });
$('#back').onclick = () => call('nav.back'); $('#fwd').onclick = () => call('nav.forward'); $('#re').onclick = () => call('nav.reload');
$('#menu').onclick = () => call('overlay.show', { kind: 'menu', x: 400, y: 84, w: 300, h: 240 });
({ tabs, active } = await call('app.boot')); draw();
requestAnimationFrame(() => requestAnimationFrame(() => call('app.painted')));
