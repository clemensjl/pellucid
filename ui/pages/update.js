// Einstellungen, Abschnitt „Über“: Stand der Updates, jetzt prüfen, einsetzen, einrichten.
import { h, busy, locale, toggle } from './kit.js';
import { add, language } from '../i18n.js';
import { save, state as line } from './rows.js';

add({
  'up.title': 'Updates', 'up.none': 'Du hast die neueste Version. Zuletzt geprüft: {when}.', 'up.last': 'Zuletzt geprüft: {when}.', 'up.never': 'Noch nicht geprüft.', 'up.checking': 'Wird geprüft …', 'up.check': 'Jetzt prüfen', 'up.again': 'Erneut versuchen',
  'up.loading': 'Version {version} wird geladen, {n} %. Du kannst weitersurfen.', 'up.ready': 'Version {version} ist bereit. Pellucid startet dafür kurz neu, deine Tabs sind danach wieder da.', 'up.restart': 'Pellucid aktualisieren', 'up.installing': 'Wird aktualisiert …',
  'up.manual': 'Version {version} ist da. Diese musst du selbst herunterladen und starten.', 'up.download': 'Herunterladen', 'up.new': 'Neu in {version}',
  'up.missing': 'Auf GitHub ist noch keine Version veröffentlicht. Du hast Version {current}.',
  'up.e_offline': 'Prüfen ging gerade nicht. Vielleicht fehlt die Verbindung ins Internet, oder GitHub antwortet nicht.', 'up.e_broken': 'Der Download von Version {version} ist abgebrochen. Pellucid versucht es später noch einmal.', 'up.e_invalid': 'Die Antwort trug keine gültige Unterschrift und wurde verworfen. An deinem Pellucid hat sich nichts geändert.',
  'up.e_damaged': 'Der Download war beschädigt und wurde gelöscht. An deinem Pellucid hat sich nichts geändert.', 'up.e_folder': 'Der Programmordner lässt sich nicht beschreiben. An deinem Pellucid hat sich nichts geändert.',
  'up.e_setup': 'Einrichten ging nicht. Vielleicht ist der Speicher voll, oder ein Virenscanner hat es verhindert.', 'up.bad': 'Version {version} ist auf diesem PC nicht gestartet. Darum läuft wieder {current}.',
  'up.auto': 'Automatisch nach Updates suchen', 'up.auto_text': 'Fragt alle paar Stunden bei GitHub nach und lädt Neues im Hintergrund. Eingesetzt wird es erst, wenn du auf „Pellucid aktualisieren“ klickst.',
  'up.setup': 'Auf diesem PC einrichten', 'up.setup_text': 'Pellucid läuft gerade direkt aus der heruntergeladenen Datei. Eingerichtet steht es im Startmenü und kann sich selbst aktualisieren. Es startet dafür einmal neu.', 'up.setup_go': 'Einrichten', 'up.setup_running': 'Wird eingerichtet …',
}, {
  'up.title': 'Updates', 'up.none': 'Pellucid is up to date. Last checked: {when}.', 'up.last': 'Last checked: {when}.', 'up.never': 'Not checked yet.', 'up.checking': 'Checking for updates…', 'up.check': 'Check for updates', 'up.again': 'Try again',
  'up.loading': 'Downloading version {version}, {n}%. You can keep browsing.', 'up.ready': 'Version {version} is ready to install. Pellucid will restart and bring back your tabs.', 'up.restart': 'Update Pellucid', 'up.installing': 'Updating…',
  'up.manual': 'Version {version} is available. You’ll need to download and run this one yourself.', 'up.download': 'Download', 'up.new': 'What’s new in {version}',
  'up.missing': 'No version has been published on GitHub yet. You have version {current}.',
  'up.e_offline': 'Couldn’t check for updates. You may be offline, or GitHub isn’t responding.', 'up.e_broken': 'The download of version {version} was interrupted. Pellucid will try again later.', 'up.e_invalid': 'The update didn’t have a valid signature, so it was discarded. Your current version hasn’t changed.',
  'up.e_damaged': 'The download was damaged and has been deleted. Your current version hasn’t changed.', 'up.e_folder': 'Pellucid can’t write to its program folder. Your current version hasn’t changed.',
  'up.e_setup': 'Couldn’t install Pellucid. Your disk may be full, or antivirus software may have blocked it.', 'up.bad': 'Version {version} didn’t start on this PC, so Pellucid went back to {current}.',
  'up.auto': 'Check for updates automatically', 'up.auto_text': 'Checks GitHub every few hours and downloads new versions in the background. Nothing is installed until you click “Update Pellucid”.',
  'up.setup': 'Install on this PC', 'up.setup_text': 'Pellucid is running straight from the downloaded file. Install it to add it to the Start menu and get updates. Pellucid will restart once.', 'up.setup_go': 'Install', 'up.setup_running': 'Installing…',
});

