import { language } from '../i18n.js';
import { h, style } from './kit.js';
import sheet from './settings.css' with { type: 'css' };
style(sheet);

export async function render(root, ctx) {
  const say = (de, en) => language() === 'de' ? de : en;
  const note = (s) => h('p.pg-note.pg-text', {}, s);
  const btn = (label, onclick) => h('button.pg-btn', { onclick }, label);
  const row = (...kids) => h('div.pg-row.wide', {}, ...kids);
  const section = (name, ...kids) => h('section.pg-group', {}, h('h2', {}, name), h('div', {}, ...kids));
  root.classList.add('pg-doc');
  const inside = h('div.pg-doc-in', {}, h('header.pg-head', {}, h('h1', {}, say('Hilfe und Diagnose', 'Help and diagnostics'))));
  root.append(inside);
  const result = h('p.pg-note', { role: 'status' });
  const d = await ctx.call('appinfo.diagnostics').catch(() => null);
  if (d?.interrupted) inside.append(section(say('Letzte Sitzung', 'Last session'), row(note(say(
    'Pellucid wurde unerwartet beendet. Gespeicherte Tabs öffnen sich erst, wenn du sie auswählst. Ungespeicherte Eingaben können fehlen.',
    'Pellucid closed unexpectedly. Select a restored tab to load it. Unsaved edits may be missing.')))));
  const report = d && ['Pellucid ' + d.version, 'Windows ' + d.arch, 'WebView2 ' + (d.webview || '?'), 'Safe mode: ' + d.safe].join('\n');
  const copy = btn(say('Diagnose kopieren', 'Copy diagnostics'), async () => {
    try {
      await navigator.clipboard.writeText(report);
      result.textContent = say('Kopiert.', 'Copied.');
    } catch { result.textContent = say('Markiere den Text und drücke Strg+C.', 'Select the report and press Ctrl+C.'); }
  });
  const issue = btn(say('Fehler auf GitHub melden', 'Report a bug on GitHub'), () => ctx.newTab('https://github.com/clemensjl/pellucid/issues/new?template=bug.yml'));
  inside.append(section(say('Fehler melden', 'Report a problem'), row(
    note(say('Du entscheidest, welche Angaben du im öffentlichen Bericht teilst. Für Sicherheitslücken nutze die private Meldung.',
      'Choose what you include in a public report. Report security issues privately.')),
    report ? h('pre.pg-text.pg-legal', { tabIndex: 0 }, report) : note(say('Diagnose nicht verfügbar.', 'Diagnostics unavailable.')),
    h('div.pg-act', {}, report && copy, issue,
      btn(say('Privat melden', 'Report privately'), () => ctx.newTab('https://github.com/clemensjl/pellucid/security/advisories/new'))), result)));
  inside.append(section(say('Erweiterungen', 'Extensions'), row(note(d?.safe
    ? say('Der abgesicherte Modus ist aktiv. Starte Pellucid normal neu, um Erweiterungen zu verwenden.', 'Safe mode is active. Restart normally to use extensions.')
    : say('Schließe Pellucid vollständig. Starte die Programmdatei mit dem Zusatz --safe-mode, um Erweiterungen für einen Start auszuschalten.',
      'Close Pellucid completely. Launch the executable with --safe-mode to disable extensions for one session.')))));
  if (ctx.state.private) return;
  const status = h('p.pg-note', { role: 'status' });
  const actions = h('div.pg-act');
  const reset = btn(say('Einstellungen zurücksetzen', 'Reset settings'), () => {
    const cancel = btn(say('Abbrechen', 'Cancel'), () => { actions.replaceChildren(reset); reset.focus(); });
    const accept = btn(say('Zurücksetzen bestätigen', 'Confirm reset'), async () => {
      accept.disabled = true;
      try {
        ctx.state.settings = await ctx.call('settings.reset');
        status.textContent = say('Einstellungen zurückgesetzt.', 'Settings reset.');
      } catch { status.textContent = say('Speichern fehlgeschlagen. Prüfe den freien Speicherplatz.', 'Could not save. Check free disk space.'); }
      actions.replaceChildren(reset);
      reset.focus();
    });
    actions.replaceChildren(cancel, accept);
    cancel.focus();
  });
  actions.append(reset);
  inside.append(section(say('Standardwerte', 'Defaults'), row(note(say(
    'Setzt auch Datenschutz- und Downloadoptionen zurück. Lesezeichen, Verlauf und KI-Konfiguration bleiben erhalten.',
    'Includes privacy and download preferences. Keeps bookmarks, history and AI configuration.')), actions, status)));
}
