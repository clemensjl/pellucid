// Kurzbefehle und die Vorschläge im leeren Zustand.
import { plain, hostOf } from './dom.js';
import { language } from '../i18n.js';

const BUILT_IN = [['sum', true], ['points', true], ['easy', true], ['tr', true], ['compare', true]];

/** Eigene Befehle zuerst: Wer einen gleich nennt, meint seinen. */
export function commands(settings, t) {
  const own = (settings.ai?.commands ?? []).filter((c) => c?.name?.trim() && c?.prompt?.trim())
    .map((c) => ({ name: c.name.trim().replace(/^\//, ''), prompt: c.prompt, hint: t('as.own') }));
  return [...own, ...BUILT_IN.map(([id, page]) => ({ id, page, name: t(`as.cmd.${id}`), hint: t(`as.cmd.${id}_hint`), prompt: t(`as.cmd.${id}_p`) }))];
}

/** „/übersetzen ins Italienische“ → {command, rest}. Der längste passende Name gewinnt. */
export function parse(text, list) {
  if (!text.startsWith('/')) return null;
  const body = text.slice(1);
  const command = list.filter((c) => {
    const head = body.slice(0, c.name.length), next = body[c.name.length];
    return plain(head) === plain(c.name) && (next === undefined || /\s/.test(next));
  }).sort((a, b) => b.name.length - a.name.length)[0];
  return command ? { command, rest: body.slice(command.name.length).trim() } : null;
}

const WORDS = { de: /\b(der|die|das|und|für|mit|von|ist|im|auf|ein|eine|nicht|wie|zu)\b/gi, en: /\b(the|and|of|for|with|is|in|to|how|what|your|you|from|on)\b/gi };
const foreign = (title) => {
  const count = (l) => (title.match(WORDS[l]) ?? []).length;
  const mine = language();
  return count(mine === 'de' ? 'en' : 'de') > count(mine) && count(mine) === 0;
};

/** Höchstens drei, die zur Seite passen. */
export function suggestions(tab, web, settings, t) {
  const all = Object.fromEntries(commands({ ai: {} }, t).map((c) => [c.id, c]));
  const cmd = (id, label) => ({ label: label ?? all[id].name, command: all[id] });
  const own = (id) => ({ label: t(`as.sug.${id}`), text: t(`as.sug.${id}_p`) });
  const out = [];
  if (web.includes(tab)) {
    const host = hostOf(tab.url).replace(/^www\./, '');
    let path = '', query = '';
    try { ({ pathname: path, search: query } = new URL(tab.url)); } catch { /* ohne Pfad */ }
    if (/(^|\.)(github|gitlab|codeberg)\.\w+$/.test(host) && path.split('/').filter(Boolean).length === 2) out.push(own('code'), cmd('sum'));
    else if (/(^|\.)(youtube\.com|vimeo\.com|twitch\.tv)$/.test(host) && path.length > 1) out.push(own('video'), cmd('points'));
    else if (/^(mail|outlook)\./.test(host)) out.push(own('mail'), cmd('sum'));
    else if (/^(google|bing|duckduckgo|ecosia|startpage)\.|(^|\.)search\./.test(host) && /[?&](q|query)=/.test(query)) out.push(own('results'));
    else if (/\/(dp|p|product|produkt|products|produkte|itm|iad|angebot)\//.test(`${path}/`) || /(^|\.)(geizhals|willhaben|amazon|ebay|idealo)\./.test(host) && path.length > 1) out.push(own('buy'), cmd('sum'));
    else out.push(cmd('sum'), foreign(tab.title ?? '') ? cmd('tr', t('as.sug.tr')) : cmd('easy'));
  }
  if (web.length > 1) out.push(cmd('compare'));
  else if (out.length) out.push(cmd('points'));
  return out.filter((s, i) => out.findIndex((x) => x.label === s.label) === i).slice(0, 3);
}
