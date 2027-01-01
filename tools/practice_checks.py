"""Local-only fixtures for practice.py --checks."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import threading
import time
import uuid
import websocket


def check(browser, downloads, evaluate, until):
    actual = Path(browser.call("download.dir"))
    if actual.resolve() != downloads.resolve():
        raise RuntimeError("The test download folder was not applied.")
    token = uuid.uuid4().hex
    received = threading.Event()
    release = threading.Event()
    body = b"Local test page.\n" * 32768
    requests = {}

    class Local(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            if not self.path.startswith("/" + token + "/"):
                return self.send_error(404)
            name = self.path.rsplit("/", 1)[1]
            requests[name] = requests.get(name, 0) + 1
            self.send_response(200)
            self.send_header("Cache-Control", "no-store")
            if name == "file":
                self.send_header("Content-Disposition", 'attachment; filename="local-test.txt"')
                self.send_header("Content-Type", "text/plain")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body[:16384])
                received.set()
                release.wait(50)
                self.wfile.write(body[16384:])
                return
            self.send_header("Content-Type", "text/html")
            self.end_headers()
            extra = {"draft": '<textarea id="editor"></textarea>', "download": '<a href="file" download>Save</a>'}
            self.wfile.write(("<title>Practice</title><p>Local page</p>" + extra.get(name, "")).encode())

    server = ThreadingHTTPServer(("127.0.0.1", 0), Local)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{server.server_port}/{token}/"

    def page(name):
        return next((t for t in browser.targets() if t["url"] == base + name), None)

    def open_page(name):
        tab = browser.call("tab.new", url=base + name)
        target = until(lambda: page(name))
        until(lambda: evaluate(target, "document.readyState === 'complete' && document.title === 'Practice'"))
        return tab

    def state(tab):
        return next(t for t in browser.tabs() if t["id"] == tab)

    try:
        draft = open_page("draft")
        target = page("draft")
        evaluate(target, "document.querySelector('textarea').focus()")
        ws = websocket.create_connection(target["webSocketDebuggerUrl"], timeout=8, suppress_origin=True)
        try:
            ws.send(json.dumps(dict(id=2, method="Input.insertText", params=dict(text="Retain this draft"))))
            if "result" not in json.loads(ws.recv()):
                raise RuntimeError("Could not enter draft")
        finally:
            ws.close()
        audio = open_page("audio")
        # Mute only the local test tab. Chromium's global --mute-audio suppresses detection.
        browser.call("tab.mute", id=audio, on=True)
        if not evaluate(browser.ui, "import('/bar/state.js').then(m=>m.state.tabs.some("
                        "t=>t.id===%s && t.muted))" % audio):
            raise RuntimeError("Audio test tab could not be muted")
        evaluate(page("audio"), """(async () => {
          window.ctx = new AudioContext();
          const source = ctx.createOscillator(), gain = ctx.createGain();
          gain.gain.value = 0.06;
          source.connect(gain); gain.connect(ctx.destination); source.start();
          await ctx.resume();
        })()""")
        time.sleep(2)
        print("audio context", evaluate(page("audio"), "ctx.state"),
              "foreground audio tracked", state(audio)["audible"], flush=True)
        down = open_page("download")
        evaluate(page("download"), "document.querySelector('a').click()")
        if not received.wait(8):
            raise RuntimeError("Local download did not start")
        until(lambda: evaluate(browser.ui, "!!document.querySelector('#downloads .ring')"))
        reading = open_page("reading")
        open_page("active")
        time.sleep(2)
        print("active download", [d["state"] for d in browser.call("download.list")],
              "audio tracked", state(audio)["audible"], flush=True)
        browser.call("settings.set", key="sleep_exceptions", value=[f"127.0.0.1:{server.server_port}"])
        if browser.call("performance.sleep", id=reading):
            raise RuntimeError("The site exception did not protect the reading tab")
        browser.call("settings.set", key="sleep_exceptions", value=[])
        for name, tab in [("audio", audio), ("download", down), ("draft", draft), ("reading", reading)]:
            answer = browser.call("performance.sleep", id=tab)
            print(name, "suspended", answer, "asleep", state(tab)["asleep"], flush=True)
            if answer != (name in ("draft", "reading")):
                raise RuntimeError("Unexpected suspension result for " + name)
        release.set()
        until(lambda: (downloads / "local-test.txt").exists()
              and (downloads / "local-test.txt").read_bytes() == body, timeout=16)
        print("download verified", len(body), flush=True)
        until(lambda: evaluate(browser.ui, "document.querySelector('#downloads').dataset.notice === 'done'"), timeout=3)
        print("Download progress and completion indicator verified", flush=True)
        browser.call("tab.select", id=draft)
        until(lambda: not state(draft)["asleep"])
        if evaluate(page("draft"), "document.querySelector('textarea').value") != "Retain this draft" or requests["draft"] != 1:
            raise RuntimeError("Draft was lost or reloaded")
        print("Draft retained without reload", flush=True)
        browser.call("tab.select", id=reading)
        until(lambda: not state(reading)["asleep"])
        print("reading resumed", evaluate(page("reading"), "document.readyState"), flush=True)
    finally:
        release.set()
        server.shutdown()
        server.server_close()
