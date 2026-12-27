// Holt den Startbestand für das Schild neu: node tools/filterlisten.mjs [uBlock-Version]
// Listen bleiben unverändert, nur gzip. Aus uBlock Origin kommen Scriptlets und Ersatzdateien
// (GPL-3.0) in das Format von Braves `adblock`. Vor jeder Veröffentlichung einmal laufen lassen.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { gzipSync } from 'node:zlib';

const out = fileURLToPath(new URL('../assets/lists/', import.meta.url));
const save = (name, data) => writeFileSync(join(out, name + '.gz'), gzipSync(data, { level: 9 }));
const get = async url => {
  const r = await fetch(url);
  if (!r.ok) throw new Error(`${url}: ${r.status}`);
  return Buffer.from(await r.arrayBuffer());
};

// Dieselben Adressen benutzt das Schild zur Laufzeit.
const source = readFileSync(new URL('../crates/shield/src/lists.rs', import.meta.url), 'utf8');
for (const [, id, url] of source.matchAll(/list!\("([\w-]+)", "(https:[^"]+)"/g)) {
  const text = await get(url);
  if (text.length < 20_000 || !/^! Title:/m.test(text.subarray(0, 1024).toString())) throw new Error(`${id} ist keine Filterliste`);
  save(id + '.txt', text);
  console.log(id, text.length);
}

const tag = process.argv[2] ?? (await (await fetch('https://api.github.com/repos/gorhill/uBlock/releases/latest')).json()).tag_name;
const tmp = mkdtempSync(join(tmpdir(), 'pellucid-listen-'));
try {
  writeFileSync(join(tmp, 'u.tgz'), await get(`https://github.com/gorhill/uBlock/archive/refs/tags/${tag}.tar.gz`));
  execFileSync('tar', ['xzf', 'u.tgz', '--strip-components=1'], { cwd: tmp });
  writeFileSync(join(tmp, 'package.json'), '{"type":"module"}');
  const load = path => import(pathToFileURL(join(tmp, path)));
  const mime = { js: 'application/javascript', html: 'text/html', css: 'text/css', txt: 'text/plain', json: 'application/json',
    xml: 'text/xml', gif: 'image/gif', png: 'image/png', mp3: 'audio/mp3', mp4: 'video/mp4' };
  const resources = [];
  for (const [name, { alias = [], params }] of (await load('src/js/redirect-resources.js')).default) {
    if (params) continue;
    resources.push({
      name, aliases: [alias].flat(), kind: { mime: mime[name.split('.').pop()] ?? 'text/plain' },
      content: readFileSync(join(tmp, 'src/web_accessible_resources', name)).toString('base64'),
    });
  }
  const taken = new Set(resources.flatMap(r => [r.name, ...r.aliases]));
  for (const s of (await load('src/js/resources/scriptlets.js')).builtinScriptlets) {
    const aliases = (s.aliases ?? []).filter(a => !taken.has(a));
    if (taken.has(s.name)) { console.log('doppelt:', s.name); continue }
    resources.push({
      name: s.name, aliases, kind: { mime: s.name.endsWith('.fn') ? 'fn/javascript' : 'application/javascript' },
      content: Buffer.from(s.fn.toString()).toString('base64'), dependencies: s.dependencies ?? [],
      // Nur die Listen von uBlock Origin dürfen `trusted-*` benutzen.
      ...(s.requiresTrust ? { permission: 1 } : {}),
    });
  }
  save('scriptlets.json', JSON.stringify(resources));
  writeFileSync(join(out, 'LICENSE-GPL-3.0.txt'), readFileSync(join(tmp, 'LICENSE.txt')));
  const notice = join(out, 'NOTICE');
  writeFileSync(notice, readFileSync(notice, 'utf8').replace(/version [\d.]+(?=:)/, `version ${tag}`).replace(/(gorhill\/uBlock\/tree\/)[^/\s]+/g, `$1${tag}`));
  console.log('uBlock Origin', tag, resources.length);
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
writeFileSync(join(out, 'stand.txt'), `${Date.now()} uBlock Origin ${tag}\n`);
