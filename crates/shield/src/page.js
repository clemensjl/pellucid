// Läuft vor den Skripten der Seite, in jedem Dokument der Website ORIGIN (auch in ihren Rahmen).
// Bekommt nichts von der App und meldet nichts zurück.
((ORIGIN, CSS, RULES, scriptlets) => {
  if (location.origin !== ORIGIN && self.origin !== ORIGIN) return;
  try { scriptlets() } catch {}
  if (CSS) try {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(CSS);
    // Setzt die Seite ihre eigenen Blätter, ist unseres weg. Darum später noch einmal nachsehen.
    const put = () => {
      if (!document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    };
    put();
    addEventListener('DOMContentLoaded', put, { once: true });
    addEventListener('load', put, { once: true });
  } catch {}
  if (!RULES.length) return;

  // Regeln, die CSS allein nicht kann, etwa "Kasten, in dem das Wort Anzeige steht".
  // Wie in uBlock Origin: `exact` vergleicht den ganzen Wert, sonst träfe `0px` auch `300px`.
  const pattern = (text, exact) => {
    const re = /^\/(.+)\/([a-z]*)$/.exec(text);
    if (re) { const r = new RegExp(re[1], re[2].replace('g', '')); return s => r.test(s) }
    return exact ? s => s === text : s => s.includes(text);
  };
  const css = (arg, pseudo) => {
    const at = arg.indexOf(':'), name = arg.slice(0, at).trim(), test = pattern(arg.slice(at + 1).trim(), true);
    return n => n.filter(e => test(getComputedStyle(e, pseudo).getPropertyValue(name)));
  };
  const OPS = {
    'css-selector': arg => (n, first) => first ? [...document.querySelectorAll(arg)]
      : n.flatMap(e => /^\s*[+~]/.test(arg) ? [...e.parentElement?.querySelectorAll(`:scope > :nth-child(${[...e.parentElement.children].indexOf(e) + 1})${arg}`) ?? []]
        : /^\s*>/.test(arg) ? [...e.querySelectorAll(':scope ' + arg)]
        : /^\s/.test(arg) ? [...e.querySelectorAll(arg)] : e.matches(arg) ? [e] : []),
    'has-text': arg => { const t = pattern(arg); return n => n.filter(e => t(e.textContent)) },
    'matches-attr': arg => {
      const [name, value] = arg.split(/=(.*)/s).map(p => p?.replace(/^"|"$/g, ''));
      const byName = pattern(name, true), byValue = value ? pattern(value, true) : () => true;
      return n => n.filter(e => [...e.attributes].some(a => byName(a.name) && byValue(a.value)));
    },
    'matches-css': arg => css(arg),
    'matches-css-before': arg => css(arg, '::before'),
    'matches-css-after': arg => css(arg, '::after'),
    'matches-path': arg => { const t = pattern(arg); return (n, first) => t(location.pathname + location.search) ? first ? [document.documentElement] : n : [] },
    'min-text-length': arg => n => n.filter(e => e.textContent.length >= +arg),
    'upward': arg => n => n.flatMap(e => {
      if (!/^\d+$/.test(arg)) return e.parentElement?.closest(arg) ?? [];
      for (let i = +arg; i && e; i--) e = e.parentElement;
      return e ?? [];
    }),
    'xpath': arg => (n, first) => (first ? [document] : n).flatMap(e => {
      const r = document.evaluate(arg, e, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null);
      return Array.from({ length: r.snapshotLength }, (_, i) => r.snapshotItem(i)).filter(x => x.nodeType === 1);
    }),
  };
  const ACTIONS = {
    'remove': () => e => e.remove(),
    'style': arg => e => { for (const d of arg.split(';')) { const [k, v] = d.split(/:(.*)/s); if (v) e.style.setProperty(k.trim(), v.replace(/!\s*important/, '').trim(), 'important') } },
    'remove-attr': arg => e => e.removeAttribute(arg),
    'remove-class': arg => e => e.classList.remove(arg),
  };
  const rules = RULES.flatMap(({ selector, action }) => {
    try {
      const act = action ? ACTIONS[action.type](action.arg) : e => e.style.setProperty('display', 'none', 'important');
      return [{ steps: selector.map(s => OPS[s.type](s.arg)), act, spent: 0 }];
    } catch { return [] }
  });
  const run = () => {
    for (const r of rules) {
      // Eine teure Regel darf die Seite nicht ausbremsen.
      if (r.spent > 200) continue;
      const start = performance.now();
      try {
        let nodes = [];
        r.steps.forEach((step, i) => { nodes = i && !nodes.length ? nodes : step(nodes, !i) });
        new Set(nodes).forEach(r.act);
      } catch { r.spent = Infinity }
      r.spent += performance.now() - start;
    }
  };
  let timer = 0;
  const soon = () => { timer ||= setTimeout(() => { timer = 0; run() }, 100) };
  const begin = () => { run(); new MutationObserver(soon).observe(document, { childList: true, subtree: true }) };
  document.readyState === 'loading' ? addEventListener('DOMContentLoaded', begin, { once: true }) : begin();
})
