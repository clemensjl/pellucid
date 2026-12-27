// KI-Teil der Einstellungen. Wird nur geladen, wenn die Variante KI gewählt ist.
import { h, icon, toast, flush, toggle } from './kit.js';
import { provider } from './provider.js';
import { save } from './rows.js';
import { add } from '../i18n.js';
add({
  'set.provider': 'Anbieter und Modell', 'set.provider_text': 'Beim Verbinden stellt {brand} eine kurze echte Testanfrage.', 'set.now': 'Gerade verbunden: {name}, Modell {model}', 'set.now_none': 'Noch nichts verbunden. Bis dahin kann der Assistent nicht antworten.',
  'set.selection': 'Hilfe an markiertem Text', 'set.selection_text': 'Markierst du Text, erscheint eine kleine Leiste zum Erklären, Übersetzen und Umschreiben. Gesendet wird erst beim Klick.',
  'set.commands': 'Eigene Kurzbefehle', 'set.commands_text': 'Tippe im Assistenten / und den Namen, statt immer dasselbe zu schreiben.', 'set.cmd_name': 'Name', 'set.cmd_name_rule': 'Ein Wort, ohne Leerzeichen.', 'set.cmd_name_fixed': 'Leerzeichen gehen hier nicht, darum steht jetzt ein Bindestrich.', 'set.cmd_prompt': 'Anweisung', 'set.cmd_name_hint': 'kurz', 'set.cmd_prompt_hint': 'Fass diese Seite in drei Sätzen zusammen.', 'set.cmd_add': 'Kurzbefehl anlegen', 'set.cmd_edit': '/{name} ändern', 'set.cmd_save': 'Speichern', 'set.cmd_cancel': 'Abbrechen',
  'set.cmd_delete': '/{name} löschen', 'set.cmd_deleted': '/{name} gelöscht', 'set.cmd_bad_name': 'Nimm einen Namen ohne Leerzeichen und ohne /.', 'set.cmd_taken': '/{name} gibt es schon.', 'set.cmd_bad_prompt': 'Schreib dazu, was die KI tun soll.',
}, {
  'set.provider': 'Provider and model', 'set.provider_text': 'When you connect, {brand} sends one short test request.', 'set.now': 'Connected to {name}, model {model}', 'set.now_none': 'Not connected yet. The assistant can’t answer until you connect a provider.',
  'set.selection': 'Help with selected text', 'set.selection_text': 'Select text to see a small bar with options to explain, translate, or rewrite it. Nothing is sent until you click.',
  'set.commands': 'Custom commands', 'set.commands_text': 'In the assistant, type / and a command’s name instead of writing the same prompt again.', 'set.cmd_name': 'Name', 'set.cmd_name_rule': 'One word, no spaces.', 'set.cmd_name_fixed': 'Spaces aren’t allowed, so we added a hyphen.', 'set.cmd_prompt': 'Prompt', 'set.cmd_name_hint': 'summary', 'set.cmd_prompt_hint': 'Summarize this page in three sentences.', 'set.cmd_add': 'Add command', 'set.cmd_edit': 'Edit /{name}', 'set.cmd_save': 'Save', 'set.cmd_cancel': 'Cancel',
  'set.cmd_delete': 'Delete /{name}', 'set.cmd_deleted': '/{name} deleted', 'set.cmd_bad_name': 'Use a name without spaces or slashes.', 'set.cmd_taken': '/{name} already exists.', 'set.cmd_bad_prompt': 'Describe what the AI should do.',
});
const NAMES = { anthropic: 'Anthropic', openai: 'OpenAI', openrouter: 'OpenRouter', compatible: 'Server', ollama: 'Ollama', lmstudio: 'LM Studio', claude_code: 'Claude Code', codex: 'ChatGPT' };

export function rows(ctx) {
  const { state, t } = ctx;
  const wide = (id, ...kids) => h('div.pg-row.wide', {}, h('div.pg-row-text', {}, h('h3', {}, t(`set.${id}`)), h('p.pg-note', {}, t(`set.${id}_text`, { brand: state.brand }))), h('div.pg-stack', {}, ...kids));
  const selection = toggle(t('set.selection'), state.settings.ai?.selection_bar ?? true, (on, el) => save(ctx, 'ai', { ...state.settings.ai, selection_bar: on }).catch((e) => { el.checked = !on; toast(ctx, t('pg.error', { why: e.message })); }));
  const now = h('p.pg-now', { role: 'status' });
  const tell = () => { const a = state.settings.ai ?? {}; now.textContent = a.provider && a.model ? t('set.now', { name: NAMES[a.provider] ?? a.provider, model: a.model }) : t('set.now_none'); };
  tell();
  ctx.on('settings', (s) => { state.settings = s; tell(); });
  return [wide('provider', now, provider(ctx, { onready: tell })), h('div.pg-row', {}, h('div.pg-row-text', {}, h('h3', {}, t('set.selection')), h('p.pg-note', {}, t('set.selection_text'))), selection), wide('commands', commands(ctx))];
}

