// KI-Anbieter wählen und prüfen. Wird nur in der Variante KI geladen.
import sheet from './provider.css' with { type: 'css' };
import { h, icon, style, busy, select } from './kit.js';
import { save, state as line } from './rows.js';
import { add } from '../i18n.js';
import { inWords } from '../error-words.js';
import { on } from '../ipc.js';
style(sheet);
add({
  'ai.key': 'Eigener API-Schlüssel', 'ai.key_text': 'Du zahlst beim Anbieter nur, was du verbrauchst. Der direkteste Weg.',
  'ai.sub': 'Abo von Claude oder ChatGPT', 'ai.sub_text': 'Nutzt ein Abo, das du schon hast, und zählt zu dessen Kontingent.',
  'ai.local': 'Lokales Modell', 'ai.local_text': 'Läuft auf deinem PC, kostenlos und ohne Internet. Braucht eine starke Grafikkarte oder Geduld.',
  'ai.service': 'Dienst', 'ai.key_label': 'API-Schlüssel', 'ai.key_where': 'Er liegt danach in der Windows-Anmeldeinformationsverwaltung.', 'ai.key_make': 'Schlüssel bei {name} erstellen', 'ai.key_stored': 'Ein Schlüssel ist gespeichert. Er wird nicht wieder angezeigt.',
  'ai.key_new': 'Neuer Schlüssel', 'ai.key_missing': 'Füge zuerst deinen Schlüssel ein.', 'ai.key_remove': 'Schlüssel löschen', 'ai.key_removed': 'Schlüssel gelöscht.', 'ai.base': 'Adresse des Servers', 'ai.base_hint': 'Jeder Dienst, der die OpenAI-Schnittstelle spricht, zum Beispiel https://server.example/v1', 'ai.base_missing': 'Gib eine Adresse ein, die mit http:// oder https:// beginnt.',
  'ai.plain': 'Diese Adresse ist nicht verschlüsselt. Dein Schlüssel und alles, was du fragst, lässt sich unterwegs mitlesen, etwa im selben WLAN. Sicher ist eine Adresse mit https://.', 'ai.plain_go': 'Trotzdem unverschlüsselt senden',
  'ai.key_optional': 'API-Schlüssel, falls nötig', 'ai.connect': 'Speichern und testen', 'ai.use': 'Verbinden und testen', 'ai.testing': 'Wird getestet …', 'ai.ok': '{name} antwortet. Du kannst loslegen.', 'ai.fail': '{name} antwortet nicht: {why}', 'ai.no_models': 'Es wurde kein Modell gefunden.', 'ai.no_answer': 'Die Testanfrage blieb ohne Antwort.',
  'ai.recheck': 'Neu prüfen', 'ai.loading': 'Anbieter werden geprüft …', 'ai.model': 'Modell', 'ai.connected': 'Verbunden',
  'ai.login_ready': 'Installiert und angemeldet', 'ai.login_missing': 'Auf diesem PC nicht gefunden. Installiere es zuerst.', 'ai.login_out': 'Installiert, aber nicht angemeldet. Öffne ein Terminal, tippe „{cmd}“ und melde dich an.', 'ai.offline': 'Läuft gerade nicht. Starte das Programm, dann neu prüfen.', 'ai.running': 'Läuft auf diesem PC', 'ai.local_missing': 'Auf diesem PC nicht gefunden. Installiere es zuerst.',
  'ai.claude_note': '{brand} startet nur dein selbst installiertes und angemeldetes Claude Code. Dafür gelten die Bedingungen von Anthropic. Der sicherste Weg ist der API-Schlüssel.',
  'ai.found_wait': 'Schaut nach, was auf diesem PC schon eingerichtet ist …', 'ai.found_one': '{name} ist auf diesem PC schon angemeldet', 'ai.found_two': 'Claude Code und Codex sind auf diesem PC schon angemeldet', 'ai.found_claude': 'Als KI-Anbieter übernehmen? {brand} stellt dafür eine kurze Testfrage, die zu deinem Abo zählt.', 'ai.found_gpt': 'Du hast also ein ChatGPT-Abo. Um es hier zu nutzen, meldest du dich einmal bei OpenAI an.', 'ai.found_gpt_in': 'Als KI-Anbieter übernehmen? Du bist hier schon mit ChatGPT angemeldet.', 'ai.found_both': 'Welches Abo soll {brand} übernehmen? Bei ChatGPT meldest du dich dafür einmal bei OpenAI an.', 'ai.found_take': 'Übernehmen', 'ai.found_take_name': '{name} übernehmen', 'ai.found_other': 'Anderen wählen',
  'ai.gpt_in': 'Weiter mit ChatGPT', 'ai.gpt_wait': 'Die Anmeldung ist in einem Tab offen. Danach geht es hier von selbst weiter.', 'ai.gpt_opening': 'Die Anmeldung wird geöffnet …', 'ai.gpt_show': 'Anmeldung zeigen', 'ai.gpt_cancel': 'Abbrechen', 'ai.gpt_out': 'Abmelden', 'ai.gpt_ready': 'Mit ChatGPT angemeldet. Anfragen nutzen dein ChatGPT-Abo.', 'ai.gpt_usage': 'Nutzung verwalten', 'ai.gpt_none': 'Für Codex und ChatGPT: Melde dich mit deinem Konto bei OpenAI an, mehr brauchst du nicht.',
  'ai.gpt_stopped': 'Anmeldung abgebrochen. Du kannst sie jederzeit neu starten.', 'ai.gpt_closed': 'Der Tab mit der Anmeldung ist zu, darum wurde sie abgebrochen. Du kannst sie jederzeit neu starten.',
  'ai.gpt_told': 'Du nutzt jetzt dein ChatGPT-Abo', 'ai.gpt_told_text': 'Was du die KI in {brand} fragst, zählt zum Kontingent deines ChatGPT-Abos. Wie viel davon verbraucht ist und welche Grenze gilt, siehst und änderst du in den Einstellungen von ChatGPT.', 'ai.gpt_told_ok': 'Verstanden',
  'ai.privacy': 'Seiteninhalt geht nur an den gewählten Anbieter, und nur wenn du fragst.',
}, {
  'ai.key': 'Your own API key', 'ai.key_text': 'You pay the provider only for what you use. The most direct way.',
  'ai.sub': 'Claude or ChatGPT subscription', 'ai.sub_text': 'Uses a subscription you already have and counts towards its limits.',
  'ai.local': 'Local model', 'ai.local_text': 'Runs on your PC, free and offline. Needs a strong graphics card or some patience.',
  'ai.service': 'Service', 'ai.key_label': 'API key', 'ai.key_where': 'It is then kept in Windows Credential Manager.', 'ai.key_make': 'Create a key at {name}', 'ai.key_stored': 'A key is saved. It is never shown again.',
  'ai.key_new': 'New key', 'ai.key_missing': 'Paste your key first.', 'ai.key_remove': 'Delete key', 'ai.key_removed': 'Key deleted.', 'ai.base': 'Server address', 'ai.base_hint': 'Any service that speaks the OpenAI interface, for example https://server.example/v1', 'ai.base_missing': 'Enter an address that starts with http:// or https://.',
  'ai.plain': 'This address is not encrypted. Your key and everything you ask can be read along the way, for example on the same Wi-Fi. An address with https:// is safe.', 'ai.plain_go': 'Send unencrypted anyway',
  'ai.key_optional': 'API key, if needed', 'ai.connect': 'Save and test', 'ai.use': 'Connect and test', 'ai.testing': 'Testing …', 'ai.ok': '{name} is answering. You are ready to go.', 'ai.fail': '{name} is not answering: {why}', 'ai.no_models': 'No model was found.', 'ai.no_answer': 'The test request got no answer.',
  'ai.recheck': 'Check again', 'ai.loading': 'Checking providers …', 'ai.model': 'Model', 'ai.connected': 'Connected',
  'ai.login_ready': 'Installed and signed in', 'ai.login_missing': 'Not found on this PC. Install it first.', 'ai.login_out': 'Installed, but not signed in. Open a terminal, type “{cmd}” and sign in.', 'ai.offline': 'Not running. Start the program, then check again.', 'ai.running': 'Running on this PC', 'ai.local_missing': 'Not found on this PC. Install it first.',
  'ai.claude_note': '{brand} only starts the Claude Code you installed and signed in to yourself. Anthropic’s terms apply. The safest way is the API key.',
  'ai.found_wait': 'Checking what is already set up on this PC …', 'ai.found_one': '{name} is already signed in on this PC', 'ai.found_two': 'Claude Code and Codex are already signed in on this PC', 'ai.found_claude': 'Use it as your AI provider? {brand} sends a short test question, which counts towards your subscription.', 'ai.found_gpt': 'So you have a ChatGPT plan. To use it here, sign in to OpenAI once.', 'ai.found_gpt_in': 'Use it as your AI provider? You are already signed in with ChatGPT here.', 'ai.found_both': 'Which subscription should {brand} use? For ChatGPT you sign in to OpenAI once.', 'ai.found_take': 'Use it', 'ai.found_take_name': 'Use {name}', 'ai.found_other': 'Choose another',
  'ai.gpt_in': 'Continue with ChatGPT', 'ai.gpt_wait': 'The sign-in is open in a tab. It continues here by itself afterwards.', 'ai.gpt_opening': 'Opening the sign-in …', 'ai.gpt_show': 'Show sign-in', 'ai.gpt_cancel': 'Cancel', 'ai.gpt_out': 'Sign out', 'ai.gpt_ready': 'Signed in with ChatGPT. Requests use your ChatGPT plan.', 'ai.gpt_usage': 'Manage usage', 'ai.gpt_none': 'For Codex and ChatGPT: sign in with your OpenAI account, nothing else is needed.',
  'ai.gpt_stopped': 'Sign-in cancelled. You can start it again any time.', 'ai.gpt_closed': 'The sign-in tab was closed, so the sign-in was cancelled. You can start it again any time.',
  'ai.gpt_told': 'You’re using your ChatGPT plan', 'ai.gpt_told_text': 'What you ask the AI in {brand} counts towards your ChatGPT plan. You can see and manage your usage in ChatGPT settings.', 'ai.gpt_told_ok': 'Got it',
  'ai.privacy': 'Page content goes only to the provider you choose, and only when you ask.',
});

