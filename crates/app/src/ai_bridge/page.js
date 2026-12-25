// Augen und Hände der KI in der Seite. Läuft in der eigenen Welt neben `selection.js`, erst wenn die KI gebraucht wird.
// Alles, was von hier zurückkommt, ist Text der Seite und wird in Rust als solcher behandelt.
if (window.top === window && !__pl.look) (() => {
  const pl = __pl, { getter, attr, type } = pl;
  const method = (P, k) => { const f = P[k]; return (o, ...a) => f.apply(o, a); };
  const kids = getter(Node.prototype, 'childNodes'), parent = getter(Node.prototype, 'parentNode'), data = getter(CharacterData.prototype, 'data');
  const shadow = getter(Element.prototype, 'shadowRoot'), tag = getter(Element.prototype, 'tagName'), slot = getter(Element.prototype, 'assignedSlot');
  const rect = method(Element.prototype, 'getBoundingClientRect'), rects = method(Element.prototype, 'getClientRects'), has = method(Element.prototype, 'hasAttribute');
  const doc = (k) => Reflect.get(Document.prototype, k, document);
  const at = method(Document.prototype, 'elementFromPoint');
  const style = (e) => getComputedStyle(e);
  const isEl = (n) => n instanceof Element;
  const up = (e) => slot(e) ?? ((p) => (p instanceof ShadowRoot ? p.host : isEl(p) ? p : null))(parent(e));
  const children = (e) => {
    const s = shadow(e);
    if (s) return [...kids(s)];
    if (e instanceof HTMLSlotElement) { const a = e.assignedNodes({ flatten: true }); if (a.length) return a; }
    return [...kids(e)];
  };
  const squash = (s) => s.replace(/\s+/g, ' ').trim();

  // ---- Text
  const SKIP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'HEAD', 'SVG', 'IFRAME', 'OBJECT', 'EMBED', 'CANVAS', 'VIDEO', 'AUDIO', 'TEXTAREA', 'SELECT', 'DATALIST', 'MATH']);
  const inView = (r) => r.width > 0 && r.height > 0 && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth;

  // Geht durch alles Sichtbare. `on.text(node)`, `on.block()`, `on.enter(el, style)` → false überspringt, `on.leave(el)`.
  function walk(root, on) {
    let budget = 60000;
    const end = performance.now() + 2500;
    const visit = (n, depth, opacity) => {
      if (--budget < 0 || depth > 600 || (budget % 500 === 0 && performance.now() > end)) return;
      if (n instanceof Text) { if (opacity !== null && data(n).trim()) on.text(n); else if (data(n)) on.space?.(); return; }
      if (!isEl(n)) return;
      const name = tag(n).toUpperCase();
      const st = style(n);
      if (st.display === 'none') return;
      const o = (opacity ?? 1) * Number(st.opacity);
      // Unsichtbares gehört nicht in den Text: Dort verstecken Seiten Befehle an die KI.
      if (o < 0.15) return;
      if (st.display !== 'contents' && st.overflow !== 'visible') { const r = rect(n); if (r.width < 2 || r.height < 2) return; }
      const block = !/^(inline|contents|ruby)/.test(st.display) || name === 'BR';
      if (block) on.block();
      if (on.enter?.(n, st) !== false && !SKIP.has(name)) {
        const seen = st.visibility === 'visible' && parseFloat(st.fontSize) >= 4 ? o : null;
        for (const c of children(n)) visit(c, depth + 1, c instanceof Text ? seen : o);
      }
      on.leave?.(n);
      if (block) on.block();
    };
    visit(root, 0, 1);
  }
  function collect(root, accept = () => true, enter) {
    let out = '';
    walk(root, {
      text: (n) => { if (accept(n)) out += data(n).replace(/\s+/g, ' '); },
      space: () => { if (out && !/\s$/.test(out)) out += ' '; },
      block: () => { if (out && !out.endsWith('\n')) out = out.replace(/ +$/, '') + '\n'; },
      enter,
    });
    return out.replace(/\n +/g, '\n').trim();
  }
  pl.read = () => {
    const body = doc('body');
    if (!body) return { url: location.href, title: '', text: '', elements: [], more_below: false };
    const frame = /^(NAV|FOOTER|ASIDE|HEADER)$/;
    const outer = (e) => frame.test(tag(e)) || /^(navigation|banner|contentinfo|complementary)$/.test(attr(e, 'role'));
    const whole = collect(body, undefined, (e) => !outer(e));
    let best = '';
    for (const e of method(Document.prototype, 'querySelectorAll')(document, 'main, [role=main], article')) { const t = collect(e, undefined, (n) => tag(n) === 'HEADER' || !outer(n)); if (t.length > best.length) best = t; }
    const text = best.length > 400 && best.length > whole.length * 0.4 ? best : whole.length > 100 ? whole : collect(body);
    return { url: location.href, title: doc('title'), text: text.slice(0, 400000), elements: [], more_below: false };
  };

  // ---- Elemente
  const ROLES = /^(button|link|checkbox|radio|switch|tab|menuitem|menuitemcheckbox|menuitemradio|option|combobox|textbox|searchbox|treeitem)$/;
  const control = getter(HTMLLabelElement.prototype, 'control');
  const isInput = (e) => e instanceof HTMLInputElement;
  // Hat von sich aus eine Wirkung beim Klick.
  const strong = (e) => (e instanceof HTMLAnchorElement && has(e, 'href')) || (e instanceof HTMLAreaElement) || e instanceof HTMLButtonElement || isInput(e) || e instanceof HTMLSelectElement || e instanceof HTMLTextAreaElement
    || tag(e) === 'SUMMARY' || (e instanceof HTMLLabelElement && !!control(e)) || ROLES.test(attr(e, 'role')) || (e.isContentEditable === true && up(e)?.isContentEditable !== true);
  const weak = (e, st) => has(e, 'onclick') || (st.cursor === 'pointer' && ((p) => !p || style(p).cursor !== 'pointer')(up(e)));
  const climb = (e, test) => { for (let n = e; n; n = up(n)) if (test(n)) return n; return null; };

  const pseudo = (e) => ['::before', '::after'].map((p) => /^"(.*)"$/.exec(getComputedStyle(e, p).content)?.[1] ?? '').filter((t) => /\p{L}/u.test(t)).join(' ');
  function words(e) {
    const images = [];
    const text = collect(e, undefined, (n) => { if (tag(n) === 'IMG') images.push(attr(n, 'alt')); else if (/^svg$/i.test(tag(n))) images.push(attr(n, 'aria-label')); });
    return squash(`${text} ${pseudo(e)}`) || squash(images.join(' '));
  }
  function nameOf(e) {
    const labelled = attr(e, 'aria-labelledby').split(/\s+/).filter(Boolean).map((id) => e.getRootNode().querySelector(`#${CSS.escape(id)}`)).filter(Boolean).map((n) => squash(n.textContent)).join(' ');
    const hidden = [labelled, attr(e, 'aria-label')].map(squash).filter(Boolean);
    let shown;
    if (isInput(e) && /^(submit|button|reset|image)$/.test(type(e))) shown = squash(e.value || attr(e, 'alt') || type(e));
    else if (isInput(e) || e instanceof HTMLSelectElement || e instanceof HTMLTextAreaElement || e.isContentEditable === true) {
      shown = [...(e.labels ?? [])].map(words).join(' ');
      hidden.push(...[attr(e, 'placeholder'), attr(e, 'title')].map(squash).filter(Boolean));
      if (!shown && !hidden.length) hidden.push(attr(e, 'name') || attr(e, 'id'));
    } else { shown = words(e); hidden.push(squash(attr(e, 'title'))); }
    // Sichtbarer Text und Beschriftung für Vorleser können sich widersprechen. Dann zeigt Pellucid beides.
    const extra = [...new Set(hidden.filter((h) => h && !shown.toLowerCase().includes(h.toLowerCase())))];
    return (shown && extra.length ? `${shown} (${extra.join(', ')})` : shown || extra.join(', ')).slice(0, 301);
  }

  const owner = (e) => { const P = [HTMLButtonElement, HTMLInputElement, HTMLTextAreaElement, HTMLSelectElement].find((C) => e instanceof C)?.prototype; return P ? getter(P, 'form')(e) : null; };
  const submitter = (e) => (e instanceof HTMLButtonElement && getter(HTMLButtonElement.prototype, 'type')(e) === 'submit') || (isInput(e) && /^(submit|image)$/.test(type(e)));
  const resolve = (s) => { try { return new URL(s, document.baseURI).href; } catch { return s; } };
  function target(form, by) {
    if (!form) return '';
    const button = by ?? [...getter(HTMLFormElement.prototype, 'elements')(form)].find(submitter);
    if ((button && attr(button, 'formmethod').toLowerCase() === 'dialog') || attr(form, 'method').toLowerCase() === 'dialog') return '';
    const own = button && has(button, 'formaction') ? attr(button, 'formaction') : attr(form, 'action');
    return own.trim() ? resolve(own) : location.href;
  }

  // Formulare bekommen eine Nummer, die nur in diesem Dokument gilt. Die Freigabe zum Ausfüllen hängt daran.
  const forms = new WeakMap(), here = crypto.getRandomValues(new Uint32Array(4)).join('.'); // randomUUID fehlt auf http-Seiten
  let count = 0;
  const formId = (f) => { if (!f) return ''; if (!forms.has(f)) forms.set(f, `${here}-${++count}`); return forms.get(f); };

  // Was im Formular steht, eine Zeile je Feld. Geheime und versteckte Felder fehlen.
  function filled(form, except) {
    if (!form) return [];
    const out = [];
    for (const e of getter(HTMLFormElement.prototype, 'elements')(form)) {
      if (!(isInput(e) || e instanceof HTMLSelectElement || e instanceof HTMLTextAreaElement) || e === except || e.disabled || (isInput(e) && /^(hidden|submit|button|reset|image)$/.test(type(e)))) continue;
      const name = nameOf(e).replace(/[\s:*]+$/, '');
      if (pl.secret(e, name)) continue;
      if (isInput(e) && /^(checkbox|radio)$/.test(type(e))) {
        if (!e.checked) continue;
        const group = e.closest('fieldset')?.querySelector('legend');
        const about = group ? squash(group.textContent).replace(/[\s:*]+$/, '') : '';
        out.push(about ? `${about}: ${name}` : `[x] ${name}`);
      } else {
        const v = e instanceof HTMLSelectElement ? [...e.selectedOptions].map(choice).join(', ') : isInput(e) && type(e) === 'file' ? [...(e.files ?? [])].map((f) => f.name).join(', ') : String(e.value ?? '');
        if (v.trim()) out.push(`${name}: ${v}`);
      }
    }
    return out;
  }

  const choice = (o) => squash(o.text).slice(0, 120);
  function describe(e) {
    // Eine Beschriftung wirkt auf ihr Feld, ein Teil eines Knopfes auf den Knopf.
    const label = climb(e, (n) => n instanceof HTMLLabelElement);
    const real = e instanceof HTMLLabelElement ? control(e) : e;
    const around = [real, climb(up(e), (n) => strong(n) && !(n instanceof HTMLLabelElement)), label && control(label)].filter(Boolean);
    const a = around.find((n) => n instanceof HTMLAnchorElement || n instanceof HTMLAreaElement);
    const raw = a ? attr(a, 'href').trim() : '';
    const href = raw && raw !== '#' ? (/^\s*javascript:/i.test(raw) ? 'javascript:' : resolve(raw)) : '';
    const role = attr(real, 'role');
    const by = around.find((n) => submitter(n) && owner(n));
    const editable = real.isContentEditable === true;
    const what = href ? 'link'
      : isInput(real) ? (/^(checkbox|radio)$/.test(type(real)) ? 'checkbox' : /^(submit|button|reset|image)$/.test(type(real)) ? 'button' : 'input')
      : real instanceof HTMLSelectElement ? 'select' : real instanceof HTMLTextAreaElement || editable ? 'input'
      : /^(checkbox|radio|switch)$/.test(role) ? 'checkbox' : role === 'tab' ? 'tab' : 'button';
    const name = nameOf(e) || (real === e ? '' : nameOf(real));
    const sensitive = around.some((n) => pl.secret(n, what === 'input' || what === 'select' ? name : ''));
    let value = '';
    if (sensitive) value = '';
    else if (what === 'checkbox') value = real.checked || attr(real, 'aria-checked') === 'true' ? 'on' : 'off';
    else if (real instanceof HTMLSelectElement) value = `${real.selectedOptions[0]?.text ?? ''}; options: ${[...real.options].slice(0, 60).map(choice).join(', ')}`.slice(0, 400);
    else if (what === 'input') value = editable ? squash(real.textContent).slice(0, 300) : String(real.value ?? '').slice(0, 300);
    return {
      role: what, name, value, href, submits: !!by, sensitive, page: location.href,
      options: real instanceof HTMLSelectElement && !sensitive ? [...real.options].slice(0, 500).map(choice) : [],
      kind: what === 'link' && has(a, 'download') ? 'download' : isInput(real) ? type(real) : real instanceof HTMLTextAreaElement ? 'textarea' : editable ? 'editable' : '',
      target: by ? target(owner(by), by) : what === 'input' ? target(owner(real)) : '',
      form: formId(owner(by ?? real)),
    };
  }
  const print = (d) => JSON.stringify({ ...d, value: '' });

  // Trifft ein Klick auf diesen Punkt wirklich das Element und nichts, was darüber liegt?
  function deepest(x, y) {
    let e = at(document, x, y);
    for (let s; e && (s = shadow(e)); ) { const i = s.elementFromPoint(x, y); if (!i || i === e) break; e = i; }
    return e;
  }
  const reaches = (from, e) => climb(from, (n) => n === e || strong(n)) === e;
  function point(e) {
    for (const r of [...rects(e)].slice(0, 4)) {
      if (r.width < 3 || r.height < 3) continue;
      for (const [fx, fy] of [[0.5, 0.5], [0.25, 0.5], [0.75, 0.5], [0.1, 0.5], [0.5, 0.2], [0.5, 0.8]]) {
        const x = r.left + r.width * fx, y = r.top + r.height * fy;
        if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) continue;
        const t = deepest(x, y);
        if (t && reaches(t, e)) return { x, y };
      }
    }
    return null;
  }

  // ---- Schnappschuss
  let nodes = new Map(), next = 1;
  const numbers = new WeakMap();
  function scroller() {
    const root = doc('scrollingElement') ?? doc('documentElement');
    if (root.scrollHeight > root.clientHeight + 20) return root;
    return climb(deepest(innerWidth / 2, innerHeight / 2), (n) => n.scrollHeight > n.clientHeight + 20 && /auto|scroll/.test(style(n).overflowY)) ?? root;
  }
  pl.look = () => {
    nodes = new Map();
    const elements = [], range = document.createRange();
    const add = (e) => {
      if (elements.length >= 400 || !point(e)) return false;
      const r = numbers.get(e) ?? next++;
      numbers.set(e, r);
      nodes.set(r, e);
      elements.push({ r, ...describe(e) });
      return true;
    };
    const open = [];
    let inside = 0;
    const body = doc('body');
    const text = !body ? '' : collectView(body, range, {
      enter: (e, st) => {
        const s = strong(e) && !inside;
        const w = !s && !inside && weak(e, st);
        open.push({ e, w, s, count: elements.length });
        // Eine Beschriftung zählt nur, wenn ihr Feld selbst nicht zu sehen ist.
        if (s) { if (!(e instanceof HTMLLabelElement && point(control(e)))) add(e); if (!(e instanceof HTMLLabelElement)) inside++; }
      },
      leave: (e) => {
        const o = open.pop();
        if (o.s && !(e instanceof HTMLLabelElement)) inside--;
        // Nur klickbare Flächen ohne eigene Bedienelemente darin.
        if (o.w && elements.length === o.count && squash(e.textContent).length < 300) add(e);
      },
    });
    const s = scroller();
    return { url: location.href, title: doc('title'), text, elements, more_below: s.scrollTop + s.clientHeight < s.scrollHeight - 20 };
  };
  function collectView(root, range, on) {
    let out = '';
    walk(root, {
      ...on,
      text: (n) => { range.selectNodeContents(n); if (inView(range.getBoundingClientRect())) out += data(n).replace(/\s+/g, ' '); },
      space: () => { if (out && !/\s$/.test(out)) out += ' '; },
      block: () => { if (out && !out.endsWith('\n')) out = out.replace(/ +$/, '') + '\n'; },
    });
    return out.trim().slice(0, 60000);
  }

  // ---- Handeln. Fehler kommen als `{err}` zurück.
  let approved = null, armed = null;
  const find = (r) => { const e = nodes.get(r); return e && e.isConnected ? e : null; };
  pl.inspect = (r) => {
    const e = find(r);
    approved = null;
    if (!e) return { err: 'gone' };
    if (!point(e)) e.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' });
    if (!point(e)) return { err: 'covered' };
    const d = describe(e);
    approved = { r, e, print: print(d) };
    const real = e instanceof HTMLLabelElement ? control(e) : e;
    const by = climb(real, (n) => submitter(n) && owner(n));
    return { r, ...d, filled: by || d.role === 'input' ? filled(owner(by ?? real), d.role === 'input' ? real : null) : [] };
  };
  const still = (r) => approved && approved.r === r && approved.e.isConnected && print(describe(approved.e)) === approved.print;

  // Nur ein paar Sekunden scharf: Bleibt das Entschärfen aus, gehört die Seite von selbst wieder dem Nutzer.
  const fresh = () => !!armed && performance.now() - armed.since < 5000;

  // Hält Eingaben auf, die nicht beim freigegebenen Element ankommen. Vom Skript der Seite erzeugte Ereignisse sind ihre Sache.
  pl.watch = (ev) => {
    if (!fresh() || !ev.isTrusted) return;
    const from = ev.composedPath()[0];
    // Die Eingabetaste löst im Formular selbst einen Klick auf dessen Absende-Knopf aus.
    const form = armed.keys && ev.type === 'click' && isEl(from) && submitter(from) && owner(from);
    const hit = isEl(from) && (armed.keys ? from === armed.e || armed.e.contains(from) || (!!form && form === owner(armed.e)) : reaches(from, armed.e));
    const good = hit && still(armed.r);
    if (!good) { armed.bad = true; ev.preventDefault(); ev.stopImmediatePropagation(); return; }
    if (ev.type === 'mousedown') armed.down = true;
  };
  pl.aim = (r) => {
    if (!still(r)) return { err: 'changed' };
    const p = point(approved.e);
    if (!p) return { err: 'covered' };
    armed = { r, e: approved.e, since: performance.now(), ...p };
    return p;
  };
  // Nach dem Drücken: Nur wenn der Druck beim richtigen Element ankam, wird losgelassen.
  pl.pressed = () => ({ ok: fresh() && armed.down && !armed.bad && still(armed.r) && reaches(deepest(armed.x, armed.y), armed.e) });
  pl.disarm = () => { const a = armed; armed = null; return { bad: !!a?.bad }; };

  const fire = (e) => { for (const t of ['input', 'change']) e.dispatchEvent(new Event(t, { bubbles: true, composed: true })); };
  pl.write = (r, text) => {
    if (!still(r)) return { err: 'changed' };
    const e = approved.e instanceof HTMLLabelElement ? control(approved.e) : approved.e;
    if (pl.secret(e, nameOf(e)) || describe(e).role !== 'input') return { err: 'forbidden' };
    if (isInput(e) && /^(date|time|datetime-local|month|week|color|range)$/.test(type(e))) return { set: true };
    HTMLElement.prototype.focus.call(e);
    if (pl.active() !== e) return { err: 'focus' };
    if (e.isContentEditable === true && !isInput(e)) getSelection().selectAllChildren(e); else e.select();
    if (!still(r)) return { err: 'changed' };
    // Im selben Atemzug wie die Prüfung, sonst könnte die Seite den Fokus vorher in einen fremden Rahmen schieben.
    armed = { r, e, keys: true, since: performance.now() };
    const before = held(e);
    document.execCommand(text ? 'insertText' : 'delete', false, text);
    return pl.active() !== e ? { err: 'focus' } : armed?.bad || (text && held(e) === before && before !== text) ? { err: 'rejected' } : { ok: true };
  };
  const held = (e) => (isInput(e) || e instanceof HTMLTextAreaElement ? e.value : e.textContent);
  pl.set = (r, value) => {
    if (!still(r)) return { err: 'changed' };
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(approved.e, value);
    fire(approved.e);
    return { ok: approved.e.value === value };
  };
  // Absenden, immer ohne echte Eingabetaste: Die Seite könnte den Fokus vorher in einen fremden Rahmen schieben.
  pl.enter = (r) => {
    if (!still(r) || !fresh() || armed.bad || pl.active() !== armed.e) return { err: 'focus' };
    const e = armed.e, form = owner(e);
    const press = (t) => e.dispatchEvent(new KeyboardEvent(t, { key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true, cancelable: true, composed: true }));
    // Viele Seiten behandeln die Taste selbst und halten das Absenden an.
    const go = press('keydown') && press('keypress');
    if (go && form && e.isConnected && owner(e) === form && !(e instanceof HTMLTextAreaElement)) {
      const button = [...getter(HTMLFormElement.prototype, 'elements')(form)].find(submitter);
      if (button) HTMLElement.prototype.click.call(button); else HTMLFormElement.prototype.requestSubmit.call(form);
    }
    press('keyup');
    return { ok: true };
  };
  pl.choose = (r, wanted) => {
    if (!still(r) || !(approved.e instanceof HTMLSelectElement)) return { err: 'changed' };
    const o = [...approved.e.options].find((o) => choice(o) === wanted);
    if (!o || o.disabled) return { err: 'option' };
    approved.e.selectedIndex = o.index;
    fire(approved.e);
    return { ok: true };
  };
  pl.scroll = (down) => { const s = scroller(); s.scrollBy({ top: (down ? 0.85 : -0.85) * Math.min(s.clientHeight, innerHeight), behavior: 'instant' }); return { ok: true }; };

  // ---- Ruhe
  let changed = performance.now();
  const watcher = new MutationObserver(() => { changed = performance.now(); });
  pl.gone.addEventListener('abort', () => watcher.disconnect());
  watcher.observe(document, { subtree: true, childList: true, characterData: true, attributes: true });
  pl.quiet = () => ({ ready: doc('readyState') !== 'loading', done: doc('readyState') === 'complete', idle: performance.now() - changed });

  // ---- Zur Textstelle springen
  const FOLD = { '“': '"', '”': '"', '„': '"', '‟': '"', '«': '"', '»': '"', '’': "'", '‘': "'", '‚': "'", '`': "'", '–': '-', '—': '-', '‑': '-', '−': '-', '‐': '-' };
  const fold = (c) => (/[\s\u00ad\u200b-\u200f\u2060\ufeff]/.test(c) ? '' : (FOLD[c] ?? c).toLowerCase());
  pl.jump = (quote) => {
    let text = '';
    const map = [];
    walk(doc('body'), { block: () => {}, text: (n) => { const d = data(n); for (let i = 0; i < d.length; i++) { const f = fold(d[i]); text += f; for (let k = 0; k < f.length; k++) map.push([n, i]); } } });
    const q = [...quote].map(fold).join('');
    const from = q ? text.indexOf(q) : -1;
    if (from < 0) return { err: 'missing' };
    const [a, ai] = map[from], [b, bi] = map[from + q.length - 1];
    const range = document.createRange();
    range.setStart(a, ai);
    range.setEnd(b, bi + 1);
    if (!pl.sheet) {
      pl.sheet = new CSSStyleSheet();
      pl.sheet.replaceSync('::highlight(pellucid-quote) { background-color: #ffe36e; color: #1a1a1a }');
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, pl.sheet];
    }
    CSS.highlights.set('pellucid-quote', new Highlight(range));
    clearTimeout(pl.fade);
    pl.fade = setTimeout(() => CSS.highlights.delete('pellucid-quote'), 8000);
    a.parentElement.scrollIntoView({ block: 'center', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth' });
    return { ok: true };
  };

  // ---- Markierten Text ersetzen
  pl.replace = (text) => {
    const s = pl.sel;
    if (!s?.editable || !s.node?.isConnected || pl.secret(s.node)) return { err: 'selection' };
    if (s.range) {
      climb(s.node, (n) => n.isContentEditable === true && up(n)?.isContentEditable !== true)?.focus();
      const g = getSelection();
      g.removeAllRanges();
      g.addRange(s.range);
      return g.toString() === s.text && document.execCommand('insertText', false, text) ? { ok: true } : { err: 'selection' };
    }
    if (s.node.value.slice(s.from, s.to) !== s.text) return { err: 'selection' };
    s.node.focus();
    s.node.setSelectionRange(s.from, s.to);
    return pl.active() === s.node && document.execCommand('insertText', false, text) ? { ok: true } : { err: 'selection' };
  };
})();