function commands(ctx) {
  const { state, t } = ctx, el = h('div.pg-cmds');
  const all = () => state.settings.ai?.commands ?? [];
  const put = (list) => save(ctx, 'ai', { ...state.settings.ai, commands: list });
  let editing = null; // Index, -1 für einen neuen, null für keinen

  function form(i) {
    const c = all()[i] ?? { name: '', prompt: '' };
    const name = h('input.pg-input', { id: 'pg-cmd-n', value: c.name, maxLength: 24, placeholder: t('set.cmd_name_hint'), spellcheck: false, autocomplete: 'off' });
    // Leerzeichen gehen in einem Kurzbefehl nicht. Statt zu schimpfen wird gleich ein Bindestrich daraus.
    const hint = h('small.pg-note', { id: 'pg-cmd-h', role: 'status' }, t('set.cmd_name_rule'));
    name.setAttribute('aria-describedby', 'pg-cmd-h');
    name.oninput = () => {
      const clean = name.value.replace(/^[\s/]+/, '').replace(/[\s/]+/g, '-');
      if (clean === name.value) return;
      const end = name.selectionStart - (name.value.length - clean.length);
      name.value = clean; name.setSelectionRange(end, end);
      hint.textContent = t('set.cmd_name_fixed');
    };
    const prompt = h('textarea.pg-input', { id: 'pg-cmd-p', value: c.prompt, placeholder: t('set.cmd_prompt_hint'), rows: 3 });
    const err = h('p.pg-state.bad', { role: 'alert' });
    const stop = (text, field) => { err.textContent = text; field.focus(); };
    const leave = () => { editing = null; draw(); el.querySelector('.pg-cmd-add')?.focus(); };
    return h('form.pg-cmd-form', { onkeydown: (e) => { if (e.key === 'Escape') leave(); }, onsubmit: (e) => {
      e.preventDefault();
      const n = name.value.trim().replace(/-+$/, ''), p = prompt.value.trim();
      if (!n || /[\s/]/.test(n)) return stop(t('set.cmd_bad_name'), name);
      if (all().some((o, k) => k !== i && o.name.toLowerCase() === n.toLowerCase())) return stop(t('set.cmd_taken', { name: n }), name);
      if (!p) return stop(t('set.cmd_bad_prompt'), prompt);
      const list = [...all()];
      i < 0 ? list.push({ name: n, prompt: p }) : (list[i] = { name: n, prompt: p });
      put(list).then(leave, (x) => stop(t('pg.error', { why: x.message }), name));
    } },
    h('div.pg-cmd-name', {}, h('label', { for: 'pg-cmd-n' }, t('set.cmd_name')), h('span', {}, '/', name), hint), h('div', {}, h('label', { for: 'pg-cmd-p' }, t('set.cmd_prompt')), prompt), err,
    h('div.pg-prov-act', {}, h('button.pg-btn.main', { type: 'submit' }, t('set.cmd_save')), h('button.pg-btn', { type: 'button', onclick: leave }, t('set.cmd_cancel'))));
  }
  function draw() {
    el.replaceChildren(...all().map((c, i) => (i === editing ? form(i) : h('div.pg-cmd', {},
      h('button.pg-cmd-main', { disabled: editing !== null, 'aria-label': t('set.cmd_edit', { name: c.name }), onclick: () => { flush(); editing = i; draw(); el.querySelector('#pg-cmd-n').focus(); } }, h('strong', {}, `/${c.name}`), h('span', {}, c.prompt)),
      h('button.pg-round', { disabled: editing !== null, 'aria-label': t('set.cmd_delete', { name: c.name }), title: t('set.cmd_delete', { name: c.name }), onclick: () => {
        put(all().filter((_, k) => k !== i)).then(() => { draw(); toast(ctx, t('set.cmd_deleted', { name: c.name }), { undo: () => put(all().toSpliced(i, 0, c)).then(draw) }); }, (e) => toast(ctx, t('pg.error', { why: e.message })));
      } }, icon('trash'))))),
    editing === -1 ? form(-1) : h('button.pg-btn.pg-cmd-add', { onclick: () => { flush(); editing = -1; draw(); el.querySelector('#pg-cmd-n').focus(); } }, t('set.cmd_add')));
  }
  draw();
  return el;
}
