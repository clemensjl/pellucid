// KI-Anbieter wählen und prüfen. Wird nur in der Variante KI geladen.
import sheet from './provider.css' with { type: 'css' };
import { h, icon, style, busy, select } from './kit.js';
import { save, state as line } from './rows.js';
import { add } from '../i18n.js';
style(sheet);
add({
  'ai.key': 'Eigener API-Schlüssel', 'ai.key_text': 'Du zahlst beim Anbieter nur, was du verbrauchst. Der direkteste Weg.',
  'ai.sub': 'Claude Code oder Codex', 'ai.sub_text': 'Nutzt ein Abo, das du schon hast, über das Programm auf deinem PC.',
  'ai.local': 'Lokales Modell', 'ai.local_text': 'Läuft auf deinem PC, kostenlos und ohne Internet. Braucht eine starke Grafikkarte oder Geduld.',
  'ai.service': 'Dienst', 'ai.key_label': 'API-Schlüssel', 'ai.key_where': 'Deinen Schlüssel erstellst du unter {url}. Er liegt danach in der Windows-Anmeldeinformationsverwaltung.', 'ai.key_stored': 'Ein Schlüssel ist gespeichert. Er wird nicht wieder angezeigt.',
  'ai.key_new': 'Neuer Schlüssel', 'ai.key_missing': 'Füge zuerst deinen Schlüssel ein.', 'ai.key_remove': 'Schlüssel löschen', 'ai.key_removed': 'Schlüssel gelöscht.', 'ai.base': 'Adresse des Servers', 'ai.base_hint': 'Jeder Dienst, der die OpenAI-Schnittstelle spricht, zum Beispiel https://server.example/v1', 'ai.base_missing': 'Gib eine Adresse ein, die mit http:// oder https:// beginnt.',
  'ai.key_optional': 'API-Schlüssel, falls nötig', 'ai.connect': 'Speichern und testen', 'ai.use': 'Verbinden und testen', 'ai.testing': 'Wird getestet …', 'ai.ok': '{name} antwortet. Du kannst loslegen.', 'ai.fail': '{name} antwortet nicht: {why}', 'ai.no_models': 'Es wurde kein Modell gefunden.', 'ai.no_answer': 'Die Testanfrage blieb ohne Antwort.',
  'ai.recheck': 'Neu prüfen', 'ai.loading': 'Anbieter werden geprüft …', 'ai.model': 'Modell', 'ai.connected': 'Verbunden',
  'ai.login_ready': 'Installiert und angemeldet', 'ai.login_missing': 'Auf diesem PC nicht gefunden. Installiere es zuerst.', 'ai.login_out': 'Installiert, aber nicht angemeldet. Öffne ein Terminal, tippe „{cmd}“ und melde dich an.', 'ai.offline': 'Läuft gerade nicht. Starte das Programm, dann neu prüfen.', 'ai.running': 'Läuft auf diesem PC', 'ai.local_missing': 'Auf diesem PC nicht gefunden. Installiere es zuerst.',
  'ai.claude_note': '{brand} startet nur dein selbst installiertes und angemeldetes Claude Code. Dafür gelten die Bedingungen von Anthropic. Der sicherste Weg ist der API-Schlüssel.',
  'ai.gpt_in': 'Mit ChatGPT anmelden', 'ai.gpt_wait': 'Warte auf Anmeldung …', 'ai.gpt_cancel': 'Abbrechen', 'ai.gpt_out': 'Abmelden', 'ai.gpt_ready': 'Mit ChatGPT angemeldet. Anfragen nutzen dein ChatGPT-Abo.', 'ai.gpt_usage': 'Nutzung ansehen', 'ai.gpt_program': 'Läuft über das installierte Programm. Von OpenAI vorgesehen ist für neue Apps die Anmeldung mit ChatGPT.', 'ai.gpt_none': 'Melde dich mit deinem ChatGPT-Konto an. Das Programm Codex brauchst du dafür nicht.',
  'ai.privacy': 'Seiteninhalt geht nur an den gewählten Anbieter, und nur wenn du fragst.',
}, {
  'ai.key': 'Your own API key', 'ai.key_text': 'You pay the provider only for what you use. The most direct way.',
  'ai.sub': 'Claude Code or Codex', 'ai.sub_text': 'Uses a subscription you already have, through the program on your PC.',
  'ai.local': 'Local model', 'ai.local_text': 'Runs on your PC, free and offline. Needs a strong graphics card or some patience.',
  'ai.service': 'Service', 'ai.key_label': 'API key', 'ai.key_where': 'Create your key at {url}. It is then kept in Windows Credential Manager.', 'ai.key_stored': 'A key is saved. It is never shown again.',
  'ai.key_new': 'New key', 'ai.key_missing': 'Paste your key first.', 'ai.key_remove': 'Delete key', 'ai.key_removed': 'Key deleted.', 'ai.base': 'Server address', 'ai.base_hint': 'Any service that speaks the OpenAI interface, for example https://server.example/v1', 'ai.base_missing': 'Enter an address that starts with http:// or https://.',
  'ai.key_optional': 'API key, if needed', 'ai.connect': 'Save and test', 'ai.use': 'Connect and test', 'ai.testing': 'Testing …', 'ai.ok': '{name} is answering. You are ready to go.', 'ai.fail': '{name} is not answering: {why}', 'ai.no_models': 'No model was found.', 'ai.no_answer': 'The test request got no answer.',
  'ai.recheck': 'Check again', 'ai.loading': 'Checking providers …', 'ai.model': 'Model', 'ai.connected': 'Connected',
  'ai.login_ready': 'Installed and signed in', 'ai.login_missing': 'Not found on this PC. Install it first.', 'ai.login_out': 'Installed, but not signed in. Open a terminal, type “{cmd}” and sign in.', 'ai.offline': 'Not running. Start the program, then check again.', 'ai.running': 'Running on this PC', 'ai.local_missing': 'Not found on this PC. Install it first.',
  'ai.claude_note': '{brand} only starts the Claude Code you installed and signed in to yourself. Anthropic’s terms apply. The safest way is the API key.',
  'ai.gpt_in': 'Continue with ChatGPT', 'ai.gpt_wait': 'Waiting for sign-in …', 'ai.gpt_cancel': 'Cancel', 'ai.gpt_out': 'Sign out', 'ai.gpt_ready': 'Signed in with ChatGPT. Requests use your ChatGPT plan.', 'ai.gpt_usage': 'Manage usage', 'ai.gpt_program': 'Runs through the installed program. For new apps, OpenAI intends sign-in with ChatGPT.', 'ai.gpt_none': 'Sign in with your ChatGPT account. You do not need the Codex program.',
  'ai.privacy': 'Page content goes only to the provider you choose, and only when you ask.',
});

