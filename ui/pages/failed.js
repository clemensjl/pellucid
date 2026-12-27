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
  'failed.dns': '{host} was not found', 'failed.dns_text': 'There may be a typo in the address. If it is right, the website is not online at the moment.',
  'failed.offline': 'You are offline', 'failed.offline_text': 'Check your Wi-Fi or cable. The page loads by itself once the internet is back.',
  'failed.timeout': '{host} is not responding', 'failed.timeout_text': 'The website is taking too long. It often works a few minutes later.',
  'failed.refused': '{host} cannot be reached', 'failed.refused_text': 'Nothing is accepting the connection right now. It often works a few minutes later.',
  'failed.reset': 'The connection to {host} was lost', 'failed.reset_text': 'This happens on a shaky network or when the website has problems.',
  'failed.http': '{host} is having problems', 'failed.http_text': 'The website only sent error {code}. Your internet is fine.',
  'failed.gone': 'This page does not exist', 'failed.gone_text': '{host} is online but does not know this address (error {code}).',
  'failed.loop': '{host} keeps redirecting', 'failed.loop_text': 'The website sends you back to the start again and again. Only the website can fix that.',
  'failed.file': 'This file does not exist', 'failed.file_text': 'It was moved, renamed, or deleted.',
  'failed.form': 'This page was the answer to a form', 'failed.form_text': 'There is no copy of it anymore. To see it again, the form would have to be sent again.',
  'failed.post_text': 'Your form may have arrived anyway. Better check before you send it again.',
  'failed.other': 'This page cannot be opened', 'failed.other_text': '{host} did not say what went wrong.',
  'failed.busy': 'Trying …', 'failed.still': 'Still not working.', 'failed.search': 'Search with {engine}',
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
