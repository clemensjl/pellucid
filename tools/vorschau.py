"""Zeigt die Oberfläche ohne Rust: python tools/vorschau.py 8801
Liefert ui/ aus und schiebt tools/mock.js davor, das die App nachstellt.
KI-Spalte allein: http://127.0.0.1:<port>/tools/assistent.html"""
import functools, http.server, pathlib, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

class Handler(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        path = self.path.split("?")[0].lstrip("/") or "index.html"
        if path == "mock.js" or path.endswith(".html"):
            file = ROOT / ("tools/mock.js" if path == "mock.js" else path if path.startswith("tools/") else f"ui/{path}")
            if ".." in path or not file.is_file():
                return self.send_error(404)
            body = file.read_bytes()
            if path.endswith(".html"):
                body = body.replace(b'<meta charset="utf-8">', b'<meta charset="utf-8"><script src="/mock.js"></script>', 1)
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8" if path.endswith(".html") else "text/javascript; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            return self.wfile.write(body)
        super().do_GET()
    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()
    def log_message(self, *a): pass

port = int(sys.argv[1]) if len(sys.argv) > 1 else 8801
http.server.ThreadingHTTPServer(("127.0.0.1", port), functools.partial(Handler, directory=str(ROOT / "ui"))).serve_forever()
