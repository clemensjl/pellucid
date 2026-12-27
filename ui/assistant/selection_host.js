// Gegenstelle der Leiste an markiertem Text. Die Leiste (ui/overlay/selection.js) liegt im Overlay
// und bekommt keine `ai.*`-Ereignisse, deshalb stellt die Oberfläche die Anfrage und reicht weiter.
// Vom Overlay: overlay.pick {from: 'selection', do, …}. Zum Overlay: overlay.post {to: 'selection', id, …}.
import { language } from '../i18n.js';

const PROMPTS = {
  de: {
    explain: 'Erkläre den markierten Text kurz und verständlich, höchstens fünf Sätze. Bei einem einzelnen Begriff: was er bedeutet.',
    translate: 'Übersetze den markierten Text ins Deutsche. Ist er schon deutsch, dann ins Englische. Gib nur die Übersetzung aus.',
    rewrite: 'Schreibe den markierten Text klarer und flüssiger. Sprache, Inhalt, Anrede und Absätze bleiben gleich. Gib nur den neuen Text aus, ohne Anführungszeichen und ohne Kommentar.',
    shorten: 'Kürze den markierten Text auf etwa die Hälfte. Sprache, Anrede und alle wichtigen Angaben bleiben. Gib nur den neuen Text aus, ohne Anführungszeichen und ohne Kommentar.',
    fix: 'Bessere Rechtschreibung, Grammatik und Zeichensetzung im markierten Text aus. Ändere sonst nichts, auch nicht Sprache und Wortwahl. Gib nur den neuen Text aus, ohne Anführungszeichen und ohne Kommentar.',
  },
  en: {
    explain: 'Explain the selected text briefly and clearly, in five sentences at most. If it is a single term, say what it means.',
    translate: 'Translate the selected text into English. If it is already in English, translate it into German. Output only the translation.',
    rewrite: 'Rewrite the selected text so it is clearer and reads better. Keep the language, content, form of address, and paragraphs the same. Output only the new text, without quotes or comments.',
    shorten: 'Shorten the selected text to about half its length. Keep the language, form of address, and all important details. Output only the new text, without quotes or comments.',
    fix: 'Fix the spelling, grammar, and punctuation in the selected text. Change nothing else, not even language or wording. Output only the new text, without quotes or comments.',
  },
};
const LONGEST = 20000;

export function hostSelection(ctx, column) {
  const { call, on } = ctx;
  let current = null;   // {tab, text, editable, x, y}
  let held = null;      // Markierung, zu der die gezeigte Leiste gehört, auch wenn sie in der Seite schon weg ist
  let shown = '', timer = 0;  // Kennung der offenen Leiste
  let preview = false;
  let run = null;       // {chat, id}
  let n = 0;
  const wanted = () => ctx.settings.ai?.selection_bar !== false;
  const post = (data) => call('overlay.post', { to: 'selection', ...data }).catch(() => {});

  function stop() {
    if (!run) return;
    const { chat } = run;
    run = null;
    call('ai.stop', { chat }).catch(() => {});
    call('ai.reset', { chat }).catch(() => {});
  }
  function hide() {
    clearTimeout(timer);
    stop();
    preview = false;
    if (shown) { shown = ''; call('overlay.hide').catch(() => {}); }
  }
  /** `start`: gleich damit loslegen, gewählt im Rechtsklickmenü. */
  async function show(start) {
    const s = current;
    if (!s) return;
    const target = await column.provider();
    if (s !== current) return;
    held = s;
    preview = false;
    shown = `sel${++n}`;
    const at = { x: Math.round(s.x), y: Math.round(s.y + 8), w: 340, h: 44 };
    const { settings, state } = ctx;
    const ui = { language: settings.language, system: state.language, theme: document.documentElement.dataset.theme };
    call('overlay.show', { kind: 'selection', nr: shown, ...at, ui, data: { ...at, nr: shown, editable: !!s.editable, text: s.text, target, start, bounds: { w: innerWidth, h: innerHeight } } }).catch(() => {});
  }

  on('ai.selection', (s) => {
    const text = (s.text ?? '').trim();
    clearTimeout(timer);
    if (!text) {
      current = null;
      column.marked(null);
      // Eine offene Vorschau bleibt, bis man sie schließt.
      if (shown && !preview) hide();
      return;
    }
    if (shown) hide();
    current = { ...s, text: s.text.slice(0, LONGEST) };
    column.marked({ tab: s.tab, text: current.text });
    // Ein gekürzter Text darf nie als Ersatz zurück ins Eingabefeld.
    if (s.editable && s.text.length > LONGEST) return;
    // Bei offener Spalte ist der Text dort schon angehängt, die Leiste wäre doppelt.
    if (!wanted() || text.length < 2 || (column.columnOpen() && !s.editable)) return;
    timer = setTimeout(() => show(), 280);
  });
  // Aus dem Rechtsklickmenü. Eingabefelder bietet es nicht an, dort regelt das die Leiste mit ihrem Schutz für Geheimes.
  on('ai.menu', (d) => {
    clearTimeout(timer);
    if (shown) hide();
    current = { tab: d.tab, text: d.text.slice(0, LONGEST), editable: false, x: d.x, y: d.y };
    if (d.do === 'ask') column.ask({ tab: d.tab, text: current.text }); else show(d.do);
  });
  on('tabs', (d) => { const s = shown ? held : current;
    if (s && d.active !== s.tab) { current = null; hide(); } });

  on('overlay.pick', async (p) => {
    // Späte Meldungen einer schon ersetzten Leiste zählen nicht.
    if (p?.from !== 'selection' || !shown || p.nr !== shown) return;
    const s = held;
    if (p.do === 'gone') { shown = ''; preview = false; return stop(); }
    if (p.do === 'close') return hide();
    if (p.do === 'stop') return stop();
    if (p.do === 'off') {
      hide();
      return void call('settings.set', { key: 'ai', value: { ...ctx.settings.ai, selection_bar: false } });
    }
    if (p.do === 'ask') { hide(); return column.ask({ tab: s.tab, text: s.text }); }
    if (p.do === 'run' && PROMPTS.de[p.name]) {
      stop();
      preview = true;
      const chat = `s${Date.now().toString(36)}${n++}`;
      run = { chat, id: p.id };
      // Nur der markierte Text, keine Seite.
      call('ai.send', { chat, text: PROMPTS[language()][p.name], tabs: [], act: false, selection: s.text })
        .catch((e) => { if (run?.chat === chat) { run = null; post({ id: p.id, type: 'done', error: { kind: 'other', message: e.message } }); } });
    }
    if (p.do === 'replace' && s.editable) {
      try { await call('ai.write', { tab: s.tab, text: String(p.text ?? '') }); if (shown === p.nr) hide(); } catch { post({ id: p.id, type: 'lost' }); }
    }
  });
  on('overlay.closed', (d) => { if (shown && d?.nr === shown) { shown = ''; preview = false; stop(); } });
  on('ai.text', (d) => { if (run && d.chat === run.chat) post({ id: run.id, type: 'text', text: d.text }); });
  on('ai.done', (d) => {
    if (!run || d.chat !== run.chat) return;
    const { id, chat } = run;
    run = null;
    post({ id, type: 'done', error: d.error });
    call('ai.reset', { chat }).catch(() => {});
  });
  // In dieser kleinen Anfrage darf nie gehandelt werden.
  on('ai.ask', (d) => { if (run && d.chat === run.chat) call('ai.answer', { request: d.request, decision: 'deny' }).catch(() => {}); });
}
