"""Opt-in Windows practice run. Use a disposable profile on an invisible desktop."""
import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import sqlite3
import statistics
import subprocess
import tempfile
import time
from urllib.request import build_opener, ProxyHandler
import uuid

import psutil
import websocket
import win32service

SITES = [
    "www.wikipedia.org/", "www.python.org/", "developer.mozilla.org/en-US/",
    "www.w3.org/", "www.nasa.gov/", "www.kernel.org/", "www.gnu.org/",
    "www.debian.org/", "www.sqlite.org/index.html", "pypi.org/",
    "www.mozilla.org/en-US/", "docs.github.com/en", "www.iana.org/",
    "www.rfc-editor.org/", "www.libreoffice.org/", "www.blender.org/",
    "www.postgresql.org/", "www.7-zip.org/", "www.videolan.org/", "rust-lang.org/",
]


def until(fn, timeout=12):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            value = fn()
            if value:
                return value
        except (OSError, ValueError):
            pass
        time.sleep(0.25)
    raise TimeoutError("Timed out waiting for " + fn.__name__)


def evaluate(target, expression):
    ws = websocket.create_connection(target["webSocketDebuggerUrl"], timeout=8, suppress_origin=True)
    try:
        ws.send(json.dumps(dict(id=1, method="Runtime.evaluate",
                                params=dict(expression=expression, returnByValue=True, awaitPromise=True))))
        result = json.loads(ws.recv())["result"]
        if "exceptionDetails" in result:
            error = result["exceptionDetails"]
            raise RuntimeError(error.get("exception", {}).get("description", error["text"]))
        return result["result"].get("value")
    finally:
        ws.close()


class Browser:
    def __init__(self, process, port):
        self.root = psutil.Process(process.pid)
        self.port = port
        self.local = build_opener(ProxyHandler({}))
        self.ui = until(lambda: next((t for t in self.targets()
                                     if t["url"] == "https://0.0.0.1/index.html"), None))
        until(lambda: self.tabs())

    def targets(self):
        with self.local.open(f"http://127.0.0.1:{self.port}/json/list", timeout=3) as data:
            return json.load(data)

    def call(self, cmd, **args):
        return evaluate(self.ui, "import('/ipc.js').then(m=>m.call(%s,%s))" %
                        (json.dumps(cmd), json.dumps(args)))

    def tabs(self):
        return evaluate(self.ui, "import('/bar/state.js').then(m=>m.state.tabs.map("
                        "({id,url,error,loading,asleep,audible})=>({id,url,error:!!error,loading,asleep,audible})))")

    def memory(self):
        samples = []
        for _ in range(5):
            total = 0
            for proc in [self.root] + self.root.children(recursive=True):
                try:
                    total += proc.memory_info().private
                except psutil.NoSuchProcess:
                    pass
            samples.append(total)
            time.sleep(0.25)
        return int(statistics.median(samples))


@contextmanager
def isolated(exe, scratch, checks):
    name = "PellucidPractice" + uuid.uuid4().hex
    desktop = win32service.CreateDesktop(name, 0, 0x1ff, None)
    startup = subprocess.STARTUPINFO()
    startup.lpDesktop = name
    home = Path(tempfile.mkdtemp(prefix="practice-", dir=scratch)).resolve()
    child = None
    browser = None
    try:
        downloads = home / "downloads"
        downloads.mkdir()
        settings = {"setup_done": True, "auto_update": False, "turbo": False, "shield": True,
                    "download_dir": str(downloads), "download_ask": False,
                    "sleep_minutes": 30 if checks else 0}
        db = sqlite3.connect(home / "state.db")
        try:
            db.execute("CREATE TABLE kv(key TEXT PRIMARY KEY, value TEXT NOT NULL)")
            db.execute("INSERT INTO kv VALUES('settings', ?)", (json.dumps(settings),))
            db.commit()
        finally:
            db.close()
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        env = os.environ.copy()
        env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={port}" + (
            "" if checks else " --mute-audio")
        child = subprocess.Popen([exe, "--data-dir", str(home)], startupinfo=startup, env=env,
                                 creationflags=subprocess.BELOW_NORMAL_PRIORITY_CLASS)
        browser = Browser(child, port)
        yield browser, downloads
    finally:
        if child is not None and child.poll() is None:
            family = psutil.Process(child.pid).children(recursive=True)
            try:
                if browser:
                    browser.call("app.quit")
            except Exception:
                pass
            try:
                child.wait(6)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait(5)
            psutil.wait_procs(family, timeout=8)
        desktop.CloseDesktop()
        for attempt in range(60):
            try:
                shutil.rmtree(home)
                break
            except OSError:
                if attempt == 59:
                    raise
                time.sleep(0.25)


def practice(browser):
    ids = {}
    for site in SITES:
        tab = browser.call("tab.new", url="https://" + site)
        ids[tab] = site
        time.sleep(0.6)
        if len(ids) not in (5, 10, 20):
            continue
        time.sleep(10)
        before = browser.memory()
        tabs = {t["id"]: t for t in browser.tabs()}
        targets = {t["url"]: t for t in browser.targets() if t["type"] == "page"}
        statuses = {}
        for id_, original in ids.items():
            state = tabs.get(id_, {})
            page = targets.get(state.get("url"))
            status = "missing"
            if state.get("error"):
                status = "navigation error"
            elif state.get("loading"):
                status = "still loading"
            elif page:
                try:
                    status = evaluate(page, """(() => {
                      const response = performance.getEntriesByType('navigation')[0]?.responseStatus;
                      if (!response || response < 200 || response >= 400) return 'HTTP ' + response;
                      if (document.readyState !== 'complete') return 'incomplete';
                      if (!document.body?.innerText.trim()) return 'empty';
                      return 'ok';
                    })()""")
                except Exception:
                    status = "unverified"
            statuses[original] = status
        print(json.dumps({"attempted": len(ids), "loaded": list(statuses.values()).count("ok"),
                          "private_commit_bytes": before, "results": statuses}), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--scratch", type=Path, default=None)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--public-sites", action="store_true", help="Load the 20 public URLs in SITES")
    mode.add_argument("--checks", action="store_true", help="Run local behavior checks")
    args = parser.parse_args()
    if any((p.info["name"] or "").lower().startswith(("fortniteclient", "javaw", "rdr2"))
           for p in psutil.process_iter(["name"])):
        raise SystemExit("Deferred while a game is running.")
    print("sha256", hashlib.sha256(args.exe.read_bytes()).hexdigest(), flush=True)
    with isolated(str(args.exe.resolve()), args.scratch, args.checks) as (browser, downloads):
        if args.public_sites:
            practice(browser)
        else:
            from practice_checks import check
            check(browser, downloads, evaluate, until)


if __name__ == "__main__":
    main()
