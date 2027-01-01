// Momentaufnahme auf Abruf. Keine Messschleife im Hintergrund, kein Springen des Fokus.
import { add, t } from '../i18n.js';
import { h, locale, style } from './kit.js';
import { save } from './rows.js';
import base from './settings.css' with { type: 'css' };
import sheet from './performance.css' with { type: 'css' };
style(base);
style(sheet);

add({
  'perf.title': 'Taskmanager', 'perf.refresh': 'Aktualisieren', 'perf.tab': 'Webseite', 'perf.process': 'Hauptprozess der Seite',
  'perf.count': '{n} wach · Ziel {target}', 'perf.off': '{n} wach · Automatischer Ruhezustand aus',
  'perf.note': 'Privater Arbeitsspeicher des Haupt-Renderers. Gleiche Prozessnummern (PID) nur einmal zählen. Weitere Prozesse können Speicher für eingebettete Inhalte belegen.',
  'perf.loading': 'Lädt', 'perf.asleep': 'Ruht', 'perf.awake': 'Wach', 'perf.audio': 'Ton', 'perf.unloaded': 'Nicht geladen',
  'perf.empty': 'Öffne eine Webseite, um ihren Speicherverbrauch zu sehen.', 'perf.shared': 'geteilt', 'perf.unknown': 'Keine Messung',
  'perf.sleep': 'Anhalten', 'perf.saved': 'Gespeichert', 'perf.sleeping': 'Tab angehalten', 'perf.protected': 'Dieser Tab kann gerade nicht angehalten werden.',
  'perf.limit': 'Ziel für wache Tabs', 'perf.help': '0 passt das Ziel an den freien Arbeitsspeicher an. Bei 1 bis 100 gilt dein Wert. Geschützte Tabs bleiben wach.',
  'perf.exclusions': 'Diese Websites wach halten', 'perf.domains': 'Pro Zeile eine genaue Adresse, etwa mail.example.org. Die Ausnahme gilt nur für diesen Host und Port.',
  'perf.error': 'Die Änderung konnte nicht gespeichert werden.', 'perf.failed': 'Messung fehlgeschlagen. Aktualisiere die Ansicht.',
  'perf.invalid': 'Prüfe die Website-Adressen. Maximal 256 Einträge ohne Pfad oder Anmeldedaten.', 'perf.save': 'Speichern',
}, {
  'perf.title': 'Task manager', 'perf.refresh': 'Refresh', 'perf.tab': 'Web page', 'perf.process': 'Main page process',
  'perf.count': '{n} awake · Target {target}', 'perf.off': '{n} awake · Automatic sleep off',
  'perf.note': 'Private working set of the main renderer. Count each process ID (PID) only once. Embedded content can use memory in other processes.',
  'perf.loading': 'Loading', 'perf.asleep': 'Sleeping', 'perf.awake': 'Awake', 'perf.audio': 'Audio', 'perf.unloaded': 'Unloaded',
  'perf.empty': 'Open a web page to see its memory use.', 'perf.shared': 'shared', 'perf.unknown': 'Unavailable',
  'perf.sleep': 'Suspend', 'perf.saved': 'Saved', 'perf.sleeping': 'Tab suspended', 'perf.protected': 'This tab cannot be suspended right now.',
  'perf.limit': 'Target for awake tabs', 'perf.help': 'Use 0 to adapt to available memory or set your own target from 1 to 100. Protected tabs stay awake.',
  'perf.exclusions': 'Keep these sites awake', 'perf.domains': 'Enter one address per line, such as mail.example.org. Each exception applies to that exact host and port.',
  'perf.error': 'Could not save your change.', 'perf.failed': 'Could not measure memory. Refresh to try again.',
  'perf.invalid': 'Check the addresses. Enter up to 256 hosts without paths or credentials.', 'perf.save': 'Save',
});

