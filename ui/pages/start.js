// Startseite: eine milchige Glasscheibe, der Name ist klar herausgeschnitten, dahinter liegt ein See.
import sheet from './start.css' with { type: 'css' };
import { h, icon, style, site, opens, num, hostOf } from './kit.js';
import { wordmark, mask, edge } from './wordmark.js';
import { wash, daylight } from './scene.js';
import { run } from './view.js';
import { engines, engineIcon, engineName } from './engines.js';
style(sheet);

export function mark(brand, ctx) {
  const m = wordmark(brand), canvas = h('canvas', { 'aria-hidden': 'true' }), view = h('div.pg-mark-view', {}, canvas);
  view.style.maskImage = mask(m);
  view.style.backgroundImage = wash(ctx.hour ?? daylight());
  const el = h('div.pg-mark', { role: 'img', 'aria-label': brand }, view, edge(m));
  el.style.aspectRatio = `${m.w} / ${m.h}`;
  el.style.setProperty('--ratio', m.w / m.h);
  return { el, canvas };
}

export function render(root, ctx) {
  const { state, t } = ctx;
  root.classList.add('pg-start');
  const frost = h('canvas.pg-frost', { width: 64, height: 40, 'aria-hidden': 'true' });
  const name = mark(state.brand, ctx);
  const top = h('nav.pg-top', { 'aria-label': t('start.top'), hidden: true });
  root.append(frost, h('div.pg-start-in', {}, name.el, search(ctx), top), counter(ctx));

  // Erst Name und Suchfeld, dann das Bild: Das erste Bild wartet auf nichts.
  requestAnimationFrame(() => setTimeout(() => {
    if (!root.isConnected) return;
    let next = 0;
    const small = new OffscreenCanvas(5, 4).getContext('2d'), big = frost.getContext('2d');
    small.imageSmoothingQuality = big.imageSmoothingQuality = 'high';
    const view = run(name.canvas, ctx, {
      cell: (w) => Math.max(3, w / 200),
      drawn: (c) => {
        if (performance.now() < next) return;
        next = performance.now() + 30e3; // Das Licht in der Scheibe ändert sich langsam.
        // Zweimal strecken macht aus dem Bild weiches Licht, ganz ohne Filter.
        small.drawImage(c, 0, 0, c.width, c.height * .72, 0, 0, 5, 4);
        big.drawImage(small.canvas, .5, .5, 4, 3, 0, 0, 64, 40);
      },
    });
    root.view = view;
    ctx.end(view.stop);
    root.classList.add('lit');
    visited(ctx).then((list) => {
      if (!list.length) return;
      top.append(...list.map((s) => h('button.pg-top-item', { title: s.url, ...opens(ctx, s.url) }, site(s.url, s.favicon), h('span', {}, s.name))));
      top.hidden = false;
    });
  }));
}

/** Meistbesuchte Seiten. Kennt die App `history.top` noch nicht, zählt die Oberfläche selbst. */
async function visited(ctx) {
  const short = (s) => { const host = hostOf(s.url); return { ...s, name: host.split('.').length > 2 && host.length > 20 ? s.title || host : host }; };
  const list = await ctx.call('history.top', { limit: 6 }).catch(() => null);
  if (Array.isArray(list)) return list.map(short);
  const seen = new Map();
  for (const e of await ctx.call('history.list', { limit: 400 }).catch(() => []) ?? []) {
    if (!/^https?:/.test(e.url)) continue;
    const host = hostOf(e.url), s = seen.get(host) ?? { url: new URL(e.url).origin + '/', title: e.title, n: 0 };
    s.n++; seen.set(host, s);
  }
  return [...seen.values()].filter((s) => s.n > 1).sort((a, b) => b.n - a.n).slice(0, 6).map(short);
}

