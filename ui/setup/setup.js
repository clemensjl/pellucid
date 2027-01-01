// Erster Start: höchstens sechs kurze Schritte. Die Sonne im Fenster steigt mit jedem Schritt.
import sheet from './setup.css' with { type: 'css' };
import '../pages/texts.js';
import '../pages/settings-texts.js';
import './texts.js';
import { h, style, choice, busy } from '../pages/kit.js';
import { mark } from '../pages/start.js';
import { run as look } from '../pages/view.js';
import { importer } from '../pages/import.js';
import { save, enginePick, defaultBrowser, state as line } from '../pages/rows.js';
import { setLanguage, language } from '../i18n.js';
import { aside } from './aside.js';
import { extras } from './extras.js';
style(sheet);

const LIGHT = [6.7, 8.6, 10, 11.6, 13.6, 16.8];

export function run(root, ctx) {
  const { t, state } = ctx;
  let variant = '', step = 0, hour = LIGHT[0], ends = [], ready = false;
  // Der Anbieter gehört zur Wahl davor. So steht die Zahl der Schritte von Anfang an fest.
  const number = (name) => ['welcome', 'variant', 'import', 'extras', 'ready'].indexOf(name === 'provider' ? 'variant' : name) + 1;
  const ways = () => ['welcome', 'variant', ...(variant === 'ai' ? ['provider'] : []), 'import', 'extras', 'ready'];
  const own = { ...ctx, state, end: (f) => ends.push(f), on: (e, f) => { const off = ctx.on(e, f); if (off) ends.push(off); return off; } };
  // Das Bild läuft über mehrere Schritte und meldet sich selbst ab.
  const sky = Object.defineProperty({ ...ctx, state }, 'hour', { get: () => hour });

  return new Promise((resolve) => {
    const page = h('div.pg.pg-setup', { role: 'dialog', 'aria-modal': 'true' });
    root.append(page, h('div.pg-setup-drag'));
    // Was darunter liegt, darf weder Tastatur noch Vorleser erreichen. Fensterknöpfe und Griffe gehen immer.
    const under = [...document.body.children].filter((e) => !e.contains(root) && !e.inert && !['caps', 'grip', 'corner'].includes(e.id));
    under.forEach((e) => { e.inert = true; });
    const unhook = aside(root, page, ctx);
    let view;

    /** Lässt das Licht zum neuen Schritt wandern. */
    let travel = 0;
    function shine(to) {
      cancelAnimationFrame(travel);
      const from = hour, begin = performance.now();
      if (matchMedia('(prefers-reduced-motion: reduce)').matches) { hour = to; view?.draw(); return; }
      let last = 0;
      const go = (now) => {
        const p = Math.min(1, Math.max(0, (now - begin) / 1100));
        hour = from + (to - from) * (1 - (1 - p) ** 3);
        if (now - last > 50 || p === 1) { last = now; view?.draw(); }
        if (p < 1) travel = requestAnimationFrame(go);
      };
      travel = requestAnimationFrame(go);
    }

    async function finish(btn, quick = false) {
      if (page.ariaBusy === 'true') return;
      page.ariaBusy = 'true';
      const actions = page.querySelector('.pg-hello-act, .pg-setup-foot');
      actions.inert = true;
      try {
        await busy(btn, t('setup.finishing'), async () => {
          // Auch nach einem abgebrochenen KI-Setup beginnt der Schnellstart in Lite.
          if (quick && state.settings.variant !== 'lite') await save(ctx, 'variant', 'lite');
          await save(ctx, 'setup_done', true);
        });
      } catch (e) {
        page.ariaBusy = null;
        actions.inert = false;
        btn.focus();
        return error(e);
      }
      cancelAnimationFrame(travel);
      ends.forEach((f) => f()); view?.stop(); unhook();
      under.forEach((e) => { e.inert = false; });
      page.classList.add('out');
      setTimeout(() => { root.replaceChildren(); resolve(); }, 220);
    }
    const error = (e) => page.querySelector('.pg-setup-err')?.replaceChildren(line('bad', t('pg.error', { why: e.message })));
    const go = (to) => { step = to; shine(to === ways().length - 1 ? LIGHT.at(-1) : LIGHT[to]); draw(true); };

    const steps = {
      welcome() {
        const m = mark(state.brand, sky);
        const quick = h('button.pg-btn.main.big', { onclick: () => finish(quick, true) }, t('setup.quick'));
        return {
          canvas: m.canvas, cell: (w) => Math.max(3, w / 200), wide: true, title: t('setup.hello'), text: t('setup.hello_text'), lead: m.el,
          body: choice(t('set.language'), [['de', 'Deutsch'], ['en', 'English']], language(), async (v) => {
            setLanguage(v, v); draw(); page.querySelector('.pg-seg input:checked')?.focus();
            try { await save(ctx, 'language', v); } catch (e) { error(e); }
          }),
          next: h('div.pg-hello-ways', {}, quick, h('button.pg-btn.big', { onclick: () => go(1) }, t('setup.start'))),
        };
      },
      variant() {
        // Der Name der Kachel ist ihre Aufschrift. Sonst liest ein Bildschirmleser den ganzen Text als Namen vor.
        const pick = (v) => h('button.pg-way', { 'aria-labelledby': `way-${v}`, 'aria-describedby': `way-${v}-text way-${v}-list`, 'aria-current': variant === v ? 'true' : null, onclick: async (e) => {
          const b = e.currentTarget;
          try { await busy(b.querySelector('.pg-way-go'), t('setup.saving'), () => save(ctx, 'variant', v)); variant = v; go(2); } catch (err) { error(err); }
        } }, sketch(v), h('strong', {}, t(`setup.${v}`)), h('span.pg-way-text', { id: `way-${v}-text` }, t(`setup.${v}_text`)),
        h('span.pg-way-list', { id: `way-${v}-list` }, [1, 2, 3].map((n) => h('span', {}, t(`setup.${v}_${n}`)))), h('span.pg-way-go', { id: `way-${v}` }, t(`setup.${v}_go`)));
        return { title: t('setup.variant'), text: t('setup.variant_text'), body: h('div.pg-ways', {}, pick('lite'), pick('ai')) };
      },
      provider() {
        const body = h('div.pg-setup-prov', { role: 'status' });
        const next = h('button.pg-btn', { onclick: () => go(3) }, t('setup.later'));
        const set = (ok) => { ready = ok; next.classList.toggle('main', ok); next.replaceChildren(t(ok ? 'setup.next' : 'setup.later')); };
        set(ready);
        // Erst hier wird KI-Code geladen, in Lite nie.
        import('../pages/provider.js').then((m) => { body.removeAttribute('role'); body.append(m.provider(own, { onready: set })); }, error);
        return { title: t('setup.provider'), text: t('setup.provider_text'), body, next };
      },
      import() {
        const next = h('button.pg-btn', { onclick: () => go(step + 1) });
        const set = (s) => { next.classList.toggle('main', s === 'done'); next.replaceChildren(t(s === 'idle' ? 'setup.skip' : 'setup.next')); };
        return { title: t('setup.import'), text: t('setup.import_text'), body: importer(own, { open: true, onstate: set }), next };
      },
      extras() {
        // Die Schalter gelten so, wie sie stehen. Hier gibt es nichts zu überspringen.
        const next = h('button.pg-btn.main', { onclick: () => go(step + 1) }, t('setup.next'));
        return { title: t('setup.extras'), text: t('setup.extras_text'), body: extras(own, { onerror: error }), next };
      },
      ready() {
        const next = h('button.pg-btn.main', { onclick: () => finish(next) }, t('setup.finish'));
        const part = (title, text, body) => h('section.pg-setup-part', {}, h('h2', {}, title), text && h('p.pg-note', {}, text), body);
        return {
          title: t('setup.ready'), text: t('setup.ready_text'), next,
          body: h('div.pg-setup-parts', {}, part(t('set.search'), '', enginePick(own)),
            part(t('set.default'), t('setup.default_text'), defaultBrowser(own))),
        };
      },
    };

    function draw(focus) {
      ends.forEach((f) => f()); ends = [];
      const all = ways(), name = all[step], s = steps[name]();
      const title = h('h1', { id: 'pg-setup-title', tabIndex: -1 }, s.title);
      const err = h('div.pg-setup-err', { role: 'alert' });
      const back = step > 0 && h('button.pg-link', { onclick: () => go(step - 1) }, t('setup.back'));
      const count = step > 0 && h('span.pg-setup-count', {}, t('setup.count', { n: number(name), all: 5 }));
      page.setAttribute('aria-labelledby', 'pg-setup-title');
      page.dataset.step = name;
      if (s.wide) {
        view?.stop();
        page.replaceChildren(h('div.pg-hello', {}, s.lead, title, h('p.pg-setup-text', {}, s.text), h('div.pg-hello-act', {}, s.next, s.body), err));
        view = look(s.canvas, sky, { cell: s.cell });
      } else {
        const card = h('div.pg-setup-main', {}, h('div.pg-setup-scroll', {}, h('div.pg-setup-in', {}, title, h('p.pg-setup-text', {}, s.text), s.body, err)),
          h('footer.pg-setup-foot', {}, back, count, s.next));
        const old = page.querySelector('.pg-setup-main');
        if (old) old.replaceWith(card);
        else {
          view?.stop();
          const canvas = h('canvas', { 'aria-hidden': 'true' });
          page.replaceChildren(h('div.pg-setup-window', {}, canvas), card);
          view = look(canvas, sky, { cell: (w) => (w > innerHeight * .8 ? 4 : 7) });
        }
      }
      if (focus) title.focus({ preventScroll: true });
    }
    draw(true);
    requestAnimationFrame(() => page.classList.add('lit'));
  });
}

/** Kleine Skizze: derselbe Browser, einmal mit und einmal ohne Spalte rechts. */
function sketch(v) {
  return h('span.pg-sketch', { 'aria-hidden': 'true', 'data-v': v }, h('i.bar'), h('i.page', {}, h('b'), h('b'), h('b'), h('b')), v === 'ai' && h('i.side', {}, h('b'), h('b'), h('b')));
}
