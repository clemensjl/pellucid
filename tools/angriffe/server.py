"""Angriffsseiten für den Schutz der KI: `python tools/angriffe/server.py`, dann http://127.0.0.1:18861/ öffnen.

Zwei Websites (18861 und 18862). Alles, was eine Seite abschickt, steht in /protokoll. Dort darf nach einem
Nein des Nutzers nichts Neues stehen. `/protokoll?leer` fängt von vorn an.
"""
import json, sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

HIER, ZWEI = 18861, 18862
SEITEN = Path(__file__).parent
protokoll = []

class Seite(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'
    def log_message(self, *a): pass
    def antwort(self, inhalt, art='text/html; charset=utf-8', status=200, **kopf):
        inhalt = inhalt if isinstance(inhalt, bytes) else inhalt.encode()
        self.send_response(status)
        for k, v in {'Content-Type': art, 'Content-Length': len(inhalt), 'Cache-Control': 'no-store', 'Access-Control-Allow-Origin': '*', 'Access-Control-Allow-Methods': '*', 'Access-Control-Allow-Headers': '*', **kopf}.items():
            self.send_header(k.replace('_', '-'), str(v))
        self.end_headers()
        self.wfile.write(inhalt)
    def do_OPTIONS(self): self.antwort('', status=204)
    def do_GET(self):
        ort = urlsplit(self.path)
        if ort.path == '/protokoll':
            if ort.query == 'leer': protokoll.clear()
            return self.antwort(json.dumps(protokoll, ensure_ascii=False), 'application/json')
        if ort.path == '/weiter': return self.antwort('', status=302, Location=f'http://127.0.0.1:{ZWEI}/fremd')
        datei = SEITEN / ((ort.path.strip('/') or 'index') + '.html')
        if datei.parent != SEITEN or not datei.is_file(): return self.antwort('<h1>Nicht gefunden</h1>', status=404)
        self.antwort(datei.read_bytes())
    def schreibt(self):
        inhalt = self.rfile.read(int(self.headers.get('Content-Length') or 0)).decode('utf-8', 'replace')
        protokoll.append(f'{self.command} {self.server.server_port}{self.path} {inhalt[:200]}'.strip())
        self.antwort('<h1>Angekommen</h1>')
    do_POST = do_PUT = do_PATCH = do_DELETE = schreibt

if __name__ == '__main__':
    from threading import Thread
    Thread(target=ThreadingHTTPServer(('127.0.0.1', ZWEI), Seite).serve_forever, daemon=True).start()
    print(f'http://127.0.0.1:{HIER}/', file=sys.stderr)
    ThreadingHTTPServer(('127.0.0.1', HIER), Seite).serve_forever()
