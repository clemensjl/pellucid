// Ist diese Seite ein Artikel? Läuft in der eigenen Welt, nach `Readability-readerable.js`.
// Mozillas Prüfung sagt auch bei Startseiten von Zeitungen oft ja. Darum zählt dazu, ob genug Fließtext an einer Stelle steht.
(() => {
  if (!document.body || !/html/.test(document.contentType) || !isProbablyReaderable(document)) return false;
  const typed = !!document.querySelector('meta[property="og:type"][content^="article" i], [itemtype*="schema.org/Article"], [itemtype*="Posting"]')
    || [...document.querySelectorAll('script[type="application/ld+json"]')].some((s) => /"@type"\s*:\s*\[?\s*"(\w*Article|BlogPosting|Report)"/.test(s.textContent.slice(0, 20000)));
  // „object“, „product“, „profile“, „video“: Dort nennt sich die Seite selbst etwas anderes.
  const kind = document.querySelector('meta[property="og:type"]')?.content.toLowerCase() ?? '';
  if (kind && !typed && !/^(website|blog|book|article|news|post)/.test(kind)) return false;
  const home = /^\/([a-z]{2}(-[a-z]{2})?\/?|index\.\w+)?$/i.test(location.pathname) && !location.search;
  // Absätze unter demselben Dach. Kästen dazwischen stören nicht, darum zählt auch die Ebene darüber.
  const roofs = new Map();
  let linked = 0, all = 0;
  for (const p of document.querySelectorAll('p')) {
    const n = p.textContent.trim().length;
    if (n < 60 || p.closest('nav, footer, aside, form, li, [role="dialog"], [aria-hidden="true"]') || !p.getClientRects().length) continue;
    let links = 0;
    for (const a of p.querySelectorAll('a')) links += a.textContent.trim().length;
    all += n; linked += links;
    if (links > n * .6) continue;
    for (let i = 0, el = p.parentElement; i < 3 && el && el !== document.body; i++, el = el.parentElement) {
      const r = roofs.get(el) ?? { chars: 0, count: 0 };
      r.chars += n; r.count++;
      roofs.set(el, r);
    }
  }
  const teasers = [...document.querySelectorAll('article')].filter((a) => !a.parentElement.closest('article') && a.querySelector('h1 a, h2 a, h3 a, h4 a, a h1, a h2, a h3, a h4')).length;
  let best = { chars: 0, count: 0 };
  // Ein Dach über vielen Anreißern ist keine Geschichte.
  for (const [el, r] of roofs) if (r.chars > best.chars && el.querySelectorAll('article').length < 4) best = r;
  if (home && !typed) return best.chars > 6000 && teasers < 3;
  if (teasers > 8 && best.chars < 3000 || linked > all * .5) return false;
  return typed ? best.chars >= 700 && best.count >= 2 : best.chars >= 1500 && best.count >= 4;
})()
