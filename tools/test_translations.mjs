// Prüft die Textblöcke direkt, ohne die UI oder Code aus der geprüften Datei zu starten.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ui = fileURLToPath(new URL('../ui/', import.meta.url));
const keys = new Set(), uses = [], issues = [];
const tokens = (s) => [...new Set(s.match(/\{\w+\}/g))].sort().join(' ');
let blocks = 0;

function dictionary(file, source, start) {
  const entries = new Map();
  const item = /\s*(?:\/\/[^\n]*\n\s*)*(?:\}|(['"]?)([\w.-]+)\1\s*:\s*('(?:\\.|[^'\\])*'|"(?:\\.|[^"\\])*")\s*,?)/y;
  item.lastIndex = start;
  while (true) {
    const at = item.lastIndex, match = item.exec(source);
    if (!match) throw Error(file + ': unsupported translation syntax near ' + source.slice(at, at + 60));
    const [, , key, quoted] = match;
    if (!key) return [entries, item.lastIndex];
    if (entries.has(key)) issues.push(file + ': duplicate key ' + key);
    const text = quoted.slice(1, -1);
    if (!text.trim()) issues.push(file + ': empty translation ' + key);
    entries.set(key, text);
  }
}

for (const file of readdirSync(ui, { recursive: true }).filter((f) => f.endsWith('.js'))) {
  const source = readFileSync(join(ui, file), 'utf8');
  for (const match of source.matchAll(/^\s*add\s*\(\s*\{/gm)) {
    const [de, end] = dictionary(file, source, match.index + match[0].length);
    const next = /^\s*,\s*\{/.exec(source.slice(end));
    if (!next) throw Error(file + ': missing English dictionary');
    const [en] = dictionary(file, source, end + next[0].length);
    blocks++;
    for (const key of new Set([...de.keys(), ...en.keys()])) {
      keys.add(key);
      if (!de.has(key) || !en.has(key)) issues.push(file + ': missing ' + (de.has(key) ? 'en' : 'de') + ' ' + key);
      else if (tokens(de.get(key)) !== tokens(en.get(key))) issues.push(file + ': different placeholders ' + key);
    }
  }
  const code = source.replace(/^\s*(?:\/\/[^\n]*|\/\*[\s\S]*?\*\/)/gm, '');
  for (const [, key] of code.matchAll(/\bt\(\s*['"]([\w.-]+)['"]\s*[,)]/g)) uses.push([file, key]);
}
for (const [file, key] of uses) if (!keys.has(key)) issues.push(file + ': unknown key ' + key);
if (!blocks || !keys.size || issues.length) throw Error(issues.join('\n') || 'No translations found');
console.log(blocks + ' bilingual dictionaries, ' + keys.size + ' keys, ' + uses.length + ' literal references checked.');