export function updates(ctx) {
  const { call, t, state } = ctx;
  const text = h('div', { role: 'status' }), act = h('div'), notes = h('div'), setup = h('div');
  const part = (title, body, control, words) => h('div.pg-row', { 'data-find': `${title} ${words}`.toLowerCase() }, h('div.pg-row-text', {}, h('h3', {}, title), body), control);
  const note = (s) => h('p.pg-note', {}, s);
  let shown = '';

  function draw(u) {
    const { phase, version, error } = u, ready = phase === 'ready', running = phase === 'installing';
    const when = u.checked && new Date(u.checked).toLocaleString(locale(), { dateStyle: 'long', timeStyle: 'short' });
    const says = {
      checking: () => t('up.checking'), loading: () => t('up.loading', { version, n: Math.floor(u.progress * 100) }), installing: () => t('up.installing'),
      ready: () => t('up.ready', { version }), manual: () => t('up.manual', { version }), none: () => (error === 'missing' ? t('up.missing', { current: u.current }) : when ? t(u.bad ? 'up.last' : 'up.none', { when }) : t('up.never')),
    };
    // Ein Fehler zählt nur, solange nicht trotzdem etwas bereitliegt.
    const wrong = !ready && !running && error && error !== 'missing' && phase !== 'checking' && phase !== 'loading';
    text.replaceChildren(...[
      u.bad && !ready && line('bad', t('up.bad', { version: u.bad, current: u.current })),
      wrong ? line('bad', t(`up.e_${error === 'offline' && phase === 'none' && version ? 'broken' : error}`, { version })) : null,
      wrong && phase !== 'manual' ? null : note(says[phase]()),
    ].filter(Boolean));

    // Nur neu bauen, wenn sich der Knopf wirklich ändert, sonst verlöre er den Fokus bei jedem Prozent.
    const key = `${phase === 'loading' ? 'checking' : phase}|${wrong}`;
    if (key !== shown) {
      shown = key;
      const had = act.contains(document.activeElement);
      const button = phase === 'manual' ? h('button.pg-btn.main', { onclick: () => ctx.newTab(u.url) }, t('up.download'))
        : ready ? h('button.pg-btn.main', { onclick: () => call('update.install') }, t('up.restart'))
          : h('button.pg-btn', { onclick: () => call('update.check') }, t(wrong ? 'up.again' : 'up.check'));
      if (['checking', 'loading', 'installing'].includes(phase)) { button.ariaBusy = 'true'; button.onclick = null; }
      act.replaceChildren(button);
      if (had) button.focus();
    }
    const news = version && u.notes?.[language()]?.trim();
    notes.replaceChildren(...(news ? [h('h4.pg-news', {}, t('up.new', { version })), h('p.pg-note.pg-news-text', {}, news)] : []));

    if (!u.portable) setup.replaceChildren();
    else if (!setup.childElementCount) {
      const go = h('button.pg-btn', { onclick: () => busy(go, t('up.setup_running'), () => call('update.setup')) }, t('up.setup_go'));
      setup.append(part(t('up.setup'), note(t('up.setup_text')), go, 'installieren install startmenü start menu'));
    }
  }
  ctx.on('update', draw);
  call('update.status').then(draw, () => {});

  const auto = toggle(t('up.auto'), state.settings.auto_update !== false, (on, el) => save(ctx, 'auto_update', on).catch(() => { el.checked = !on; }));
  return [
    part(t('up.title'), h('div', {}, text, notes), act, 'update version neu new aktualisieren'),
    part(t('up.auto'), note(t('up.auto_text')), auto, 'update github'),
    setup,
  ];
}