function parseHosts(text) {
  const values = text.split(/\r?\n/).map((s) => s.trim()).filter(Boolean);
  const hosts = new Set();
  for (const value of values) {
    const url = new URL(/^https?:\/\//i.test(value) ? value : 'https://' + value);
    if (!url.host || url.username || url.password || url.pathname !== '/' || url.search || url.hash ||
        !/^[a-z0-9.\[\]:-]{1,253}$/i.test(url.host)) throw Error();
    hosts.add(url.host);
  }
  if (hosts.size > 256) throw Error();
  return [...hosts];
}

export function render(root, ctx) {
  root.classList.add('pg-doc');
  const label = (name) => t('perf.' + name);
  const summary = h('p.pg-note', { role: 'status' });
  const refresh = h('button.pg-btn', { onclick: () => update(true) }, label('refresh'));
  const message = h('p.pg-note', { role: 'status' });
  const results = h('div');
  const format = new Intl.NumberFormat(locale(), { maximumFractionDigits: 1 });
  let active = true, busy = false;
  ctx.end(() => { active = false; });

  function row(tab) {
    const title = tab.title || tab.host || '#' + tab.id;
    const open = h('button.pg-link', { onclick: () => ctx.call('tab.select', { id: tab.id }), dir: 'auto', title }, title);
    const sleep = h('button.pg-btn', {
      disabled: !tab.canSleep, 'aria-label': label('sleep') + ' · ' + title,
      onclick: async () => {
        if (busy) return;
        busy = true;
        sleep.setAttribute('aria-busy', 'true');
        const ok = await ctx.call('performance.sleep', { id: tab.id }).catch(() => false);
        busy = false;
        sleep.removeAttribute('aria-busy');
        if (!active) return;
        message.textContent = label(ok ? 'sleeping' : 'protected');
        const restore = document.activeElement === sleep;
        await update(false);
        if (restore && active && !root.contains(document.activeElement)) {
          (results.querySelector('[data-perf-id="' + tab.id + '"] .pg-link') || refresh).focus();
        }
      },
    }, label('sleep'));
    const bytes = tab.bytes == null ? label('unknown') : format.format(tab.bytes / 1048576) + ' MiB';
    return h('li', { 'data-perf-id': tab.id },
      h('div', {}, open, h('p.pg-note', {}, [tab.host, label(tab.state)].filter(Boolean).join(' · '))),
      h('div.perf-mem', {}, bytes, tab.pid && h('p.pg-note', {}, 'PID ' + tab.pid + (tab.shared ? ' · ' + label('shared') : ''))),
      sleep);
  }

  async function update(announce) {
    if (busy || !active) return;
    busy = true;
    refresh.setAttribute('aria-busy', 'true');
    try {
      const data = await ctx.call('performance.status');
      if (!active) return;
      summary.textContent = t(data.auto ? 'perf.count' : 'perf.off', { n: data.awake, target: data.target });
      const entries = data.tabs.sort((a, b) => (b.bytes ?? -1) - (a.bytes ?? -1));
      results.replaceChildren(entries.length ? h('ul.perf-list', { 'aria-label': label('process') }, entries.map(row)) : h('p.pg-note', {}, label('empty')));
      if (announce) message.textContent = '';
    } catch { message.textContent = label('failed'); }
    finally { refresh.removeAttribute('aria-busy'); busy = false; }
  }

  const limit = h('input.pg-input', { type: 'number', min: 0, max: 100, required: true, value: ctx.state.settings.awake_limit ?? 0 });
  const hosts = h('textarea.pg-input', { rows: 3, spellcheck: false, value: (ctx.state.settings.sleep_exceptions ?? []).join('\n') });
  function form(input, field, help, key) {
    const result = h('p.pg-note', { role: 'status' });
    const button = h('button.pg-btn', { type: 'submit' }, label('save'));
    input.setAttribute('aria-describedby', 'perf-' + help);
    const submit = async (e) => {
      e.preventDefault();
      if (button.disabled) return;
      let value;
      try { value = input === limit ? input.valueAsNumber : parseHosts(input.value); }
      catch { result.textContent = label('invalid'); input.focus(); return; }
      button.disabled = true;
      try {
        await save(ctx, key, value);
        if (input === hosts) input.value = value.join('\n');
        result.textContent = label('saved');
        await update(false);
      } catch { result.textContent = label('error'); }
      finally { button.disabled = false; }
    };
    return h('form', { onsubmit: submit, 'aria-label': label(field) },
      h('label', { for: 'perf-' + key }, label(field)),
      h('p.pg-note', { id: 'perf-' + help }, label(help)),
      h('div', {}, Object.assign(input, { id: 'perf-' + key }), button), result);
  }

  root.append(h('div.pg-doc-in.perf', {},
    h('header.pg-head', {}, h('div', {}, h('h1', {}, label('title')), summary), refresh),
    h('p.pg-note', {}, label('note')), message, results,
    form(limit, 'limit', 'help', 'awake_limit'), form(hosts, 'exclusions', 'domains', 'sleep_exceptions')));
  update(false);
}
