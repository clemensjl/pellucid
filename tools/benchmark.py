"""Measure Pellucid startup and process-tree memory with isolated, local pages on Windows."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import sqlite3
import statistics
import subprocess
import tempfile
import threading
import time
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def measure(exe, count, settle, auto):
    import psutil
    import pywintypes
    import win32gui
    import win32process
    import win32service

    name = "PellucidBenchmark" + uuid.uuid4().hex
    desktop = win32service.CreateDesktop(name, 0, 0x1ff, None)
    startup = subprocess.STARTUPINFO()
    startup.lpDesktop = name
    home = Path(tempfile.mkdtemp(prefix="pellucid-benchmark-"))
    seen = [threading.Event() for _ in range(count)]
    token = uuid.uuid4().hex

    class Page(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            prefix, _, index = self.path.rpartition("/")
            if not index.isdecimal() or len(index) > 4 or int(index) >= count:
                return self.send_error(404)
            if prefix == "/" + token + "/ready":
                self.send_response(204)
                self.end_headers()
                seen[int(index)].set()
                return
            if prefix != "/" + token:
                return self.send_error(404)
            body = (f"<!doctype html><title>Page {index}</title><h1>Page {index}</h1>"
                    + "<p>Open source browsers on Windows</p>" * 200
                    + f"<script>addEventListener('load',()=>fetch('/{token}/ready/{index}'))</script>").encode()
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    server = ThreadingHTTPServer(("127.0.0.1", 0), Page)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    child = None
    try:
        db = sqlite3.connect(home / "state.db")
        try:
            db.execute("CREATE TABLE kv(key TEXT PRIMARY KEY, value TEXT NOT NULL)")
            settings = {"setup_done": True, "auto_update": False, "turbo": False, "shield": False,
                        "preload": False, "sleep_minutes": 30 if auto else 0}
            db.execute("INSERT INTO kv VALUES('settings', ?)", (json.dumps(settings),))
            db.commit()
        finally:
            db.close()
        for index, ready in enumerate(seen):
            url = f"http://127.0.0.1:{server.server_port}/{token}/{index}"
            proc = subprocess.Popen([exe, "--data-dir", str(home), "--timing", url], startupinfo=startup)
            if child is None:
                child = proc
            else:
                try:
                    code = proc.wait(8)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(5)
                    raise
                if code:
                    raise RuntimeError(f"Tab handover exited with code {code}")
            if not ready.wait(20):
                raise RuntimeError(f"Tab {index + 1} did not load in time")
        time.sleep(settle)
        root = psutil.Process(child.pid)
        samples = []
        for _ in range(5):
            processes = [root] + root.children(recursive=True)
            sizes = []
            for p in processes:
                try:
                    sizes.append(p.memory_info().private)
                except psutil.NoSuchProcess:
                    pass
            samples.append(sum(sizes))
            time.sleep(0.25)
        log = (home / "start.log").read_text(encoding="utf-8").splitlines()
        first = next((int(line.split()[0]) for line in log if "Erstes Bild" in line), None)
        return {"pages": count, "first_frame_ms": first, "private_commit_bytes": statistics.median(samples),
                "samples_bytes": samples}
    finally:
        server.shutdown()
        server.server_close()
        if child is not None and child.poll() is None:
            try:
                hwnd = int((home / "lock").read_text(encoding="ascii"))
                if win32process.GetWindowThreadProcessId(hwnd)[1] == child.pid:
                    win32gui.PostMessage(hwnd, 16, 0, 0)
                    child.wait(6)
            except (OSError, ValueError, subprocess.TimeoutExpired, pywintypes.error):
                pass
            finally:
                if child.poll() is None:
                    child.kill()
                    child.wait(5)
        desktop.CloseDesktop()
        for attempt in range(20):
            try:
                shutil.rmtree(home)
                break
            except OSError:
                if attempt == 19:
                    raise
                time.sleep(0.25)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--counts", type=int, nargs="+", default=[1, 5, 10, 20, 50])
    parser.add_argument("--rounds", type=int, default=1)
    parser.add_argument("--settle", type=int, default=3, help="Seconds after last page loads")
    parser.add_argument("--auto", action="store_true", help="Enable automatic sleep")
    args = parser.parse_args()
    if os.name != "nt" or not args.exe.is_file():
        parser.error("Pass the path to a built Pellucid executable on Windows.")
    if not (1 <= args.rounds <= 20 and 0 <= args.settle <= 600 and all(1 <= n <= 100 for n in args.counts)):
        parser.error("Use 1–20 rounds, 0–600 seconds and 1–100 pages.")
    exe = args.exe.resolve()
    sha = hashlib.sha256(exe.read_bytes()).hexdigest()
    for run in range(1, args.rounds + 1):
        for count in args.counts:
            result = measure(str(exe), count, args.settle, args.auto)
            print(json.dumps({"sha256": sha, "windows": platform.version(), "round": run,
                              "auto": args.auto, "settle": args.settle, **result}), flush=True)


if __name__ == "__main__":
    main()
