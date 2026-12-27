// KI-Spalte. Wird nur in der Variante `ai` geladen. Schnittstelle: docs/ipc.md
import { el, icon, stopIcon, favicon, isWeb, hostOf, plain, copyButton, css } from './dom.js';
import { stream, withoutCites } from './markdown.js';
import { showAsk, actionName } from './ask.js';
import { commands, parse, suggestions } from './commands.js';
import { createPicker, providerName, isLocal, USAGE } from './picker.js';
import { hostSelection } from './selection_host.js';
import './texts.js';

const WIDTH = { min: 320, max: 560, start: 400, rail: 44 };
const KEEP = 'assistant.width';

export function mount(root, outer) {
  const { call, on, t } = outer;
  // Eigene Kopie: `settings` und `tabs` kommen hier womöglich an, bevor app.js sie eingetragen hat.
  const ctx = { ...outer, settings: outer.state.settings };
  css(new URL('./assistant.css', import.meta.url).href);
  root.classList.add('as-root');

  // ---- Zustand
  let tabs = outer.state.tabs ?? [], active = outer.state.active;
  let open = false, rail = false;
  let width = Number(localStorage.getItem(KEEP)) || WIDTH.start;
  let chat = newChat();
  let act = false;
  let withPage = true;      // offene Seite mitschicken
  let extra = [];           // weitere Tabs (id)
  let marked = null;        // {tab, text} markierter Text der offenen Seite
  let turn = null;          // laufende Frage
  let asks = [], ask = null;
  let acting = 0;           // Tab, in dem die KI gerade handelt
  let menu = null;
  let follow = true, limit = true, moving = false;
  let turns = 0;

  function newChat() { return `c${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`; }
  const tabOf = (id) => tabs.find((x) => x.id === id);
  const current = () => tabOf(active);
  const name = (tab) => tab?.title || hostOf(tab?.url) || tab?.url || '';
  /** Genau das, was als Marken zu sehen ist, geht auch an den Anbieter. */
  const attached = () => {
    const page = withPage && isWeb(current()?.url) ? [active] : [];
    return [...page, ...extra.filter((id) => id !== page[0] && isWeb(tabOf(id)?.url))];
  };

  // ---- Gerüst
  const iconButton = (key, kind, onclick) => el('button', { type: 'button', class: 'as-ib', 'aria-label': t(key), title: t(key), onclick }, icon(kind));
  const grip = el('div', { class: 'as-grip', role: 'separator', tabindex: 0, 'aria-orientation': 'vertical', 'aria-label': t('as.width'), 'aria-valuemin': WIDTH.min, 'aria-valuemax': WIDTH.max });
  const thread = el('div', { class: 'as-thread', tabindex: -1 });
  const down = el('button', { type: 'button', class: 'as-down', 'aria-label': t('as.down'), title: t('as.down'), hidden: true, onclick: () => { limit = false; toEnd(true); } }, icon('down'));
  const live = el('div', { class: 'as-sr', role: 'status' });

  const statusText = el('span', { class: 'as-status-text' });
  const stop = el('button', { type: 'button', class: 'as-stop', onclick: stopTurn }, stopIcon(), el('span', { text: t('as.stop') }));
  const status = el('div', { class: 'as-status', hidden: true }, el('span', { class: 'as-ring', 'aria-hidden': 'true' }), statusText, stop);

  const menuBox = el('div', { class: 'as-menu', hidden: true });
  const askBox = el('div', { class: 'as-ask', hidden: true });
  const chips = el('div', { class: 'as-chips' });
  const input = el('textarea', { class: 'as-input', rows: 1, 'aria-label': t('as.input'), spellcheck: true, role: 'combobox', 'aria-expanded': 'false', 'aria-autocomplete': 'list', 'aria-controls': 'as-menu-list' });
  const send = el('button', { type: 'submit', class: 'as-send', 'aria-label': t('as.send'), title: t('as.send') }, icon('up'));
  const modeButton = (key, value) => el('button', { type: 'button', role: 'radio', text: t(key), onclick: () => { setMode(value); input.focus(); } });
  const askMode = modeButton('as.ask', false), actMode = modeButton('as.act', true);
  const mode = el('div', { class: 'as-mode', role: 'radiogroup', 'aria-label': t('as.mode') }, askMode, actMode);
  mode.addEventListener('keydown', (e) => {
    if (!e.key.startsWith('Arrow')) return;
    e.preventDefault();
    setMode(!act);
    (act ? actMode : askMode).focus();
  });
  const hint = el('p', { class: 'as-hint' });
  const box = el('form', { class: 'as-box', onsubmit: (e) => { e.preventDefault(); submit(); } },
    chips, input, el('div', { class: 'as-row' }, mode, send));
  box.addEventListener('pointerdown', (e) => {
    if (e.target === box || e.target === chips || e.target.classList.contains('as-row')) { e.preventDefault(); input.focus(); }
  });

  const picker = createPicker(ctx, { close: () => input.focus(), settings: openSettings, changed: () => { if (!turns) drawEmpty(); } });
  const composer = el('div', { class: 'as-composer' }, menuBox, box, hint, picker.foot);
  const dock = el('div', { class: 'as-dock' }, down, status, askBox, picker.panel, composer);
  const main = el('div', { class: 'as-main' },
    el('header', { class: 'as-head' }, el('span', { class: 'as-name', text: t('as.name') }),
      iconButton('as.new', 'fresh', reset), iconButton('as.close', 'close', () => api.close())),
    thread, dock, live);

  const railIcon = el('span', { class: 'as-ring' });
  const railBar = el('div', { class: 'as-rail', hidden: true },
    el('button', { type: 'button', class: 'as-ib', 'aria-label': t('as.open'), title: t('as.open'), onclick: () => api.open() }, railIcon),
    el('button', { type: 'button', class: 'as-ib as-rail-stop', 'aria-label': t('as.stop'), title: t('as.stop'), onclick: stopTurn }, stopIcon()),
    el('button', { type: 'button', class: 'as-ib as-rail-close', 'aria-label': t('as.close'), title: t('as.close'), onclick: () => { rail = false; place(); } }, icon('close')));
  root.replaceChildren(grip, main, railBar);

  // ---- Breite. Die Spalte sagt selbst, wie viel Platz sie braucht.
  const widest = () => Math.max(WIDTH.min, Math.min(WIDTH.max, innerWidth - 320));
  let told = '';
  function place() {
    const w = open ? Math.round(Math.min(widest(), Math.max(WIDTH.min, width))) : rail ? WIDTH.rail : 0;
    root.hidden = !w;
    root.style.width = `${w}px`;
    main.hidden = !open;
    grip.hidden = !open;
    railBar.hidden = open || !rail;
    grip.setAttribute('aria-valuenow', w);
    // Bliebe daneben zu wenig von der Seite, legt sich die Spalte darüber.
    const over = open && innerWidth - w < 320, now = `${w}|${over}`;
    root.classList.toggle('as-over', over);
    if (now !== told) call('layout.set', over ? { right: 0, over: w } : { right: w, over: 0 });
    told = now;
  }
  function resize(w, save) {
    width = Math.min(WIDTH.max, Math.max(WIDTH.min, w));
    place();
    if (save) localStorage.setItem(KEEP, Math.round(width));
  }
  grip.addEventListener('pointerdown', (e) => {
    if (e.button) return;
    e.preventDefault();
    grip.setPointerCapture(e.pointerId);
    const from = e.clientX, was = root.offsetWidth;
    let frame = 0, x = from;
    const move = (e) => { x = e.clientX; frame ||= requestAnimationFrame(() => { frame = 0; resize(was + from - x); }); };
    const end = () => {
      grip.removeEventListener('pointermove', move);
      grip.removeEventListener('lostpointercapture', end);
      cancelAnimationFrame(frame);
      root.removeAttribute('data-drag');
      resize(was + from - x, true);
    };
    root.setAttribute('data-drag', '');
    grip.addEventListener('pointermove', move);
    grip.addEventListener('lostpointercapture', end);
  });
  grip.addEventListener('dblclick', () => resize(WIDTH.start, true));
  grip.addEventListener('keydown', (e) => {
    const step = { ArrowLeft: 20, ArrowRight: -20 }[e.key];
    if (step) { e.preventDefault(); resize(root.offsetWidth + step, true); }
    if (e.key === 'Home' || e.key === 'End') { e.preventDefault(); resize(e.key === 'Home' ? WIDTH.max : WIDTH.min, true); }
  });
  addEventListener('resize', () => { if (open) place(); });

  // ---- Leiste über der Eingabe: Marken, Modus, Hinweis
  function chip(content, title, label, remove) {
    return el('span', { class: 'as-chip', title }, ...content,
      el('button', { type: 'button', 'aria-label': t('as.remove', { name: label }), title: t('as.remove', { name: label }), onclick: () => { remove(); drawChips(); input.focus(); } }, icon('close')));
  }
  function drawChips() {
    extra = extra.filter((id) => tabOf(id));
    if (marked && marked.tab !== active) marked = null;
    const list = attached();
    const page = isWeb(current()?.url);
    const others = tabs.filter((x) => isWeb(x.url) && !list.includes(x.id) && x.id !== active);
    chips.replaceChildren(
      ...list.map((id) => {
        const tab = tabOf(id);
        return chip([favicon(tab), el('span', { class: 'as-chip-text', text: name(tab) })], `${name(tab)}\n${tab.url}`, name(tab), () => { if (id === active) { withPage = false; extra = extra.filter((x) => x !== id); } else extra = extra.filter((x) => x !== id); });
      }),
      ...(marked ? [chip([icon('mark'), el('span', { class: 'as-chip-text', text: t('as.marked', { text: marked.text.trim().replace(/\s+/g, ' ').slice(0, 80) }) })], marked.text.slice(0, 600), t('as.marked', { text: marked.text.slice(0, 40) }), () => { marked = null; })] : []),
      ...(page && !withPage && !list.includes(active) ? [el('button', { type: 'button', class: 'as-ghost', title: t('as.page_tip'), onclick: () => { withPage = true; drawChips(); input.focus(); } }, icon('plus'), el('span', { text: t('as.add_page') }))] : []),
      ...(others.length ? [el('button', { type: 'button', class: 'as-ghost', title: t('as.add_tab_long'), 'aria-label': t('as.add_tab_long'), onclick: insertAt }, icon('plus'), el('span', { text: t('as.add_tab') }))] : []));
    chips.hidden = !chips.children.length;
    input.placeholder = t(act ? 'as.ph_act' : list.length > 1 ? 'as.ph_tabs' : list.length ? 'as.ph_page' : 'as.ph_none');
  }
  function setMode(value) {
    act = value;
    for (const [b, on] of [[askMode, !act], [actMode, act]]) { b.setAttribute('aria-checked', on); b.tabIndex = on ? 0 : -1; }
    box.toggleAttribute('data-act', act);
    say(act ? t('as.act_hint') : t('as.keys'));
    drawChips();
  }
  let hintTimer;
  function say(text, warn = false) {
    clearTimeout(hintTimer);
    hint.textContent = text;
    hint.toggleAttribute('data-warn', warn);
    if (warn) { live.textContent = text; hintTimer = setTimeout(() => say(t(act ? 'as.act_hint' : 'as.keys')), 6000); }
  }
  const ready = () => send.toggleAttribute('data-ready', !!input.value.trim() && !turn);

  // ---- Auswahlliste für @ und /
  function insertAt() {
    const at = input.selectionStart, before = input.value.slice(0, at);
    input.setRangeText(before && !/\s$/.test(before) ? ' @' : '@', at, input.selectionEnd, 'end');
    input.focus();
    updateMenu();
  }
  function updateMenu() {
    const before = input.value.slice(0, input.selectionStart);
    const slash = /^\/([^\n]*)$/.exec(before);
    const at = /(?:^|\s)@([^@\n]{0,40})$/.exec(before);
    if (at) return showTabs(at[1], before.length - at[1].length - 1);
    if (slash) {
      const q = plain(slash[1]);
      const all = commands(ctx.settings, t);
      const hits = all.filter((c) => plain(c.name).includes(q)).sort((a, b) => plain(b.name).startsWith(q) - plain(a.name).startsWith(q));
      if (hits.length || !slash[1].includes(' ')) {
        return showMenu({
          kind: 'command', none: t('as.no_command'),
          items: hits.map((c) => ({ text: c.name, side: c.hint, pick: () => runCommand(c, ''), complete: () => { input.value = `/${c.name} `; closeMenu(); ready(); } })),
        });
      }
    }
    closeMenu();
  }
  function showTabs(query, from, compare = menu?.compare) {
    const q = plain(query.trim());
    const web = tabs.filter((x) => isWeb(x.url));
    const hits = web.filter((x) => plain(`${x.title} ${hostOf(x.url)}`).includes(q));
    // „a@b.at“ und ähnliche Texte sollen keine leere Liste hinterlassen.
    if (!hits.length && query.length > 2 && web.length) return closeMenu();
    const list = attached();
    showMenu({
      kind: 'tab', compare, none: t(web.length ? 'as.no_tab' : 'as.no_tabs'),
      items: hits.map((x) => ({
        tab: x, text: name(x), side: x.id === active ? t('as.this_page') : hostOf(x.url), checked: list.includes(x.id),
        pick: () => {
          const has = attached().includes(x.id);
          if (x.id === active) { withPage = !has; extra = extra.filter((id) => id !== x.id); } else extra = has ? extra.filter((id) => id !== x.id) : [...extra, x.id];
          drawChips();
          if (compare) return showTabs(query, from, true);
          input.setRangeText('', from, from + 1 + query.length, 'end');
          closeMenu(); ready(); input.focus();
        },
      })),
      foot: compare && el('button', {
        type: 'button', class: 'as-solid', text: t('as.compare_n', { n: list.length }), 'aria-disabled': list.length < 2 ? 'true' : null,
        onclick: () => (attached().length < 2 ? say(t('as.need_two'), true) : submit()),
      }),
    });
  }
  function showMenu(next) {
    const keep = menu?.kind === next.kind ? Math.min(menu.at, next.items.length - 1) : 0;
    menu = { ...next, at: Math.max(0, keep) };
    picker.hide();
    const list = el('div', { class: 'as-list', role: 'listbox', id: 'as-menu-list', 'aria-multiselectable': menu.kind === 'tab' ? 'true' : null });
    menu.items.forEach((item, i) => list.append(el('div', {
      class: 'as-item', role: 'option', id: `as-opt-${i}`, 'aria-selected': menu.kind === 'tab' ? String(!!item.checked) : String(i === menu.at),
      onpointermove: () => { if (menu.at !== i) { menu.at = i; mark(false); } },
      onpointerdown: (e) => e.preventDefault(),
      onclick: item.pick,
    }, item.tab && favicon(item.tab), el('span', { class: 'as-item-text', text: item.text }), el('span', { class: 'as-item-side', text: item.side }), item.checked && icon('check'))));
    if (!menu.items.length) list.append(el('p', { class: 'as-none', text: menu.none }));
    const scroll = menuBox.querySelector('.as-list')?.scrollTop ?? 0;
    menuBox.replaceChildren(list, ...(menu.foot ? [el('div', { class: 'as-menu-foot' }, menu.foot)] : []));
    menuBox.hidden = false;
    list.scrollTop = scroll;
    input.setAttribute('aria-expanded', 'true');
    mark(true);
  }
  function mark(scroll) {
    [...menuBox.querySelectorAll('.as-item')].forEach((node, i) => {
      node.toggleAttribute('data-at', i === menu.at);
      if (menu.kind !== 'tab') node.setAttribute('aria-selected', i === menu.at);
      if (i === menu.at) { input.setAttribute('aria-activedescendant', node.id); if (scroll) node.scrollIntoView({ block: 'nearest' }); }
    });
  }
  function closeMenu() {
    menu = null;
    menuBox.hidden = true;
    menuBox.replaceChildren();
    input.setAttribute('aria-expanded', 'false');
    input.removeAttribute('aria-activedescendant');
  }

  input.addEventListener('input', () => { ready(); updateMenu(); });
  input.addEventListener('keydown', (e) => {
    if (e.isComposing) return;
    if (menu) {
      const n = menu.items.length;
      if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && n) { e.preventDefault(); menu.at = (menu.at + (e.key === 'ArrowDown' ? 1 : n - 1)) % n; return mark(true); }
      if (e.key === 'Enter' && !e.shiftKey && n) { e.preventDefault(); return e.ctrlKey && menu.compare ? submit() : menu.items[menu.at].pick(); }
      if (e.key === 'Tab' && !e.shiftKey && menu.items[menu.at]?.complete) { e.preventDefault(); return menu.items[menu.at].complete(); }
      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); return closeMenu(); }
    }
    if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); submit(); }
  });
  composer.addEventListener('focusout', (e) => { if (menu && !composer.contains(e.relatedTarget)) closeMenu(); });

  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || e.defaultPrevented || e.isComposing || !open) return;
    // Eine Freigabefrage hört auch dann auf Escape, wenn gerade nichts den Fokus hat.
    if (!root.contains(e.target) && !(ask && e.target === document.body)) return;
    e.preventDefault();
    if (ask) return void ask.view.deny();
    if (picker.visible()) return picker.hide(true);
    api.close();
  });

  // ---- Senden
  function submit() {
    const text = input.value.trim();
    if (!text) return input.focus();
    if (turn) return;
    const hit = parse(text, commands(ctx.settings, t));
    if (hit) return runCommand(hit.command, hit.rest);
    ask_({ label: text, text });
  }
  function runCommand(command, rest) {
    if (turn) return;
    const clean = rest.replace(/(^|\s)@$/, '').trim();
    if (command.id === 'compare' && attached().length < 2) {
      input.value = `/${command.name} @`;
      input.focus();
      ready();
      return showTabs('', input.value.length - 1, true);
    }
    if (command.page && !attached().length && !marked && !clean) { input.value = ''; closeMenu(); return say(t('as.need_page'), true); }
    ask_({ label: clean ? `${command.name}: ${clean}` : command.name, text: clean ? `${command.prompt}\n\n${clean}` : command.prompt, act: command.id ? false : undefined });
  }
  function ask_({ label, text, act: how = act }) {
    if (turn) return;
    closeMenu();
    const list = attached();
    const q = { label, text, tabs: list, act: how, selection: marked?.text };
    marked = null;
    input.value = '';
    drawChips();
    start(q);
  }

  function start(q, replace) {
    if (!turns++) thread.replaceChildren();
    replace?.remove();
    const body = el('div', { class: 'as-body' });
    const sources = q.tabs.map(tabOf).filter(Boolean).map((tab) => el('span', { class: 'as-source', title: tab.url }, favicon(tab), el('span', { text: name(tab) })));
    if (q.selection) sources.push(el('span', { class: 'as-source', title: q.selection.slice(0, 600) }, icon('mark'), el('span', { text: t('as.marked', { text: q.selection.trim().replace(/\s+/g, ' ').slice(0, 80) }) })));
    const node = el('article', { class: 'as-turn' },
      el('h2', { class: 'as-question', dir: 'auto', text: q.label, title: q.text === q.label ? null : q.text }),
      el('div', { class: 'as-sources' }, ...(sources.length ? sources : [el('span', { class: 'as-source', text: t('as.sent_none') })])),
      body);
    thread.append(node);
    turn = { q, node, body, parts: [], spoke: false, steps: new Map(), cites: new Map(), stopping: false };
    turn.hooks = hooksFor(turn);
    follow = true;
    limit = !q.act;
    ready();
    drawStatus();
    toEnd();
    const mine = turn;
    // `ai.send` antwortet sofort, der Rest kommt über Ereignisse.
    call('ai.send', { chat, text: q.text, tabs: q.tabs, act: q.act, ...(q.selection ? { selection: q.selection } : {}) })
      .catch((e) => finish(mine, { kind: 'other', message: e.message }));
  }

  function hooksFor(owner) {
    return {
      t,
      link: (url) => ctx.newTab(url),
      cite(tab, quote) {
        const key = `${tab}|${quote}`;
        if (!owner.cites.has(key)) owner.cites.set(key, owner.cites.size + 1);
        const n = owner.cites.get(key);
        const b = el('button', { type: 'button', class: 'as-cite', 'aria-label': t('as.cite', { n }), text: n });
        b.addEventListener('click', () => jump(tab, quote));
        b.addEventListener('pointerenter', () => tip.show(b, tab, quote));
        b.addEventListener('focus', () => tip.show(b, tab, quote));
        b.addEventListener('pointerleave', tip.hide);
        b.addEventListener('blur', tip.hide);
        return b;
      },
    };
  }
  async function jump(id, quote) {
    tip.hide();
    if (!tabOf(id)) return say(t('as.cite_gone'), true);
    try {
      if (id !== active) await call('tab.select', { id });
      await call('ai.jump', { tab: id, quote });
    } catch { say(t('as.cite_missing'), true); }
  }
  const tip = (() => {
    const node = el('div', { class: 'as-tip', role: 'tooltip', hidden: true });
    main.append(node);
    return {
      show(b, id, quote) {
        const tab = tabOf(id);
        node.replaceChildren(el('span', { class: 'as-tip-quote', dir: 'auto', text: quote }), el('span', { class: 'as-tip-tab', text: tab ? name(tab) : t('as.cite_gone') }));
        node.hidden = false;
        const r = b.getBoundingClientRect(), m = main.getBoundingClientRect();
        const left = Math.max(12, Math.min(m.width - node.offsetWidth - 12, r.left - m.left - 24));
        const above = r.top - m.top - node.offsetHeight - 6;
        node.style.left = `${left}px`;
        node.style.top = `${above > 8 ? above : r.bottom - m.top + 6}px`;
      },
      hide: () => { node.hidden = true; },
    };
  })();

  // ---- Antwort. Text kommt stoßweise an und läuft gleichmäßig ein.
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  let frame = 0, before = 0;
  function part(owner, type) {
    let last = owner.parts.at(-1);
    if (last?.type === type) return last;
    if (last?.type === 'text') { last.shown = last.text.length; last.draw(last.text, false); }
    if (type === 'text') {
      const node = el('div', { class: 'as-md' });
      last = { type, node, text: '', shown: 0, draw: stream(node, owner.hooks) };
    } else last = { type, ...stepList(owner) };
    owner.parts.push(last);
    owner.body.append(last.node);
    return last;
  }
  function run(now) {
    frame = 0;
    const p = turn?.parts.at(-1);
    if (p?.type !== 'text' || p.shown >= p.text.length) return;
    const rest = p.text.length - p.shown;
    const time = Math.min(64, now - before);
    before = now;
    p.shown = calm.matches ? p.text.length : Math.min(p.text.length, p.shown + Math.max(1, Math.round((rest * time) / 180)));
    const code = p.text.charCodeAt(p.shown - 1);
    if (code >= 0xd800 && code < 0xdc00 && p.shown < p.text.length) p.shown++;
    p.draw(p.text.slice(0, p.shown), true);
    stick();
    if (p.shown < p.text.length) frame = requestAnimationFrame(run);
  }
  on('ai.text', (d) => {
    if (d.chat !== chat || !turn || turn.stopping) return;
    const p = part(turn, 'text');
    // Leerzeilen vor dem ersten Wort weg.
    p.text = p.text ? p.text + d.text : d.text.trimStart();
    turn.spoke = true;
    if (statusText.dataset.key === 'as.thinking') drawStatus();
    if (!frame) { before = performance.now() - 16; frame = requestAnimationFrame(run); }
  });

  function stepList(owner) {
    const list = el('ol', { class: 'as-steps' });
    const more = el('button', { type: 'button', class: 'as-more', hidden: true, 'aria-expanded': 'false' });
    const node = el('div', { class: 'as-stepbox' }, list, more);
    // Beim Fragen reicht die letzte Zeile, beim Erledigen zählt jede.
    node.toggleAttribute('data-short', !owner.q.act);
    more.addEventListener('click', () => {
      const short = node.toggleAttribute('data-short');
      more.setAttribute('aria-expanded', String(!short));
      more.textContent = short ? t('as.steps', { n: list.children.length }) : t('as.steps_less');
    });
    return {
      node,
      add(label) {
        const li = el('li', { class: 'as-step' }, el('span', { class: 'as-step-icon' }), el('span', { class: 'as-step-text', text: label }));
        list.append(li);
        more.hidden = owner.q.act || list.children.length < 2;
        if (node.hasAttribute('data-short')) more.textContent = t('as.steps', { n: list.children.length });
        return li;
      },
    };
  }
  function setStep(li, state, label) {
    li.dataset.state = state;
    if (label) li.querySelector('.as-step-text').textContent = label;
    const kind = { done: 'check', failed: 'close', stopped: 'dash' }[state];
    li.querySelector('.as-step-icon').replaceChildren(kind ? icon(kind) : el('span', { class: 'as-ring' }));
  }
  on('ai.step', (d) => {
    if (d.chat !== chat || !turn || turn.stopping) return;
    let li = turn.steps.get(d.id);
    if (!li) turn.steps.set(d.id, li = part(turn, 'steps').add(d.label));
    setStep(li, d.state, d.label);
    stick();
  });

  on('ai.acting', (d) => { acting = d.on ? d.tab : 0; drawStatus(); });

  function drawStatus() {
    const running = !!turn;
    const key = !turn ? '' : turn.stopping ? 'as.stopping' : ask ? 'as.waiting' : acting || turn.q.act ? 'as.working_any' : turn.spoke ? 'as.answering' : 'as.thinking';
    status.hidden = !running;
    statusText.dataset.key = key;
    const tab = key === 'as.working_any' && tabOf(acting);
    statusText.replaceChildren(tab
      ? el('button', { type: 'button', class: 'as-tablink', title: t('as.show_tab'), text: t('as.working', { tab: name(tab) }), onclick: () => call('tab.select', { id: tab.id }) })
      : key ? t(key) : '');
    status.toggleAttribute('data-wait', key === 'as.waiting');
    root.toggleAttribute('data-acting', !!acting);
    railIcon.replaceChildren(...(running ? [] : [icon('check')]));
    railIcon.className = running ? 'as-ring' : 'as-rail-done';
    railBar.toggleAttribute('data-running', running);
    railBar.toggleAttribute('data-wait', !!ask);
  }

  // ---- Freigaben: eine nach der anderen, nie von selbst beantwortet
  on('ai.ask', (d) => {
    if (d.chat !== chat || !turn || turn.stopping) return void call('ai.answer', { request: d.request, decision: 'deny' }).catch(() => {});
    asks.push(d);
    if (!ask) nextAsk();
  });
  function nextAsk() {
    const d = asks.shift();
    if (!d) return;
    if (!open) api.open(undefined, true);
    // Im Vollbild ist die Spalte sonst verdeckt.
    dispatchEvent(new Event('ask-wanted'));
    picker.hide();
    closeMenu();
    composer.hidden = true;
    askBox.hidden = false;
    const owner = turn;
    ask = {
      view: showAsk(askBox, d, {
        brand: outer.state.brand,
        answer: async (decision) => {
          // Vor dem Absenden notieren, sonst steht die Freigabe hinter dem, was sie ausgelöst hat.
          const what = t('ask.on', { what: actionName(d, decision), host: d.host || t('ask.no_host') });
          const log = part(owner, 'steps').add('');
          setStep(log, decision === 'deny' ? 'stopped' : 'done', t(decision === 'deny' ? 'ask.log_no' : 'ask.log_yes', { what }));
          try { await call('ai.answer', { request: d.request, decision }); } catch (e) { log.remove(); throw e; }
          // Inzwischen gestoppt oder neues Gespräch: Dann ist die Frage schon weg.
          if (turn !== owner || owner.stopping) return;
          closeAsk();
          if (asks.length) nextAsk(); else input.focus();
          stick();
        },
      }),
    };
    live.textContent = t('as.waiting');
    drawStatus();
    stick();
  }
  function closeAsk() {
    ask?.view.close();
    ask = null;
    askBox.hidden = true;
    composer.hidden = false;
    drawStatus();
  }

  // ---- Ende
  function stopTurn() {
    if (!turn || turn.stopping) return;
    const mine = turn;
    mine.stopping = true;
    asks = [];
    // Sofort heißt sofort: Was noch nicht zu sehen war, kommt auch nicht mehr nach.
    cancelAnimationFrame(frame);
    frame = 0;
    const p = mine.parts.at(-1);
    if (p?.type === 'text') p.text = p.text.slice(0, p.shown);
    const focus = root.contains(document.activeElement);
    closeAsk();
    if (focus && open) input.focus();
    call('ai.stop', { chat }).catch(() => {});
    // Kommt kein `ai.done`, beginnt die nächste Frage ein frisches Gespräch, damit sich nichts mischt.
    setTimeout(() => { if (turn === mine) { finish(mine, { kind: 'stopped' }); call('ai.reset', { chat }).catch(() => {}); chat = newChat(); } }, 4000);
  }
  on('ai.done', (d) => { if (d.chat === chat && turn) finish(turn, turn.stopping ? { kind: 'stopped' } : d.error); });

  function finish(mine, error) {
    if (turn !== mine) return;
    cancelAnimationFrame(frame);
    frame = 0;
    const p = mine.parts.at(-1);
    if (p?.type === 'text') p.draw(p.text, false);
    for (const li of mine.steps.values()) if (li.dataset.state === 'running') setStep(li, error ? 'stopped' : 'done');
    asks = [];
    if (ask) { closeAsk(); input.focus(); }
    turn = null;
    acting = 0;
    const text = withoutCites(mine.parts.filter((x) => x.type === 'text').map((x) => x.text).join('\n\n')).trim();
    if (error?.kind === 'stopped') mine.body.append(el('p', { class: 'as-note', text: t('as.stopped') }));
    else if (error) mine.body.append(problem(mine, error));
    else if (!text && !mine.steps.size) mine.body.append(problem(mine, { kind: 'empty' }));
    if (text) mine.node.append(el('div', { class: 'as-after' }, copyButton(t, () => text)));
    live.textContent = t(error?.kind === 'stopped' ? 'as.stopped' : error ? 'as.err.other' : 'as.finished');
    drawStatus();
    ready();
    stick();
  }

  function problem(mine, { kind, message }) {
    const provider = picker.provider();
    const who = provider ? providerName(provider) : t('as.err.provider');
    const again = el('button', { type: 'button', class: 'as-line', text: t('as.retry'), onclick: () => { if (!turn) start(mine.q, mine.node); } });
    const settings = (key) => el('button', { type: 'button', class: 'as-solid', text: t(key), onclick: openSettings });
    const other = el('button', { type: 'button', class: 'as-solid', text: t('as.other'), onclick: () => picker.show() });
    const byKey = provider?.needs === 'key', plan = provider?.id === 'codex';
    const usage = el('button', { type: 'button', class: 'as-solid', text: t('as.usage'), onclick: () => ctx.newTab(USAGE) });
    const [title, text, ...buttons] = {
      auth: [t('as.err.auth'), t(byKey ? 'as.err.auth_key' : 'as.err.auth_login', { name: who }), byKey ? settings('as.err.key_button') : plan ? settings('as.err.sign_in') : again, byKey || plan ? again : other],
      limit: [t('as.err.limit'), t('as.err.limit_text', { name: who }), ...(plan ? [usage] : []), other, again],
      offline: [t('as.err.offline', { name: who }), t(isLocal(provider?.id) ? 'as.err.offline_local' : 'as.err.offline_text', { name: who }), again, other],
      missing: [t('as.err.missing', { name: who }), t('as.err.missing_text'), other, again],
      empty: [t('as.err.other'), t('as.empty_answer'), again],
    }[kind] ?? [t('as.err.other'), '', again, settings('as.err.settings')];
    // Genau ein gefüllter Knopf, der wahrscheinlichste nächste Schritt.
    buttons.forEach((b, i) => { b.className = i ? 'as-line' : 'as-solid'; });
    picker.refresh();
    return el('div', { class: 'as-problem', role: 'alert' }, el('strong', { text: title }), text && el('p', { text }),
      message && (text ? el('details', {}, el('summary', { text: t('as.err.says') }), el('p', { class: 'as-says', text: message })) : el('p', { class: 'as-says', text: message })),
      el('div', { class: 'as-buttons' }, ...buttons));
  }

  function openSettings() { ctx.newTab('pellucid:settings'); }

  function reset() {
    if (turn) call('ai.stop', { chat }).catch(() => {});
    call('ai.reset', { chat }).catch(() => {});
    cancelAnimationFrame(frame);
    frame = 0;
    turn = null; asks = []; acting = 0; turns = 0; extra = []; marked = null; withPage = true;
    chat = newChat();
    closeAsk();
    closeMenu();
    input.value = '';
    setMode(false);
    drawEmpty();
    drawStatus();
    ready();
    down.hidden = true;
    input.focus();
  }

  // ---- Mitlaufen: am Ende bleiben, bis die Frage oben ansteht. Wer hochscrollt, wird in Ruhe gelassen.
  const gap = () => thread.scrollHeight - thread.clientHeight - thread.scrollTop;
  function setTop(v) {
    const top = Math.max(0, Math.min(v, thread.scrollHeight - thread.clientHeight));
    if (Math.abs(top - thread.scrollTop) < 1) return;
    moving = true;
    thread.scrollTop = top;
  }
  function toEnd(user) {
    follow = true;
    setTop(thread.scrollHeight);
    if (user) input.focus();
    down.hidden = true;
  }
  function stick() {
    if (follow && turn && limit) {
      const top = turn.node.offsetTop - thread.offsetTop - 8;
      const max = thread.scrollHeight - thread.clientHeight;
      if (max > top) { if (thread.scrollTop < top) setTop(top); follow = false; }
    }
    if (follow) setTop(thread.scrollHeight);
    down.hidden = gap() < 32;
  }
  // Die Absicht zählt sofort, sonst zieht das nächste Textstück wieder nach unten.
  thread.addEventListener('wheel', (e) => { if (e.deltaY < 0) follow = false; }, { passive: true });
  thread.addEventListener('keydown', (e) => { if (['PageUp', 'ArrowUp', 'Home'].includes(e.key)) follow = false; });
  thread.addEventListener('pointerdown', () => { follow = false; });
  thread.addEventListener('scroll', () => {
    if (moving) { moving = false; } else if (gap() < 24) { follow = true; limit = false; } else follow = false;
    down.hidden = gap() < 32;
    tip.hide();
  }, { passive: true });
  new ResizeObserver(() => { if (follow && turns) setTop(thread.scrollHeight); down.hidden = !turns || gap() < 32; }).observe(thread);

  // ---- Leerer Zustand: die offene Seite und was man mit ihr tun kann
  function drawEmpty() {
    if (turns) return;
    const tab = current(), web = isWeb(tab?.url);
    const missing = picker.missing();
    const list = missing ? [] : suggestions(tab, tabs.filter((x) => isWeb(x.url)), ctx.settings, t);
    thread.replaceChildren(el('div', { class: 'as-empty' },
      el('h2', { class: 'as-title', dir: 'auto', text: web ? name(tab) : t('as.empty_title') }),
      web ? el('p', { class: 'as-where' }, favicon(tab), el('span', { text: hostOf(tab.url) })) : el('p', { class: 'as-where', text: t('as.empty_text') }),
      missing && el('div', { class: 'as-problem' }, el('strong', { text: missing.id ? t('as.setup_title', { name: providerName(missing) }) : t('as.setup_none') }),
        el('p', { text: t('as.setup_text') }), el('div', { class: 'as-buttons' }, el('button', { type: 'button', class: 'as-solid', text: t('as.setup'), onclick: openSettings }))),
      list.length > 0 && el('div', { class: 'as-suggest' }, ...list.map((s) => el('button', { type: 'button', onclick: () => {
        // Ein Vorschlag bezieht sich auf die offene Seite, also hängt sie dann auch dran.
        withPage = true;
        drawChips();
        s.command ? runCommand(s.command, '') : ask_({ label: s.label, text: s.text, act: false });
      } }, el('span', { text: s.label }))))));
  }

  // ---- Ereignisse der App
  const tabsChanged = () => { drawChips(); drawEmpty(); if (menu?.kind === 'tab') updateMenu(); if (acting) drawStatus(); };
  on('tabs', (d) => { ({ tabs, active } = d); tabsChanged(); });
  on('tab', (tab) => { tabs = tabs.map((x) => (x.id === tab.id ? tab : x)); tabsChanged(); });
  on('settings', (all) => { ctx.settings = all; picker.draw(); drawEmpty(); });
  hostSelection(ctx, {
    tab: tabOf,
    columnOpen: () => open,
    marked: (m) => { marked = m; drawChips(); },
    ask: (m) => { marked = m; drawChips(); api.open(); },
    provider: () => picker.target(),
  });

  const api = {
    /** `prompt` wird gleich gestellt. `quiet` lässt den Fokus, wo er ist. */
    open(prompt, quiet) {
      if (!open) {
        open = true; rail = false;
        place();
        picker.refresh();
        thread.scrollTop = thread.scrollHeight;
      }
      if (!quiet && !ask) input.focus();
      if (prompt && !turn) ask_({ label: prompt, text: prompt });
    },
    close() {
      if (!open) return;
      open = false;
      // Solange die KI handelt, bleibt ein schmaler Rest mit Stopp stehen.
      rail = !!turn?.q.act;
      const focused = root.contains(document.activeElement);
      closeMenu();
      picker.hide();
      place();
      if (focused) { document.activeElement?.blur?.(); call('tab.focus').catch(() => {}); }
    },
    toggle() { open ? api.close() : api.open(); },
  };
  setMode(false);
  drawEmpty();
  drawStatus();
  ready();
  place();
  return api;
}