function search(ctx) {
  const { state, call, t } = ctx;
  let items = [], at = -1, turn = 0, typed = '';
  const list = h('div.pg-sug', { id: 'pg-sug', role: 'listbox', 'aria-label': t('start.suggestions'), hidden: true });
  const input = h('input', { type: 'text', name: 'q', autocomplete: 'off', spellcheck: false, placeholder: t('start.search'), role: 'combobox', 'aria-label': t('start.search'), 'aria-controls': 'pg-sug', 'aria-expanded': 'false', 'aria-autocomplete': 'list' });
  const badge = h('span.pg-badge', { 'aria-hidden': 'true' });
  const pick = h('button.pg-engine', { type: 'button', 'aria-haspopup': 'menu', 'aria-expanded': 'false' }, h('span.pg-lens', {}, icon('search')), badge, icon('down'));
  const menu = h('div.pg-menu', { role: 'menu', 'aria-label': t('start.engine'), hidden: true });
  const send = h('button.pg-send', { type: 'submit', 'aria-label': t('start.go') }, icon('go'));
  const form = h('form.pg-search', { role: 'search', onsubmit: (e) => { e.preventDefault(); go(items[at]); } }, h('div.pg-field', {}, pick, input, send), list, menu);

  function engine() {
    badge.replaceChildren(engineIcon(state.settings.search));
    pick.setAttribute('aria-label', t('start.engine_now', { name: engineName(state.settings.search) }));
    pick.title = engineName(state.settings.search);
  }
  engine();
  ctx.on('settings', (s) => { state.settings = s; engine(); });

  const close = () => { list.hidden = true; items = []; at = -1; input.setAttribute('aria-expanded', 'false'); input.removeAttribute('aria-activedescendant'); };
  function go(item) {
    const text = item ? item.url || item.title : input.value.trim();
    if (text) { turn++; clearTimeout(wait); close(); call('nav.go', { text }); }
  }
  function mark(i) {
    list.children[at]?.setAttribute('aria-selected', 'false');
    at = i;
    const row = list.children[at];
    row?.setAttribute('aria-selected', 'true');
    row ? input.setAttribute('aria-activedescendant', row.id) : input.removeAttribute('aria-activedescendant');
    input.value = at < 0 ? typed : items[at].fill || items[at].title;
  }
  let wait = 0;
  // Eigene Treffer stehen sofort da, die der Suchmaschine kommen darunter, damit nichts verrutscht.
  input.oninput = () => {
    typed = input.value; at = -1; menuOpen(false);
    clearTimeout(wait);
    form.classList.toggle('has', !!typed.trim());
    const mine = ++turn, text = typed;
    if (!text.trim()) return close();
    const ask = (cmd) => call(cmd, { text }).then((r) => r ?? [], () => []);
    const fresh = () => mine === turn && document.activeElement === input;
    const local = ask('suggest.query').then((found) => { if (fresh()) fill(found.slice(0, 5)); return found; });
    wait = setTimeout(async () => {
      const [, more] = await Promise.all([local, ask('suggest.search')]);
      if (!fresh() || !more.length) return;
      const known = new Set([text.trim().toLowerCase(), ...items.map((s) => (s.title || '').toLowerCase())]);
      fill([...items, ...more.filter((s) => !known.has(s.title.toLowerCase()))].slice(0, 8));
    }, 120);
  };
  function fill(found) {
    const keep = at;
    // Nur so viele, wie ohne Scrollen unter das Feld passen.
    items = found.slice(0, Math.max(3, Math.floor((innerHeight - form.getBoundingClientRect().bottom - 32) / 40)));
    list.replaceChildren(...items.map((s, i) => h('div.pg-sug-row', {
      id: `pg-sug-${i}`, role: 'option', 'aria-selected': String(i === keep),
      onmousedown: (e) => e.preventDefault(), onclick: () => go(s),
    }, icon({ history: 'clock', bookmark: 'star', site: 'globe' }[s.kind] ?? 'search'), h('span.pg-sug-title', {}, s.title || s.url), s.url && h('span.pg-sug-url', {}, hostOf(s.url)))));
    list.hidden = !items.length;
    input.setAttribute('aria-expanded', String(!!items.length));
  }
  input.onkeydown = (e) => {
    if (e.isComposing) return;
    if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && items.length) {
      e.preventDefault();
      const n = items.length + 1;
      mark(((at + 1 + (e.key === 'ArrowDown' ? 1 : -1) + n) % n) - 1);
    } else if (e.key === 'Escape') {
      if (!list.hidden) { input.value = typed; close(); } else { input.value = typed = ''; form.classList.remove('has'); }
    }
  };

  function menuOpen(on, focus) {
    if (menu.hidden === !on) return;
    if (on) {
      close(); input.value = typed;
      menu.replaceChildren(...Object.keys(engines).map((id) => h('button.pg-menu-row', {
        type: 'button', role: 'menuitemradio', 'aria-checked': String(id === state.settings.search), tabIndex: -1,
        onclick: () => {
          menuOpen(false); input.focus();
          if (id === state.settings.search) return;
          state.settings = { ...state.settings, search: id }; engine();
          badge.getAnimations().forEach((a) => { a.cancel(); a.play(); });
          call('settings.set', { key: 'search', value: id }).catch(() => {});
        },
      }, engineIcon(id), h('span', {}, engineName(id)), id === state.settings.search && icon('check'))));
    }
    menu.hidden = !on;
    pick.setAttribute('aria-expanded', String(on));
    if (on && focus) menu.querySelector('[aria-checked="true"]')?.focus();
  }
  // Im Ruhezustand ist das Symbol nur eine Lupe; erst im benutzten Feld wechselt es die Suchmaschine.
  pick.onclick = (e) => { menuOpen(menu.hidden, true); if (e.detail) form.classList.add('on'); };
  menu.onkeydown = (e) => {
    const rows = [...menu.children], i = rows.indexOf(document.activeElement);
    const to = { ArrowRight: (i + 1) % rows.length, ArrowLeft: (i - 1 + rows.length) % rows.length, ArrowDown: (i + 2) % rows.length, ArrowUp: (i - 2 + rows.length) % rows.length, Home: 0, End: rows.length - 1 }[e.key];
    if (to != null) { e.preventDefault(); rows[to].focus(); }
    if (e.key === 'Escape' || e.key === 'Tab') { menuOpen(false); if (e.key === 'Escape') pick.focus(); }
  };
  form.addEventListener('focusin', () => form.classList.add('on'));
  form.addEventListener('focusout', (e) => { if (!form.contains(e.relatedTarget)) { form.classList.remove('on'); menuOpen(false); close(); } });
  // Lostippen genügt, solange nichts anderes den Fokus hat.
  const type = (e) => { if (document.activeElement === document.body && e.key.length === 1 && e.key !== ' ' && !e.ctrlKey && !e.altKey && !e.metaKey) input.focus(); };
  document.addEventListener('keydown', type);
  ctx.end(() => { document.removeEventListener('keydown', type); clearTimeout(wait); });
  return form;
}

