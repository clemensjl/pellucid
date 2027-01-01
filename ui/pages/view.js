// Lässt das Pixelbild laufen, aber nur solange jemand hinsieht.
import { scene, daylight } from './scene.js';

const CALM = 45e3; // so lange ohne Maus und Tastatur, dann steht das Bild

/**
 * `cell`: Kantenlänge eines Bildpunkts, auch als Funktion der Breite, `hour()`: Uhrzeit des Lichts, `drawn`: nach jedem Bild.
 * Gibt `{stop, draw}` zurück. `frames` zählt mit, damit sich die Last prüfen lässt.
 */
export function run(canvas, ctx, { cell = 5, hour = () => ctx.hour ?? daylight(), drawn } = {}) {
  const draw = scene(canvas), still = matchMedia('(prefers-reduced-motion: reduce)');
  let timer = 0, minute = 0, tick = 40, shift = 0, aim = 0, last = performance.now(), focused = ctx.state.win?.focused ?? true, w = 0, h = 0;
  const paint = () => { if (w && h) { const c = typeof cell === 'function' ? cell(w) : cell; draw(Math.max(8, Math.round(w / c)), Math.max(8, Math.round(h / c)), hour(), tick, shift); api.frames++; drawn?.(canvas); } };
  const awake = () => !document.hidden && focused && !still.matches && !ctx.state.settings.reduce_motion && performance.now() - last < CALM;
  function step() {
    timer = 0;
    if (!awake()) return;
    const moving = Math.abs(aim - shift) > .04;
    shift += (aim - shift) * .3; tick++;
    paint();
    timer = setTimeout(step, moving ? 90 : 260);
  }
  const wake = () => { if (!timer && awake()) step(); };
  const input = (e) => {
    last = performance.now();
    if (e.type === 'pointermove') aim = (e.clientX / innerWidth) * 2 - 1;
    wake();
  };
  const sight = new ResizeObserver(([e]) => { w = e.contentRect.width; h = e.contentRect.height; paint(); });
  sight.observe(canvas);
  const vis = () => { last = performance.now(); wake(); };
  addEventListener('pointermove', input, { passive: true });
  addEventListener('keydown', input, { passive: true });
  document.addEventListener('visibilitychange', vis);
  still.addEventListener('change', wake);
  const off = ctx.on('focus', (on) => { focused = on; if (on) vis(); });
  // Auch ein ruhendes Bild folgt der Uhr.
  minute = setInterval(() => { if (!document.hidden && !timer) paint(); }, 60e3);
  const api = {
    frames: 0, draw: paint,
    stop() {
      clearTimeout(timer); clearInterval(minute); sight.disconnect(); off?.();
      removeEventListener('pointermove', input); removeEventListener('keydown', input);
      document.removeEventListener('visibilitychange', vis); still.removeEventListener('change', wake);
      focused = false;
    },
  };
  wake();
  return api;
}
