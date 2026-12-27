// Eine Website ließ sich nicht öffnen. Steht auf ihrem Platz, die Adresse oben bleibt ihre.
import { add } from '../i18n.js';
import sheet from './failed.css' with { type: 'css' };
import { h, style, hostOf } from './kit.js';
import { engineName } from './engines.js';
style(sheet);
add({
  'failed.dns': '{host} wurde nicht gefunden', 'failed.dns_text': 'Vielleicht hat sich in der Adresse ein Tippfehler versteckt. Stimmt sie, ist die Website gerade nicht im Netz.',
  'failed.offline': 'Du bist offline', 'failed.offline_text': 'Prüf dein WLAN oder Kabel. Sobald das Internet wieder da ist, lädt die Seite von selbst.',
  'failed.timeout': '{host} antwortet nicht', 'failed.timeout_text': 'Die Website braucht zu lange. Oft klappt es ein paar Minuten später.',
  'failed.refused': '{host} ist nicht erreichbar', 'failed.refused_text': 'Dort nimmt gerade niemand die Verbindung an. Oft klappt es ein paar Minuten später.',
  'failed.reset': 'Die Verbindung zu {host} ist abgebrochen', 'failed.reset_text': 'Das passiert bei wackligem Netz oder wenn die Website Probleme hat.',
  'failed.http': '{host} hat gerade Probleme', 'failed.http_text': 'Die Website hat nur den Fehler {code} geschickt. An deinem Internet liegt es nicht.',
  'failed.gone': 'Diese Seite gibt es nicht', 'failed.gone_text': '{host} ist erreichbar, kennt diese Adresse aber nicht (Fehler {code}).',
  'failed.loop': '{host} leitet im Kreis weiter', 'failed.loop_text': 'Die Website schickt dich immer wieder zurück zum Anfang. Das kann nur sie beheben.',
  'failed.file': 'Diese Datei gibt es nicht', 'failed.file_text': 'Sie wurde verschoben, umbenannt oder gelöscht.',
  'failed.form': 'Diese Seite war die Antwort auf ein Formular', 'failed.form_text': 'Davon gibt es keine Kopie mehr. Um sie wieder zu sehen, müsste das Formular noch einmal gesendet werden.',
  'failed.post_text': 'Vielleicht ist dein Formular trotzdem angekommen. Sieh lieber nach, bevor du es noch einmal sendest.',
  'failed.other': 'Diese Seite lässt sich nicht öffnen', 'failed.other_text': 'Was genau schiefging, hat {host} nicht gesagt.',
  'failed.busy': 'Wird versucht …', 'failed.still': 'Es klappt noch nicht.', 'failed.search': 'Mit {engine} suchen',
}, {
  'failed.dns': 'Can’t find {host}', 'failed.dns_text': 'Check the address for typos. If it’s correct, the site may be offline.',
  'failed.offline': 'You’re offline', 'failed.offline_text': 'Check your Wi-Fi or network cable. The page will load on its own once you’re back online.',
  'failed.timeout': '{host} isn’t responding', 'failed.timeout_text': 'The site took too long to respond. Try again in a few minutes.',
  'failed.refused': 'Can’t connect to {host}', 'failed.refused_text': 'The site didn’t accept the connection. Try again in a few minutes.',
  'failed.reset': 'The connection to {host} was lost', 'failed.reset_text': 'This can happen on an unstable network or when the site is having problems.',
  'failed.http': '{host} is having problems', 'failed.http_text': 'The site returned error {code}. Your internet connection is fine.',
  'failed.gone': 'Page not found', 'failed.gone_text': '{host} is online, but there’s no page at this address (error {code}).',
  'failed.loop': '{host} redirected you too many times', 'failed.loop_text': 'The site keeps sending you in a circle. Only the site’s owner can fix this.',
  'failed.file': 'File not found', 'failed.file_text': 'It may have been moved, renamed, or deleted.',
  'failed.form': 'This page came from a form', 'failed.form_text': 'It’s no longer saved. To see it again, you’d have to resend the form.',
  'failed.post_text': 'Your form may have gone through anyway. Check before you send it again.',
  'failed.other': 'Can’t open this page', 'failed.other_text': 'Something went wrong while loading {host}.',
  'failed.busy': 'Trying…', 'failed.still': 'Still not working.', 'failed.search': 'Search with {engine}',
});

export function render(root, { t, tab, state, call, on, go, end }) {
  const { kind, code, post } = tab.error, host = hostOf(tab.url.replace(/^view-source:/, ''));
  const name = kind === 'http' && [404, 410].includes(code) ? 'gone' : kind;
  root.classList.add('pg-failed');
  const note = h('p.pg-failed-state', { role: 'status' });
  const again = h('button.pg-btn.main', { onclick: retry }, t('pg.retry'));
  let since = 0;
  function retry() {
    if (since) return;
    // Bei einem Formular kommt erst die Frage, ob es noch einmal gesendet werden soll.
    if (!post) busy();
    call('nav.reload', { id: tab.id }).catch(idle);
  }
  function busy() {
    since = performance.now();
    again.style.minWidth = `${again.offsetWidth}px`;
    again.ariaBusy = 'true';
    again.textContent = t('failed.busy');
    note.textContent = '';
  }
  function idle() {
    if (!since) return;
    // Scheitert es sofort wieder, soll man trotzdem sehen, dass etwas geschah.
    const wait = Math.max(0, 500 - (performance.now() - since));
    since = 0;
    setTimeout(() => { again.ariaBusy = null; again.textContent = t('pg.retry'); note.textContent = t('failed.still'); }, wait);
  }
  let went = false;
  on('tab', (d) => { if (d.id !== tab.id) return; if (d.loading) { went = true; if (post && !since) busy(); } else if (went) { went = false; idle(); } });
  const title = h('h1', { tabIndex: -1 }, t(`failed.${name}`, { host }));
  root.append(h('div.pg-failed-in', {}, title, h('p', {}, t(post && kind !== 'form' ? 'failed.post_text' : `failed.${name}_text`, { host, code })),
    h('div.pg-failed-act', {}, again, kind === 'dns' && h('button.pg-btn', { onclick: () => call('nav.go', { id: tab.id, text: host, search: true }) }, t('failed.search', { engine: engineName(state.settings.search) }))), note));
  if (document.activeElement === document.body && state.active === tab.id) title.focus();
  // Wer hier stand, liest auf der geladenen Seite weiter.
  end(() => { if (root.contains(document.activeElement) && state.active === tab.id) call('app.focus', { to: 'page' }).catch(() => {}); });
}