function counter(ctx) {
  const { state, t } = ctx;
  const el = h('footer.pg-count');
  let shown = Number(state.blocked_total) || 0, wait = 0;
  const digits = h('span.pg-digits', { 'aria-hidden': 'true' }), read = h('span.pg-sr'), label = h('span');
  function draw(old) {
    const off = state.settings.shield === false;
    if (off || !shown) {
      el.replaceChildren(off ? t('start.shield_off') : t('start.blocked_none'));
      if (off) el.append(' ', h('button.pg-link', { onclick: () => ctx.go('pellucid:settings') }, t('start.shield_on')));
      return;
    }
    const now = num(shown), was = old == null ? now : num(old).padStart(now.length);
    digits.replaceChildren(...[...now].map((c, i) => h(c === was[i] ? 'span' : 'span.new', {}, c)));
    read.textContent = now;
    label.textContent = t(shown === 1 ? 'start.blocked_one' : 'start.blocked');
    if (!digits.isConnected) el.replaceChildren(digits, read, label);
  }
  draw();
  ctx.on('settings', () => draw());
  ctx.on('blocked', ({ total }) => {
    if (!(total > (state.blocked_total ?? 0)) && total === shown) return;
    state.blocked_total = total;
    // Seiten blockieren oft Dutzende auf einmal: höchstens zwei Sprünge je Sekunde.
    wait ||= setTimeout(() => { wait = 0; const old = shown; shown = state.blocked_total; draw(old); }, 450);
  });
  ctx.end(() => clearTimeout(wait));
  return el;
}