const WHERE = { anthropic: 'platform.claude.com/settings/keys', openai: 'platform.openai.com/api-keys', openrouter: 'openrouter.ai/settings/keys' };
const GROUPS = { key: ['anthropic', 'openai', 'openrouter', 'compatible'], sub: ['claude_code', 'codex'], local: ['ollama', 'lmstudio'] };
const groupOf = (id) => Object.keys(GROUPS).find((g) => GROUPS[g].includes(id));

/** `onready(bool)` meldet, ob ein geprüfter Anbieter gewählt ist. */
export function provider(ctx, { onready = () => {} } = {}) {
  const { call, t, state } = ctx;
  const ai = () => ({ provider: '', model: '', base_url: '', commands: [], ...state.settings.ai });
  let infos = [], open = groupOf(ai().provider), service = GROUPS.key.includes(ai().provider) ? ai().provider : 'anthropic', result = null, connected = '', models = [], running = false;
  const el = h('div.pg-prov', { role: 'radiogroup', 'aria-label': t('ai.service') }, h('p.pg-note', { role: 'status' }, t('ai.loading')));
  const info = (id) => infos.find((p) => p.id === id);

  async function look() {
    try { infos = await call('ai.providers') ?? []; } catch (e) {
      el.replaceChildren(line('bad', t('pg.error', { why: e.message })), h('button.pg-btn', { onclick: look }, t('pg.retry')));
      return;
    }
    // Schon eingerichtet: gleich als verbunden zeigen und die Modelle nachladen.
    const { provider: id, model } = ai();
    if (id && model && info(id)?.state === 'ready' && connected !== id) {
      connected = id;
      onready(true);
      call('ai.models', { provider: id }).then((list) => { if (connected === id && !running) { models = list ?? []; draw(); } }, () => {});
    }
    draw();
  }

  /** Holt Modelle und stellt eine echte Mini-Anfrage. Gespeichert wird erst, wenn beides klappt, bis dahin gilt der alte Anbieter samt Schlüssel. */
  async function connect(id, { key, base } = {}) {
    if (running) return;
    running = true;
    const before = ai(), name = info(id)?.name ?? id;
    const base_url = base ?? (id === 'compatible' ? before.base_url : '');
    try {
      const list = await call('ai.models', { provider: id, key, base_url }) ?? [];
      if (!list.length) throw new Error(t('ai.no_models'));
      const model = before.provider === id && list.some((m) => m.id === before.model) ? before.model : list[0].id;
      const r = await call('ai.test', { provider: id, model, key, base_url });
      if (!r?.ok) throw new Error(r?.message ?? t('ai.no_answer'));
      await save(ctx, 'ai', { ...ai(), provider: id, base_url, model });
      try {
        // Zieht der eigene Server ohne Schlüssel um, braucht den alten niemand mehr.
        if (key || (id === 'compatible' && before.base_url && base_url !== before.base_url)) await call('ai.key', { provider: id, key, base_url });
      } catch (e) {
        // Nur den Anbieter zurücksetzen: Kurzbefehle können sich inzwischen geändert haben.
        await save(ctx, 'ai', { ...ai(), provider: before.provider, model: before.model, base_url: before.base_url }).catch(() => {});
        throw e;
      }
      models = list; connected = id;
      result = { id, el: line('good', t('ai.ok', { name })) };
      onready(true);
    } catch (e) {
      result = { id, el: line('bad', t('ai.fail', { name, why: e.message })) };
    }
    running = false;
    infos = await call('ai.providers').catch(() => infos) ?? infos;
    draw();
  }

  /** Anmeldung im Tab bei OpenAI, danach gleich verbinden und testen. */
  async function signIn(e) {
    const btn = e.currentTarget, stop = h('button.pg-link', { type: 'button', onclick: () => call('ai.sign_in_cancel').catch(() => {}) }, t('ai.gpt_cancel'));
    btn.after(stop);
    await busy(btn, t('ai.gpt_wait'), async () => {
      try { await call('ai.sign_in', { provider: 'codex' }); } catch (err) { result = { id: 'codex', el: line('bad', err.message) }; return draw(); }
      await look();
      await connect('codex');
    });
    stop.remove();
  }
  const signOut = async () => {
    result = null;
    // Ohne Netz ist man hier trotzdem abgemeldet, nur OpenAI weiß es noch nicht.
    try { await call('ai.sign_out', { provider: 'codex' }); } catch (err) { result = { id: 'codex', el: line('bad', err.message) }; }
    if (ai().provider === 'codex') { connected = ''; await save(ctx, 'ai', { ...ai(), provider: '', model: '' }); onready(false); }
    await look();
  };
  function codexExtra(p) {
    if (p.account) return h('div.pg-prov-act', {}, h('button.pg-link', { type: 'button', onclick: () => ctx.newTab('https://chatgpt.com/settings/usage') }, t('ai.gpt_usage')), h('button.pg-link', { type: 'button', onclick: signOut }, t('ai.gpt_out')));
    return h('div.pg-prov-act', {}, h('button.pg-btn', { type: 'button', onclick: signIn }, t('ai.gpt_in')));
  }

  const outcome = (id) => h('div.pg-prov-out', { role: 'status' }, result?.id === id && result.el, connected === id && models.length > 1 && h('label.pg-prov-model', {}, h('span', {}, t('ai.model')),
    select(t('ai.model'), models.map((m) => [m.id, m.name || m.id]), ai().model, (model) => save(ctx, 'ai', { ...ai(), model }))));

  function keyBody() {
    const own = service === 'compatible', has = info(service)?.state === 'ready';
    const base = h('input.pg-input', { id: 'pg-base', type: 'url', value: ai().base_url ?? '', placeholder: 'https://', spellcheck: false, autocomplete: 'off' });
    const key = h('input.pg-input', { id: 'pg-key', type: 'password', autocomplete: 'off', spellcheck: false, 'aria-describedby': 'pg-key-hint' });
    const err = h('div', { role: 'alert' });
    const btn = h('button.pg-btn.main', { type: 'submit' }, t('ai.connect'));
    return h('form.pg-prov-form', { onsubmit: (e) => {
      e.preventDefault();
      const k = key.value.trim(), b = base.value.trim();
      if (own && !/^https?:\/\/\S+/.test(b)) { err.replaceChildren(line('bad', t('ai.base_missing'))); return base.focus(); }
      if (!own && !k && !has) { err.replaceChildren(line('bad', t('ai.key_missing'))); return key.focus(); }
      err.replaceChildren();
      busy(btn, t('ai.testing'), () => { key.value = ''; return connect(service, { key: k, base: own ? b : undefined }); });
    } },
    h('div.pg-prov-field', {}, h('span', { 'aria-hidden': 'true' }, t('ai.service')), select(t('ai.service'), GROUPS.key.map((id) => [id, info(id)?.name ?? id]), service, (v) => { service = v; result = null; draw(); el.querySelector('.pg-select select')?.focus(); })),
    own && h('div.pg-prov-field', {}, h('label', { for: 'pg-base' }, t('ai.base')), base, h('small', {}, t('ai.base_hint'))),
    h('div.pg-prov-field', {}, h('label', { for: 'pg-key' }, t(has ? 'ai.key_new' : own ? 'ai.key_optional' : 'ai.key_label')), key,
      h('small', { id: 'pg-key-hint' }, has ? t('ai.key_stored') : own ? '' : t('ai.key_where', { url: WHERE[service] }))),
    err, h('div.pg-prov-act', {}, btn, has && !own && h('button.pg-link', { type: 'button', onclick: async () => {
      try { await call('ai.key', { provider: service, key: '' }); result = { id: service, el: line('', t('ai.key_removed')) }; if (connected === service) connected = ''; if (ai().provider === service) { await save(ctx, 'ai', { ...ai(), provider: '', model: '' }); onready(false); } await look(); } catch (e) { err.replaceChildren(line('bad', t('pg.error', { why: e.message }))); }
    } }, t('ai.key_remove'))), outcome(service));
  }

  function programs(ids, login) {
    const cmd = { claude_code: 'claude', codex: 'codex login' };
    return h('div.pg-prov-list', {}, ids.map((id) => {
      const p = info(id) ?? { id, name: id, state: 'missing' }, ready = p.state === 'ready';
      const codex = id === 'codex';
      const text = codex ? t(p.account ? 'ai.gpt_ready' : ready ? 'ai.gpt_program' : 'ai.gpt_none') : ready ? t(login ? 'ai.login_ready' : 'ai.running') : p.state === 'signed_out' ? t('ai.login_out', { cmd: cmd[id] }) : p.state === 'offline' ? t('ai.offline') : t(login ? 'ai.login_missing' : 'ai.local_missing');
      const btn = ready && h('button.pg-btn', { type: 'button', 'aria-label': `${p.name}: ${t('ai.use')}`, onclick: () => busy(btn, t('ai.testing'), () => connect(id)) }, t('ai.use'));
      return h('div.pg-prov-row', {}, h('div', {}, h('strong', {}, p.name), h('p.pg-note', {}, text, ready && p.detail ? ` ${p.detail}` : ''), codex && codexExtra(p)), btn, outcome(id));
    }), login && h('p.pg-note.pg-prov-note', {}, t('ai.claude_note', { brand: state.brand })),
    ids.some((id) => info(id)?.state !== 'ready') && h('button.pg-link', { type: 'button', onclick: (e) => busy(e.currentTarget, t('ai.loading'), look) }, t('ai.recheck')));
  }

  function draw() {
    const focus = document.activeElement?.closest?.('.pg-prov-group')?.dataset.group;
    el.replaceChildren(...Object.keys(GROUPS).map((g) => {
      const on = g === open, done = GROUPS[g].includes(connected);
      return h('div.pg-prov-group', { 'data-group': g, 'data-open': String(on) },
        h('label.pg-prov-head', {}, h('input', { type: 'radio', name: 'pg-prov', checked: on, onchange: () => { open = g; draw(); el.querySelector(`[data-group="${g}"] input`)?.focus(); } }),
          h('span', {}, h('strong', {}, t(`ai.${g}`)), h('span.pg-note', {}, t(`ai.${g}_text`))), done && h('span.pg-prov-ok', {}, icon('check'), t('ai.connected'))),
        on && h('div.pg-prov-body', {}, g === 'key' ? keyBody() : programs(GROUPS[g], g === 'sub')));
    }), h('p.pg-note', {}, t('ai.privacy')));
    if (focus && !el.contains(document.activeElement)) el.querySelector(`[data-group="${focus}"] input`)?.focus();
  }
  look();
  return el;
}
