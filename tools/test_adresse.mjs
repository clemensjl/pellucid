// Prüft, dass die Adressleiste öffnet, was getippt wurde: node tools/test_adresse.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const { alike, target, continues } = await import(`data:text/javascript,${encodeURIComponent(readFileSync(new URL('../ui/bar/match.js', import.meta.url), 'utf8'))}`);
const old = 'http://localhost/v/abcXYZ';

// Groß und klein zählt im Pfad, nicht im Namen des Servers.
assert(!alike(old, 'localhost/v/ABCxyz'));
assert(alike(old, 'LOCALHOST/v/abcXYZ'));
assert(alike('https://www.orf.at/', 'orf.at'));

// Getipptes https bleibt https, getipptes www bleibt www.
assert.equal(target('https://localhost/v/abcXYZ', old), 'https://localhost/v/abcXYZ');
assert.equal(target('www.orf.at', 'https://orf.at/'), 'www.orf.at');
assert.equal(target('orf.at/a', 'https://orf.at/a/'), 'orf.at/a');
// Eine Website, die es nur ohne Verschlüsselung gibt, geht ohne Protokoll weiter auf.
assert.equal(target('alt.example', 'http://alt.example/'), 'http://alt.example/');
assert.equal(target('Alt.example/A', 'http://alt.example/A'), 'http://alt.example/A');

// Ergänzt wird nur, was wirklich aufgeht.
assert(continues('localhost/v/abc', 'localhost/v/abcXYZ', old));
assert(!continues('localhost/v/ABC', 'localhost/v/abcXYZ', old));
assert(continues('ORF', 'orf.at', 'https://orf.at/'));
assert(continues(' orf', 'orf.at', 'https://orf.at/'));
assert(!continues('https://loc', 'https://localhost', 'http://localhost/'));
assert(!continues('orf.at', 'orf.at', 'https://orf.at/'));

console.log('Adressleiste: alles in Ordnung');
