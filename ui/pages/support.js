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
  let closed = false;
  ctx.end(() => { closed = true; });
  const d = await ctx.call('appinfo.diagnostics').catch(() => null);
  if (closed) return;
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
  // Das Ausgabegerät und die Fähigkeit, eine Datei zu decodieren, sind getrennte Fragen.
  const display = h('p.pg-note.pg-text', { role: 'status' });
  const ranges = ['dynamic-range', 'video-dynamic-range'].map((name) =>
    ['high', 'standard'].map((value) => matchMedia(`(${name}: ${value})`)));
  const describe = ([high, standard]) => high.matches ? say('hoch', 'high')
    : standard.matches ? 'Standard' : say('keine Angabe', 'unknown');
  const refresh = () => {
    display.textContent = say(
      `Dynamikumfang laut WebView2 · Anzeige: ${describe(ranges[0])}, Video: ${describe(ranges[1])}.`,
      `Dynamic range reported by WebView2 · Display: ${describe(ranges[0])}, video: ${describe(ranges[1])}.`);
  };
  refresh();
  for (const query of ranges.flat()) query.addEventListener('change', refresh);
  ctx.end(() => { for (const query of ranges.flat()) query.removeEventListener('change', refresh); });
  const codecs = h('p.pg-note.pg-text', { role: 'status' });
  const probe = btn(say('10-Bit-Decodierung prüfen', 'Check 10-bit decoding'), async () => {
    probe.disabled = true;
    codecs.textContent = say('Prüfung läuft …', 'Checking…');
    const check = async (label, mime) => {
      try {
        const info = await navigator.mediaCapabilities.decodingInfo({
          type: 'file', video: {
            contentType: mime, width: 1920, height: 1080, bitrate: 8000000, framerate: 30,
            colorGamut: 'rec2020', transferFunction: 'pq',
          },
        });
        return label + (info.supported ? say(': unterstützt', ': supported') : say(': nicht unterstützt', ': unsupported'));
      } catch { return label + say(': keine Angabe', ': unknown'); }
    };
    // Kurzformen nehmen BT.709 an. Die Farbwerte im Codec müssen zu Rec. 2020 und PQ passen.
    const answers = await Promise.all([
      check('VP9', 'video/webm; codecs="vp09.02.40.10.01.09.16.09.00"'),
      check('AV1', 'video/mp4; codecs="av01.0.08M.10.0.110.09.16.09.0"'),
    ]);
    codecs.textContent = '1080p30 · ' + answers.join(' · ');
    probe.disabled = false;
  });
  inside.append(section('HDR', row(display,
    note(say('Für HDR wähle in Windows unter System → Anzeige den gewünschten Bildschirm und aktiviere HDR, falls verfügbar. Bewege dieses Fenster auf den Bildschirm, den du prüfen möchtest.',
      'For HDR, select your monitor in Windows under System → Display and enable HDR if available. Move this window to the monitor you want to check.')),
    note(say('Die Prüfung fragt nur die Codec-Unterstützung ab. Ob ein bestimmtes Video in HDR läuft, hängt auch vom Anbieter und der Anzeige ab.',
      'The check only queries codec support. HDR playback also depends on the service and your display.')),
    h('div.pg-act', {}, probe), codecs)));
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