const WHERE = { anthropic: 'platform.claude.com/settings/keys', openai: 'platform.openai.com/api-keys', openrouter: 'openrouter.ai/settings/keys' };
const GROUPS = { key: ['anthropic', 'openai', 'openrouter', 'compatible'], sub: ['claude_code', 'codex'], local: ['ollama', 'lmstudio'] };
const groupOf = (id) => Object.keys(GROUPS).find((g) => GROUPS[g].includes(id));
/** Unverschlüsselt und nicht auf diesem PC. Die Sperre selbst sitzt in der App. */
const readable = (base) => { try { const u = new URL(base); return u.protocol === 'http:' && !/^(localhost|127(\.\d+){3}|\[::1\])$/i.test(u.hostname); } catch { return false; } };
const USAGE = 'https://chatgpt.com/settings/usage';

/** Die Anmeldung mit ChatGPT überlebt den Wechsel in ihren Tab: Die Einstellungen werden dabei abgebaut und danach neu gezeichnet. */
const login = { busy: false, tab: null, ok: false, note: null, at: 0, draw: () => {} };
on('ai.sign_in', (d) => { login.tab = d.tab; login.draw(); });
async function signIn(call) {
  if (login.busy) return;
  Object.assign(login, { busy: true, ok: false, note: null });
  login.draw();
  try {
    const r = await call('ai.sign_in', { provider: 'codex' });
    if (r?.signed_in) login.ok = true; else login.note = ['', r?.closed ? 'ai.gpt_closed' : 'ai.gpt_stopped'];
  } catch (e) { login.note = ['bad', '', e.message]; }
  Object.assign(login, { busy: false, tab: null, at: Date.now() });
  login.draw();
}

