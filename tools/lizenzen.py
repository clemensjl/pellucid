"""Schreibt ui/licenses.txt: die Lizenztexte von allem, was in der exe steckt.

Aufruf im Projektordner: python tools/lizenzen.py
Neu ausführen, wenn sich Cargo.lock ändert. Mit --pruefen nur vergleichen (Rückgabe 1, wenn veraltet).
"""
import json, os, re, subprocess, sys
from collections import defaultdict

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, 'ui', 'licenses.txt')
OWN = os.path.join(ROOT, 'assets', 'licenses')
# Crates ohne eigene Lizenzdatei: Text aus dem Quellprojekt.
EXTRA = {'webview2-com': 'webview2-com.txt', 'webview2-com-macros': 'webview2-com.txt',
         'webview2-com-sys': 'webview2-com.txt', 'seahash': 'seahash.txt', 'flatbuffers': 'APACHE'}


def read(path):
    with open(path, encoding='utf-8', errors='replace') as f:
        return '\n'.join(line.rstrip() for line in f.read().replace('\f', '').splitlines()).strip()


def shipped():
    """Nur was wirklich in der exe landet: normale Abhängigkeiten, keine Bau- und Testwerkzeuge."""
    raw = subprocess.run(['cargo', 'metadata', '--format-version', '1', '--locked', '--filter-platform',
                          'x86_64-pc-windows-msvc'], cwd=ROOT, check=True, capture_output=True).stdout
    data = json.loads(raw)
    packages = {p['id']: p for p in data['packages']}
    nodes = {n['id']: n for n in data['resolve']['nodes']}
    todo = [p['id'] for p in data['packages'] if p['name'] == 'pellucid' and not p['source']]
    seen = set()
    while todo:
        one = todo.pop()
        if one in seen:
            continue
        seen.add(one)
        todo += [d['pkg'] for d in nodes[one]['deps'] if any(k['kind'] is None for k in d['dep_kinds'])]
    return sorted((packages[i] for i in seen if packages[i]['source']), key=lambda p: (p['name'], p['version']))


def main():
    crates = shipped()
    texts, missing = defaultdict(list), []
    apache = None
    for p in crates:
        folder = os.path.dirname(p['manifest_path'])
        files = sorted(f for f in os.listdir(folder)
                       if re.match(r'(licen[cs]e|copying|notice|unlicense)', f, re.I) and os.path.isfile(os.path.join(folder, f)))
        label = f"{p['name']} {p['version']} ({p['license']})"
        for f in files:
            text = read(os.path.join(folder, f))
            if 'Apache License' in text[:200] and 'APPENDIX' in text:
                # Der Text ist überall gleich, nur der Platzhalter am Ende weicht ab. Einmal reicht.
                apache = apache or text
                text = apache
            if label not in texts[text]:
                texts[text].append(label)
        if not files:
            source = EXTRA.get(p['name'])
            if source == 'APACHE':
                texts['APACHE'].append(label)
            elif source:
                texts[read(os.path.join(OWN, source))].append(label)
            else:
                missing.append(label)
    if missing:
        sys.exit('Ohne Lizenztext, bitte in EXTRA ergänzen: ' + ', '.join(missing))
    if 'APACHE' in texts:
        texts[apache] += texts.pop('APACHE')
    lists = os.path.join(ROOT, 'assets', 'lists')
    parts = [
        ('Pellucid', read(os.path.join(ROOT, 'LICENSE'))),
        ('Inhalte von Dritten und Quelltext / Third-party content and source code', read(os.path.join(lists, 'NOTICE'))),
        ('GNU General Public License 3.0 (pellucid.exe, uBlock Origin, EasyList)', read(os.path.join(lists, 'LICENSE-GPL-3.0.txt'))),
        ('Microsoft WebView2 Loader', read(os.path.join(OWN, 'webview2-loader.txt'))),
        ('Mozilla Readability 0.6.0', read(os.path.join(OWN, 'readability.txt'))),
    ]
    pdfium = os.path.join(OWN, 'pdfium')
    parts += [(f'PDFium: {os.path.splitext(f)[0]}', read(os.path.join(pdfium, f))) for f in sorted(os.listdir(pdfium))]
    parts += sorted((('\n'.join(sorted(names)), text) for text, names in texts.items()), key=lambda x: x[0])
    line = '=' * 78
    out = '\n\n'.join(f'{line}\n{head}\n{line}\n\n{text}' for head, text in parts) + '\n'
    if '--pruefen' in sys.argv:
        if not os.path.exists(OUT) or read(OUT) != out.strip():
            sys.exit('ui/licenses.txt ist veraltet: python tools/lizenzen.py')
        return
    with open(OUT, 'w', encoding='utf-8', newline='\n') as f:
        f.write(out)
    print(f'{len(crates)} Crates, {len(parts)} Texte, {len(out) // 1024} KB')


main()
