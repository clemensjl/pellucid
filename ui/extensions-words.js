// Texte rund um Erweiterungen und die Übersetzung ihrer Rechte in Alltagssprache.
import { add, t, language } from './i18n.js';

add({
  'bar.extensions': 'Erweiterungen', 'bar.extensions_ask': 'Erweiterungen, eine Frage offen', 
  'ext.title': 'Erweiterungen', 'ext.add': 'Zu {brand} hinzufügen', 'ext.added_chip': 'Schon hinzugefügt', 'ext.manage': 'Erweiterungen verwalten',
  'ext.pin': '{name} in der Leiste zeigen', 'ext.options': 'Optionen', 'ext.unpin': 'Aus der Leiste nehmen', 'ext.off': 'Ausgeschaltet', 'ext.quiet': 'Arbeitet im Hintergrund', 'ext.more_short': 'Möchte mehr dürfen',
  'ext.checking': 'Wird geprüft …', 'ext.checking_note': '{brand} lädt die Erweiterung und prüft, ob sie echt ist.',
  'ext.ask': '{name} hinzufügen?', 'ext.replace': '{name} ersetzen?', 'ext.version': 'Version {v}', 'ext.may': 'Sie darf dann:', 'ext.later': 'Deine offenen Seiten bleiben, wie sie sind. Die erste Erweiterung startet darum erst, wenn du {brand} das nächste Mal öffnest.',
  'ext.yes': 'Hinzufügen', 'ext.no': 'Abbrechen', 'ext.adding': 'Wird hinzugefügt …', 'ext.retry': 'Erneut versuchen', 'ext.close': 'Schließen',
  'ext.done': '{name} ist da', 'ext.done_note': 'Ein Klick auf das Symbol öffnet sie. Hinter dem Puzzleteil findest du alle Erweiterungen.', 'ext.done_quiet': 'Sie arbeitet im Hintergrund. Hinter dem Puzzleteil findest du alle Erweiterungen.',
  'ext.done_open': 'Auf Seiten, die schon offen sind, wirkt sie nach dem Neuladen.',
  'ext.later_done': '{name} ist hinzugefügt', 'ext.later_note': 'Sie startet, wenn du {brand} das nächste Mal öffnest. Willst du nicht warten, laden dafür alle Tabs neu.', 'ext.later_short': 'Ab dem nächsten Start', 'ext.later_title': 'Noch nicht gestartet', 'ext.later_text': 'Deine Erweiterungen starten, wenn du {brand} das nächste Mal öffnest. Jetzt gleich geht es auch, dabei laden alle Tabs neu und Eingaben gehen verloren.', 'ext.start': 'Jetzt starten',
  'ext.failed': '{name} ließ sich nicht hinzufügen', 'ext.failed_note': 'Die Erweiterung passt nicht zu dieser Version. An deinen anderen Erweiterungen hat sich nichts geändert.',
  'ext.empty': 'Noch keine Erweiterungen', 'ext.empty_text': 'Such dir im Chrome Web Store eine aus. Mit „Hinzufügen“ auf ihrer Seite kommt sie zu {brand}.',
  'ext.store': 'Zum Chrome Web Store', 'ext.installed': 'Installiert', 'ext.waiting': 'Wartet auf dich', 'ext.waiting_text': 'Version {v} von {name} möchte mehr dürfen. Bis du entscheidest, läuft die bisherige weiter.', 'ext.new_may': 'Neu dazu kommt:',
  'ext.accept': 'Erlauben und aktualisieren', 'ext.decline': 'Bisherige behalten',
  'ext.on': '{name} eingeschaltet', 'ext.rights': 'Was sie darf', 'ext.remove': 'Entfernen', 'ext.remove_ask': '{name} entfernen?', 'ext.remove_text': 'Ihre Einstellungen und Daten auf diesem PC werden gelöscht.', 'ext.keep': 'Behalten', 'ext.removed': '{name} ist entfernt.',
  'ext.reload': 'Neu laden', 'ext.reloaded': '{name} ist neu geladen.', 'ext.from_folder': 'Aus {path}',
  'ext.updates': 'Updates', 'ext.updates_text': '{brand} sucht einmal am Tag von selbst. Will eine neue Version mehr dürfen, fragt es dich vorher.', 'ext.check': 'Jetzt suchen', 'ext.check_run': 'Sucht …', 'ext.check_none': 'Alles ist aktuell.', 'ext.check_some': 'Neue Versionen gefunden: {n}',
  'ext.develop': 'Entwickeln', 'ext.develop_title': 'Eigene Erweiterung laden', 'ext.develop_text': 'Wähl den Ordner, in dem ihre manifest.json liegt. {brand} arbeitet mit einer Kopie, „Neu laden“ holt deine Änderungen samt neuer Rechte, ohne noch einmal zu fragen. Eigene Erweiterungen mit Zugriff auf alle Websites können auch Dateien auf deinem PC lesen. Lade nur, was du selbst geschrieben hast oder kennst.', 'ext.develop_go': 'Ordner wählen',
  'ext.limits': 'Gut zu wissen', 'ext.limits_text': 'Erweiterungen sind für Chrome gemacht. In {brand} fehlen ihnen Seitenleisten, Bildschirmfotos, eigene Tastenkürzel und Zahlen am Symbol. Wer eine Erweiterung mit Zugriff auf alle Websites hinzufügt, vertraut ihr auch seine Passwörter an.',
  'ext.err.net': 'Der Store ist gerade nicht erreichbar. Prüf deine Internetverbindung.', 'ext.err.missing': 'Diese Erweiterung gibt es im Store nicht oder sie passt nicht zu {brand}.', 'ext.err.size': 'Die Erweiterung ist zu groß.',
  'ext.err.format': 'Das Paket ist beschädigt. Versuch es später noch einmal.', 'ext.err.identity': 'Das Paket gehört nicht zu dieser Erweiterung. Es wurde nichts installiert.', 'ext.err.signature': 'Die Unterschrift des Pakets stimmt nicht. Es wurde nichts installiert.',
  'ext.err.path': 'Das Paket enthält unerlaubte Dateinamen. Es wurde nichts installiert.', 'ext.err.disk': 'Die Dateien ließen sich nicht speichern. Ist noch Platz auf der Festplatte?', 'ext.err.manifest': 'Die Beschreibung der Erweiterung ist unvollständig oder fehlerhaft.',
  'ext.err.old': 'Diese Erweiterung ist zu alt. Sie nutzt eine Technik, die auch Chrome nicht mehr unterstützt.', 'ext.err.kind': 'Das ist ein Design oder eine App. {brand} kann nur Erweiterungen hinzufügen.',
  'ext.err.nomanifest': 'In diesem Ordner liegt keine manifest.json.', 'ext.err.downloads': 'Für die erste Erweiterung startet {brand} kurz neu. Warte, bis deine Downloads fertig sind.', 'ext.err.other': 'Das hat nicht geklappt. Versuch es noch einmal.',
  'right.all': 'Auf allen Websites alles lesen und ändern, was du siehst und eintippst, auch Passwörter', 'right.sites': 'Auf {list} alles lesen und ändern, was du siehst und eintippst', 'right.sites_more': '{list} und {n} weiteren Websites', 'right.sites_all': 'Alle {n} Websites zeigen', 'right.under': 'allen Seiten von {host}', 'right.under_row': '{host} und alles darunter', 'right.icons': 'Die Symbole besuchter Websites lesen, daran sieht sie, wo du warst', 'right.storage': 'Angeschlossene Laufwerke erkennen und auswerfen', 'right.speech': 'Mitlesen, was vorgelesen wird', 'right.wallpaper': 'Dein Hintergrundbild ändern', 'right.file': 'Dateien und Ordner auf deinem PC lesen, auch ohne dass du sie öffnest',
  'right.tabs': 'Sehen, welche Seiten du offen hast und besuchst', 'right.history': 'Deinen Verlauf lesen und ändern', 'right.bookmarks': 'Lesezeichen lesen und ändern', 'right.cookies': 'Cookies lesen und ändern, mit denen du auf Websites angemeldet bist',
  'right.requests': 'Mitlesen, was Websites im Hintergrund laden', 'right.block': 'Inhalte auf Websites blockieren', 'right.native': 'Mit Programmen auf deinem PC sprechen', 'right.paste': 'Deine Zwischenablage lesen', 'right.copy': 'Etwas in deine Zwischenablage legen',
  'right.downloads': 'Dateien herunterladen und deine Downloads sehen', 'right.notifications': 'Dir Mitteilungen zeigen', 'right.location': 'Deinen Standort wissen', 'right.identity': 'Dich bei einem Konto anmelden', 'right.management': 'Deine anderen Erweiterungen sehen und ausschalten',
  'right.privacy': 'Einstellungen zum Datenschutz ändern', 'right.proxy': 'Bestimmen, über welchen Server deine Verbindungen laufen', 'right.clear': 'Verlauf, Cookies und Cache löschen', 'right.content': 'Festlegen, was Websites dürfen', 'right.debugger': 'Jeden Tab vollständig steuern und mitlesen',
  'right.capture': 'Aufnehmen, was du auf dem Bildschirm siehst', 'right.scripts': 'Eigene Programme in Websites ausführen', 'right.other': 'Eine technische Berechtigung ({name})', 'right.none': 'Nichts, was deine Daten oder Websites betrifft',
}, {
  'bar.extensions': 'Extensions', 'bar.extensions_ask': 'Extensions, one needs your attention',
  'ext.title': 'Extensions', 'ext.add': 'Add to {brand}', 'ext.added_chip': 'Already added', 'ext.manage': 'Manage extensions',
  'ext.pin': 'Show {name} in the toolbar', 'ext.options': 'Options', 'ext.unpin': 'Remove from toolbar', 'ext.off': 'Off', 'ext.quiet': 'Runs in the background', 'ext.more_short': 'Wants more permissions',
  'ext.checking': 'Checking…', 'ext.checking_note': '{brand} is downloading the extension and verifying it.',
  'ext.ask': 'Add {name}?', 'ext.replace': 'Replace {name}?', 'ext.version': 'Version {v}', 'ext.may': 'It can:', 'ext.later': 'Your open pages stay as they are, so your first extension starts the next time you open {brand}.',
  'ext.yes': 'Add', 'ext.no': 'Cancel', 'ext.adding': 'Adding…', 'ext.retry': 'Try again', 'ext.close': 'Close',
  'ext.done': '{name} added', 'ext.done_note': 'Click its icon to open it. To see all your extensions, click the puzzle piece.', 'ext.done_quiet': 'It runs in the background. To see all your extensions, click the puzzle piece.',
  'ext.done_open': 'Pages that are already open need a reload first.',
  'ext.later_done': '{name} added', 'ext.later_note': 'It starts the next time you open {brand}. You can start it now, but all tabs will reload.', 'ext.later_short': 'Starts next time', 'ext.later_title': 'Not running yet', 'ext.later_text': 'Your extensions start the next time you open {brand}. If you start them now, all tabs reload and you lose anything you’ve typed.', 'ext.start': 'Start now',
  'ext.failed': 'Couldn’t add {name}', 'ext.failed_note': 'The extension doesn’t work with this version. Your other extensions haven’t changed.',
  'ext.empty': 'No extensions yet', 'ext.empty_text': 'Find one in the Chrome Web Store. To add it to {brand}, click the add button on its page.',
  'ext.store': 'Open Chrome Web Store', 'ext.installed': 'Installed', 'ext.waiting': 'Needs your attention', 'ext.waiting_text': 'Version {v} of {name} wants more permissions. Your current version keeps running until you decide.', 'ext.new_may': 'New permissions:',
  'ext.accept': 'Allow and update', 'ext.decline': 'Keep current version',
  'ext.on': '{name} turned on', 'ext.rights': 'Permissions', 'ext.remove': 'Remove', 'ext.remove_ask': 'Remove {name}?', 'ext.remove_text': 'Its settings and data on this PC will be deleted.', 'ext.keep': 'Cancel', 'ext.removed': '{name} removed.',
  'ext.reload': 'Reload', 'ext.reloaded': '{name} reloaded.', 'ext.from_folder': 'From {path}',
  'ext.updates': 'Updates', 'ext.updates_text': '{brand} checks for updates once a day. If a new version wants more permissions, you’ll be asked first.', 'ext.check': 'Check for updates', 'ext.check_run': 'Checking…', 'ext.check_none': 'Everything is up to date.', 'ext.check_some': 'New versions found: {n}',
  'ext.develop': 'For developers', 'ext.develop_title': 'Load your own extension', 'ext.develop_text': 'Choose the folder that contains the extension’s manifest.json. {brand} works with a copy. “Reload” picks up your changes, including new permissions, without asking again. Extensions you load this way that have access to all sites can also read files on your PC. Only load extensions you wrote or trust.', 'ext.develop_go': 'Choose folder',
  'ext.limits': 'Good to know', 'ext.limits_text': 'Extensions are made for Chrome. In {brand}, they can’t use side panels, take screenshots, set their own keyboard shortcuts, or show a badge on their icon. An extension with access to all sites can also see your passwords, so only add ones you trust.',
  'ext.err.net': 'Can’t reach the store right now. Check your internet connection.', 'ext.err.missing': 'This extension isn’t in the store, or it doesn’t work with {brand}.', 'ext.err.size': 'The extension is too large.',
  'ext.err.format': 'The package is damaged. Try again later.', 'ext.err.identity': 'The package doesn’t belong to this extension. Nothing was installed.', 'ext.err.signature': 'The package’s signature isn’t valid. Nothing was installed.',
  'ext.err.path': 'The package contains file names that aren’t allowed. Nothing was installed.', 'ext.err.disk': 'Couldn’t save the files. Check that your disk has enough free space.', 'ext.err.manifest': 'The extension’s manifest is incomplete or invalid.',
  'ext.err.old': 'This extension is too old. It uses technology that Chrome no longer supports either.', 'ext.err.kind': 'This is a theme or an app. {brand} can only add extensions.',
  'ext.err.nomanifest': 'This folder doesn’t contain a manifest.json file.', 'ext.err.downloads': '{brand} has to restart to add your first extension. Wait until your downloads finish.', 'ext.err.other': 'That didn’t work. Try again.',
  'right.all': 'Read and change everything you see and type on all sites, including passwords', 'right.sites': 'Read and change everything you see and type on {list}', 'right.sites_more': '{list}, and {n} more', 'right.sites_all': 'Show all {n} sites', 'right.under': 'all sites under {host}', 'right.under_row': '{host} and all its subdomains', 'right.icons': 'Read the icons of sites you visit, which reveals where you’ve been', 'right.storage': 'Detect and eject connected drives', 'right.speech': 'Read all text spoken using synthesized speech', 'right.wallpaper': 'Change your wallpaper', 'right.file': 'Read files and folders on your PC, even if you don’t open them',
  'right.tabs': 'See which pages you have open and visit', 'right.history': 'Read and change your history', 'right.bookmarks': 'Read and change your bookmarks', 'right.cookies': 'Read and change the cookies that keep you signed in to sites',
  'right.requests': 'See what sites load in the background', 'right.block': 'Block content on sites', 'right.native': 'Communicate with other apps on your PC', 'right.paste': 'Read your clipboard', 'right.copy': 'Change what’s on your clipboard',
  'right.downloads': 'Download files and see your downloads', 'right.notifications': 'Send you notifications', 'right.location': 'Know your location', 'right.identity': 'Sign you in to an account', 'right.management': 'See your other extensions and turn them off',
  'right.privacy': 'Change your privacy settings', 'right.proxy': 'Choose which server your connections go through', 'right.clear': 'Delete your history, cookies, and cache', 'right.content': 'Control what sites are allowed to do', 'right.debugger': 'Read and fully control every tab',
  'right.capture': 'Record what you see on your screen', 'right.scripts': 'Run its own scripts on sites', 'right.other': 'Use a technical permission ({name})', 'right.none': 'Nothing that affects your data or the sites you visit',
});

