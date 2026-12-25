// Freigabefrage. Hier entscheidet ein Mensch über eine Aktion, die eine Website oder die KI
// vorgeschlagen hat. Alles Fremde steht im Wortlaut in Rahmen, Beschriftungen und Knöpfe sind fest.
import { el, literal } from './dom.js';
import { t } from '../i18n.js';

/** So lange nimmt die Frage nichts an, damit kein Klick und kein Enter von vorher trifft. */
const LOCK = 900;
const KNOWN = ['open', 'click', 'type', 'type_submit', 'select', 'download', 'send'];
/** Steht bei einem Klick Text dabei, schickt er ein Formular ab, und das ist sein Inhalt. */
const nameOf = (ask) => (ask.kind === 'site' ? 'site' : ask.action === 'click' && ask.text ? 'submit' : KNOWN.includes(ask.action) ? ask.action : 'other');

export const actionName = (ask, decision) => {
  const name = nameOf(ask);
  if (decision === 'form') return t('ask.did.form');
  if (name === 'send') return t(decision === 'site' ? 'ask.did.send' : 'ask.did.sent');
  if (name === 'site') return t(decision === 'site' ? 'ask.did.site' : 'ask.did.page');
  return t(`ask.do.${name}`, name === 'other' ? { name: '…' } : undefined);
};

/** Rechnername so, wie ihn der Browser anspricht. Verwechselbare Buchstaben werden als xn-- sichtbar. */
function asciiHost(host) {
  // Unverschlüsselte Websites kommen mit `http://` davor, das bleibt sichtbar.
  const open = host.startsWith('http://') ? 'http://' : '';
  try { return open + (new URL(`https://${host.slice(open.length)}`).host || host.slice(open.length)); } catch { return host; }
}

function box(label, text, kind, line) {
  const id = `ask-${kind}`;
  const body = literal(el('div', { class: `ask-box ask-${kind}`, tabindex: 0, role: 'group', 'aria-labelledby': id, dir: 'ltr' }), text, line, t);
  const size = el('span', { class: 'ask-size' });
  const row = el('div', { class: 'ask-row' }, el('div', { class: 'ask-label', id }, el('span', { text: label }), size), body);
  row.measure = () => {
    const more = body.scrollHeight > body.clientHeight + 2;
    const left = body.scrollTop + body.clientHeight < body.scrollHeight - 4;
    size.textContent = more ? t(left ? 'ask.more' : 'ask.length', { n: String(text).length }) : '';
    row.toggleAttribute('data-more', left);
  };
  body.addEventListener('scroll', row.measure, { passive: true });
  return row;
}

/**
 * Zeichnet die Frage in `root`. `answer(decision)` wird höchstens einmal erfolgreich aufgerufen;
 * lehnt es ab, bleibt die Frage stehen. Gibt {close, deny} zurück.
 */