/** `onready(bool)` meldet, ob ein geprüfter Anbieter gewählt ist. */
export function provider(ctx, { onready = () => {} } = {}) {
  const { call, t, state } = ctx;
  const ai = () => ({ provider: '', model: '', base_url: '', commands: [], ...state.settings.ai });
  let infos = [], open = groupOf(ai().provider), service = GROUPS.key.includes(ai().provider) ? ai().provider : 'anthropic', result = null, connected = '', models = [], running = '';
  // Was auf dem PC schon angemeldet ist, wird zuerst angeboten. `null`: noch nicht bekannt, `[]`: nichts oder abgelehnt.
  const back = login.busy || Date.now() - login.at < 30000; // gerade in oder aus der Anmeldung
  let found = ai().provider || back ? [] : null;
  const el = h('div.pg-prov', { role: 'radiogroup', 'aria-label': t('ai.service') }, h('p.pg-note', { role: 'status' }, t('ai.loading')));
  const info = (id) => infos.find((p) => p.id === id);

  async function discover() {
    const search = call('ai.found').then((ids) => { if (found !== null) return; found = ids ?? []; }, () => { found ??= []; });
    // Kommt die Antwort spät, steht die normale Auswahl schon da. Wer dort noch nichts angefasst hat, bekommt das Angebot trotzdem.
    search.then(() => { if (found.length && infos.length && !open && !running && !login.busy) draw(); });
    await Promise.race([search, new Promise((done) => { setTimeout(done, 3000); })]);
  }
  async function look() {
    try { infos = inWords(await call('ai.providers')); } catch (e) {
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
    settle();
    draw();
  }

  /** Holt Modelle und stellt eine echte Mini-Anfrage. Gespeichert wird erst, wenn beides klappt, bis dahin gilt der alte Anbieter samt Schlüssel. */
  async function connect(id, { key, base, plain } = {}) {
    if (running) return;
    running = id;
    // Das Formular bleibt stehen, dort meldet sich der Knopf selbst.
    if (!GROUPS.key.includes(id)) { result = null; draw(); }
    const before = ai(), name = info(id)?.name ?? id;
    const base_url = base ?? (id === 'compatible' ? before.base_url : '');
    try {
      const list = await call('ai.models', { provider: id, key, base_url, plain }) ?? [];
      if (!list.length) throw new Error(t('ai.no_models'));
      const model = before.provider === id && list.some((m) => m.id === before.model) ? before.model : list[0].id;
      const r = await call('ai.test', { provider: id, model, key, base_url, plain });
      if (!r?.ok) throw new Error(r?.message ?? t('ai.no_answer'));
      await save(ctx, 'ai', { ...ai(), provider: id, base_url, model });
      try {
        // Der alte Schlüssel eines eigenen Servers gilt ohnehin nur für dessen Adresse.
        if (key) await call('ai.key', { provider: id, key, base_url, plain });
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
    running = '';
    infos = await call('ai.providers').then(inWords).catch(() => infos);
    draw();
  }

  /** Übernimmt das Ergebnis der Anmeldung: Meldung zeigen oder gleich verbinden und testen. Wer erst viel später zurückkommt, drückt dafür selbst. */
  function settle() {
    if (login.busy || !el.isConnected) return;
    const { ok, note } = login, fresh = Date.now() - login.at < 30000;
    Object.assign(login, { ok: false, note: null });
    if (!fresh) return;
    if (note) result = { id: 'codex', el: line(note[0], note[2] ?? t(note[1])) };
    if (!ok) return;
    if (!localStorage.getItem('ai.gpt_told')) { localStorage.setItem('ai.gpt_told', '1'); told(); }
    const gpt = info('codex');
    if (gpt) gpt.state = 'ready';
    look().then(() => connect('codex'));
  }
  /** Einmal nach der ersten Anmeldung, so verlangt es OpenAI. */
  function told() {
    const d = h('dialog.pg-dialog', { onclose: () => d.remove(), onclick: (e) => { if (e.target === d) d.close(); } },
      h('form', { method: 'dialog' }, h('h2', { id: 'pg-told' }, t('ai.gpt_told')), h('p', {}, t('ai.gpt_told_text', { brand: state.brand })), h('div.pg-dialog-act', {}, h('button.pg-btn.main', {}, t('ai.gpt_told_ok')))));
    d.setAttribute('aria-labelledby', 'pg-told');
    document.body.append(d);
    d.showModal();
  }
  const signOut = async () => {
    result = null;
    // Ohne Netz ist man hier trotzdem abgemeldet, nur OpenAI weiß es noch nicht.
    try { await call('ai.sign_out', { provider: 'codex' }); } catch (err) { result = { id: 'codex', el: line('bad', err.message) }; }
    if (ai().provider === 'codex') { connected = ''; await save(ctx, 'ai', { ...ai(), provider: '', model: '' }); onready(false); }
    await look();
  };
  const outcome = (id) => h('div.pg-prov-out', { role: 'status' }, result?.id === id && result.el, connected === id && models.length > 1 && h('label.pg-prov-model', {}, h('span', {}, t('ai.model')),
    select(t('ai.model'), models.map((m) => [m.id, m.name || m.id]), ai().model, (model) => save(ctx, 'ai', { ...ai(), model }))));

  function keyBody() {
    const own = service === 'compatible', has = info(service)?.state === 'ready';
    const base = h('input.pg-input', { id: 'pg-base', type: 'url', value: ai().base_url ?? '', placeholder: 'https://', spellcheck: false, autocomplete: 'off' });
    const key = h('input.pg-input', { id: 'pg-key', type: 'password', autocomplete: 'off', spellcheck: false, 'aria-describedby': 'pg-key-hint' });
    const err = h('div', { role: 'alert' });
    const btn = h('button.pg-btn.main', { type: 'submit' }, t('ai.connect'));
    let plain = ''; // Adresse, für die jemand das Mitlesen in Kauf nimmt
    return h('form.pg-prov-form', { onsubmit: (e) => {
      e.preventDefault();
      const k = key.value.trim(), b = base.value.trim();
      if (own && !/^https?:\/\/\S+/.test(b)) { err.replaceChildren(line('bad', t('ai.base_missing'))); return base.focus(); }
      if (!own && !k && !has) { err.replaceChildren(line('bad', t('ai.key_missing'))); return key.focus(); }
      if (own && k && plain !== b && readable(b)) {
        const go = h('button.pg-btn', { type: 'button', onclick: () => { plain = b; e.target.requestSubmit(btn); } }, t('ai.plain_go'));
        err.replaceChildren(line('bad', t('ai.plain')), go);
        return go.focus();
      }
      err.replaceChildren();
      busy(btn, t('ai.testing'), () => { key.value = ''; return connect(service, { key: k, base: own ? b : undefined, plain: own && plain === b }); });
    } },
    h('div.pg-prov-field', {}, h('span', { 'aria-hidden': 'true' }, t('ai.service')), select(t('ai.service'), GROUPS.key.map((id) => [id, info(id)?.name ?? id]), service, (v) => { service = v; result = null; draw(); el.querySelector('.pg-select select')?.focus(); })),
    own && h('div.pg-prov-field', {}, h('label', { for: 'pg-base' }, t('ai.base')), base, h('small', {}, t('ai.base_hint'))),
    h('div.pg-prov-field', {}, h('label', { for: 'pg-key' }, t(has ? 'ai.key_new' : own ? 'ai.key_optional' : 'ai.key_label')), key,
      h('small', { id: 'pg-key-hint' }, has ? t('ai.key_stored') : own ? '' : t('ai.key_where'))),
    err, h('div.pg-prov-act', {}, btn, !own && h('button.pg-link', { type: 'button', onclick: () => ctx.newTab(`https://${WHERE[service]}`) }, t('ai.key_make', { name: info(service)?.name ?? service })), has && !own && h('button.pg-link', { type: 'button', onclick: async () => {
      try { await call('ai.key', { provider: service, key: '' }); result = { id: service, el: line('', t('ai.key_removed')) }; if (connected === service) connected = ''; if (ai().provider === service) { await save(ctx, 'ai', { ...ai(), provider: '', model: '' }); onready(false); } await look(); } catch (e) { err.replaceChildren(line('bad', t('pg.error', { why: e.message }))); }
    } }, t('ai.key_remove'))), outcome(service));
  }

  /** Name und Lage links, genau ein Knopf rechts. `more`: Nebensachen unter dem Text. */
  const row = (p, text, btn, more) => h('div.pg-prov-row', {}, h('div', {}, h('strong', {}, p.name), h('p.pg-note', {}, text), more && h('div.pg-prov-act', {}, more)), btn, outcome(p.id));
  function use(p) {
    const on = running === p.id;
    return h('button.pg-btn', { type: 'button', ariaBusy: on ? 'true' : null, 'aria-label': `${p.name}: ${t(on ? 'ai.testing' : 'ai.use')}`, onclick: () => connect(p.id) }, t(on ? 'ai.testing' : 'ai.use'));
  }
  const quiet = (key, onclick) => h('button.pg-link', { type: 'button', onclick }, t(key));
  const gptButton = (onclick) => h('button.pg-btn.pg-gpt', { type: 'button', onclick }, h('i', { 'aria-hidden': 'true' }), t('ai.gpt_in'));
  function chatgpt(p) {
    if (login.busy) {
      return row(p, t(login.tab ? 'ai.gpt_wait' : 'ai.gpt_opening'), h('button.pg-btn', { type: 'button', onclick: () => call('ai.sign_in_cancel').catch(() => {}) }, t('ai.gpt_cancel')),
        login.tab && quiet('ai.gpt_show', () => call('tab.select', { id: login.tab })));
    }
    if (p.state === 'ready') return row(p, t('ai.gpt_ready'), use(p), [quiet('ai.gpt_usage', () => ctx.newTab(USAGE)), quiet('ai.gpt_out', signOut)]);
    return row(p, t('ai.gpt_none'), gptButton(() => { result = null; signIn(call); }));
  }
  function programs(ids, sub) {
    return h('div.pg-prov-list', {}, ids.map((id) => {
      const p = info(id) ?? { id, name: id, state: 'missing' }, ready = p.state === 'ready';
      if (id === 'codex') return chatgpt(p);
      const text = ready ? t(sub ? 'ai.login_ready' : 'ai.running') : p.state === 'signed_out' ? t('ai.login_out', { cmd: 'claude' }) : p.state === 'offline' ? t('ai.offline') : t(sub ? 'ai.login_missing' : 'ai.local_missing');
      return row(p, `${text}${ready && p.detail ? ` ${p.detail}` : ''}`, ready && use(p));
    }), sub && h('p.pg-note.pg-prov-note', {}, t('ai.claude_note', { brand: state.brand })),
    ids.some((id) => id !== 'codex' && info(id)?.state !== 'ready') && h('button.pg-link', { type: 'button', onclick: (e) => busy(e.currentTarget, t('ai.loading'), look) }, t('ai.recheck')));
  }

  /** Ein eingerichtetes Abo auf diesem PC: ein Druck genügt, statt durch die Auswahl zu gehen. */
  function offer() {
    const inside = info('codex')?.state === 'ready', both = found.length > 1;
    const leave = (group) => { found = []; open = group; };
    const btn = (id) => (id === 'codex' && !inside ? gptButton(() => { leave('sub'); signIn(call); })
      : h(both ? 'button.pg-btn' : 'button.pg-btn.main', { type: 'button', onclick: () => { leave('sub'); connect(id); } }, both ? t('ai.found_take_name', { name: info(id)?.name ?? id }) : t('ai.found_take')));
    const [id] = found;
    return h('section.pg-prov-offer', { 'aria-labelledby': 'pg-found' },
      h('h2', { id: 'pg-found' }, both ? t('ai.found_two') : t('ai.found_one', { name: id === 'claude_code' ? 'Claude Code' : inside ? 'ChatGPT' : 'Codex' })),
      h('p.pg-note', {}, t(both ? 'ai.found_both' : id === 'claude_code' ? 'ai.found_claude' : inside ? 'ai.found_gpt_in' : 'ai.found_gpt', { brand: state.brand })),
      h('div.pg-prov-act', {}, found.map(btn), h('button.pg-link', { type: 'button', onclick: () => { leave(open); draw(); el.querySelector('.pg-prov-head input')?.focus(); } }, t('ai.found_other'))),
      found.includes('claude_code') && h('p.pg-note', {}, t('ai.claude_note', { brand: state.brand })));
  }

  function draw() {
    if (found?.length) return el.replaceChildren(offer());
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
  // Die jüngste Fläche zeigt den Stand der Anmeldung, ältere sind schon abgebaut.
  login.draw = () => { if (el.isConnected && infos.length) { settle(); draw(); } };
  if (back) open = 'sub';
  if (found) look();
  else { el.firstChild.textContent = t('ai.found_wait'); discover().then(look); }
  return el;
}