const RIGHTS = {
  tabs: 'tabs', webNavigation: 'tabs', sessions: 'tabs', tabGroups: 'tabs', processes: 'tabs', history: 'history', topSites: 'history', bookmarks: 'bookmarks', readingList: 'bookmarks', cookies: 'cookies',
  webRequest: 'requests', declarativeNetRequestFeedback: 'requests', favicon: 'icons', 'system.storage': 'storage', ttsEngine: 'speech', wallpaper: 'wallpaper', declarativeNetRequest: 'block', nativeMessaging: 'native', clipboardRead: 'paste', clipboardWrite: 'copy', downloads: 'downloads', 'downloads.open': 'downloads', 'downloads.ui': 'downloads',
  notifications: 'notifications', geolocation: 'location', identity: 'identity', 'identity.email': 'identity', management: 'management', privacy: 'privacy', proxy: 'proxy', browsingData: 'clear', contentSettings: 'content',
  debugger: 'debugger', pageCapture: 'capture', tabCapture: 'capture', desktopCapture: 'capture', userScripts: 'scripts',
};
const FIRST = ['debugger', 'cookies', 'native', 'proxy', 'capture', 'tabs', 'history'];

/** Rechte als Sätze, das Schwerwiegendste zuerst. Eine lange Liste von Websites hängt als `more` am Satz. */
function rights({ all, files, sites = [], can = [] }) {
  const lines = [];
  if (all) lines.push(t('right.all'));
  if (!all && sites.length) {
    const name = (s, key) => s.startsWith('*.') ? t(key, { host: s.slice(2) }) : s, web = sites.map((s) => name(s, 'right.under'));
    const list = new Intl.ListFormat(language(), { type: 'conjunction' });
    const text = t('right.sites', { list: web.length > 4 ? t('right.sites_more', { list: web.slice(0, 3).join(', '), n: web.length - 3 }) : list.format(web) });
    lines.push(web.length > 4 ? { text, more: sites.map((s) => name(s, 'right.under_row')) } : text);
  }
  if (files) lines.push(t('right.file'));
  const keys = [...new Set(can.map((c) => RIGHTS[c] ?? `:${c}`))];
  const rank = (k) => { const i = FIRST.indexOf(k); return i < 0 ? FIRST.length + k.startsWith(':') : i; };
  for (const k of keys.sort((a, b) => rank(a) - rank(b))) lines.push(k[0] === ':' ? t('right.other', { name: k.slice(1) }) : t(`right.${k}`));
  return lines.length ? lines : [t('right.none')];
}
/** Dieselben Sätze als Listenpunkte, für Seite und Overlay. */
export const rightRows = (r) => rights(r).map((line) => {
  const make = (tag, ...inside) => { const e = document.createElement(tag); e.append(...inside); return e; };
  return line.more ? make('li', line.text, make('details', make('summary', t('right.sites_all', { n: line.more.length })), make('ul', ...line.more.map((s) => make('li', s))))) : make('li', line);
});
/** Fehlerkennung aus der App als Satz. */
export function problem(e, brand) {
  const key = `ext.err.${e?.message}`, text = t(key, { brand });
  return text === key ? t('ext.err.other') : text;
}