export function showAsk(root, ask, { brand, answer }) {
  const site = ask.kind === 'site';
  const known = nameOf(ask);
  const host = String(ask.host ?? '');
  const boxes = [];
  if (ask.element) boxes.push(box(t(known === 'send' ? 'ask.element_send' : 'ask.element'), ask.element, 'element', true));
  if (ask.text) boxes.push(box(t({ type: 'ask.text_type', type_submit: 'ask.text_both', submit: 'ask.text_submit', open: 'ask.address', download: 'ask.address', site: 'ask.address', send: 'ask.text_send' }[known] ?? 'ask.text'), ask.text, 'text', false));

  let open = false, sent = false;
  const decide = async (decision) => {
    if (!open || sent) return;
    sent = true;
    panel.toggleAttribute('data-sent', true);
    try { await answer(decision); } catch {
      sent = false;
      panel.toggleAttribute('data-sent', false);
      problem.hidden = false;
    }
  };
  const button = (key, decision, cls) => el('button', { type: 'button', class: cls, text: t(key), onclick: () => decide(decision) });
  const deny = button('ask.deny', 'deny', 'as-solid');
  // `site` setzt die App nur bei harmlosen Klicks und beim Betreten einer Website. Fehlt es, gibt es den Knopf nicht.
  const wide = (site || known === 'click' || known === 'send') && ask.site === true;
  // Nur zum Ausfüllen. Das Absenden fragt die App immer.
  const form = !site && ask.form === true;
  const problem = el('p', { class: 'ask-problem', role: 'alert', text: t('ask.failed'), hidden: true });

  const hostNode = literal(el('strong', { class: 'ask-host', dir: 'ltr' }), host ? asciiHost(host) : t('ask.no_host'), true);
  const action = el('span');
  if (known === 'other') literal(action, t('ask.do.other', { name: String(ask.action ?? '').slice(0, 60) }), true);
  else action.textContent = t(`ask.do.${known}`);

  const panel = el('section', { class: 'ask', role: 'alertdialog', 'aria-labelledby': 'ask-title', 'aria-describedby': 'ask-facts' },
    el('h2', { id: 'ask-title', text: t(`ask.${known}`) }),
    el('div', { class: 'ask-facts', id: 'ask-facts' },
      el('div', { class: 'ask-line' }, el('span', { class: 'ask-label', text: t('ask.host') }), hostNode),
      el('div', { class: 'ask-line' }, el('span', { class: 'ask-label', text: t('ask.action') }), action),
      ask.note && el('div', { class: 'ask-line ask-warn' }, el('span', { class: 'ask-label', text: t('ask.note') }), literal(el('strong'), String(ask.note), true)),
      ...boxes,
      boxes.length > 0 && el('p', { class: 'ask-note', text: t('ask.foreign', { brand }) })),
    problem,
    el('div', { class: 'ask-buttons' },
      deny,
      button('ask.once', 'once', 'as-line'),
      form && button('ask.for_form', 'form', 'as-line ask-wide'),
      wide && button(known === 'send' ? 'ask.for_send' : 'ask.for_site', 'site', 'as-line ask-wide')));

  // Gehaltene Tasten lösen nichts aus, während der Sperre gar keine.
  panel.addEventListener('keydown', (e) => {
    if ((e.key === 'Enter' || e.key === ' ') && e.target.closest('button') && (e.repeat || !open)) e.preventDefault();
  }, true);
  panel.addEventListener('keyup', (e) => { if (e.key === ' ' && !open) e.preventDefault(); }, true);

  // Ein zu früher Klick darf auch den Fokus nicht auf „Erlauben“ setzen, sonst träfe ihn das nächste Enter.
  panel.addEventListener('mousedown', (e) => { if (!open && e.target.closest('.ask-buttons')) e.preventDefault(); });

  root.replaceChildren(panel);
  // In niedrigen Fenstern scrollt der Mittelteil. Dann muss man sehen, dass noch etwas kommt.
  const facts = panel.querySelector('.ask-facts');
  const measure = () => {
    boxes.forEach((b) => b.measure());
    facts.toggleAttribute('data-more', facts.scrollTop + facts.clientHeight < facts.scrollHeight - 4);
  };
  facts.addEventListener('scroll', measure, { passive: true });
  measure();
  const watch = new ResizeObserver(measure);
  watch.observe(panel);

  // Die Sperre zählt nur, solange man die Frage auch sehen kann.
  let timer = 0;
  const arm = () => {
    clearTimeout(timer);
    if (open || document.hidden) return;
    timer = setTimeout(() => { open = true; panel.toggleAttribute('data-ready', true); }, LOCK);
  };
  document.addEventListener('visibilitychange', arm);
  arm();
  deny.focus({ preventScroll: true });

  return {
    deny: () => decide('deny'),
    close() {
      clearTimeout(timer);
      watch.disconnect();
      document.removeEventListener('visibilitychange', arm);
      sent = true;
      panel.remove();
    },
  };
}
