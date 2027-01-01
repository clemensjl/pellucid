"""Exercise the previous debug build's updater against signed release files over loopback."""
import argparse
import contextlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import tempfile
import threading
import time
import uuid
import winreg
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import psutil
import win32service
from native_accessibility import View, wait


KEY = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PellucidTest"


def entry():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY) as key:
            return winreg.QueryValueEx(key, "InstallLocation")[0]
    except FileNotFoundError:
        return None


def check(old, release, root):
    public_key = (Path(__file__).resolve().parents[1] / "assets/update-key.pub").read_text().strip()
    manifest = (release / "update.json").read_bytes()
    version = json.loads(json.loads(manifest)["signed"])["version"]
    binary = (release / "pellucid.exe").read_bytes()
    files = {"/latest/download/update.json": manifest, "/download/v" + version + "/pellucid.exe": binary}
    requests = []

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path not in files:
                return self.send_error(404)
            requests.append(self.path)
            self.send_response(200)
            self.send_header("Content-Length", str(len(files[self.path])))
            self.end_headers()
            self.wfile.write(files[self.path])

    program = root / "program"
    profile = root / "profile"
    program.mkdir()
    profile.mkdir()
    exe = program / "pellucid.exe"
    shutil.copyfile(old, exe)
    with contextlib.closing(sqlite3.connect(profile / "state.db")) as db:
        db.execute("CREATE TABLE kv(key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        db.execute("INSERT INTO kv VALUES('settings', ?)", (json.dumps(dict(
            setup_done=True, auto_update=True, language="en", shield=False, preload=False, restore=True)),))
        db.commit()
    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    (profile / "update-test.json").write_text(json.dumps(dict(
        base=f"http://127.0.0.1:{server.server_port}", key=public_key, program=str(program))), encoding="utf-8")
    desktop = "PellucidUpdate" + uuid.uuid4().hex
    handle = win32service.CreateDesktop(desktop, 0, 0x1ff, None)
    startup = subprocess.STARTUPINFO()
    startup.lpDesktop = desktop
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith(("WEBVIEW2_", "PELLUCID_"))}
    env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = "--remote-debugging-port=0 --mute-audio"
    child = None

    def port():
        for file in (profile / "web").glob("**/DevToolsActivePort"):
            try:
                return int(file.read_text().splitlines()[0])
            except (OSError, ValueError, IndexError):
                continue
        return None

    def successor():
        for proc in psutil.process_iter(["exe", "cmdline", "ppid"]):
            if proc.info["ppid"] == child.pid and proc.info["exe"] and Path(proc.info["exe"]) == exe:
                args = proc.info["cmdline"] or []
                if "--updated" in args and str(profile) in args:
                    return proc
        return None

    try:
        child = subprocess.Popen([exe, "--data-dir", profile, "pellucid:settings"], startupinfo=startup, env=env)
        old_port = wait(port, "old browser", 20)
        ui = View(old_port, "index.html")
        with contextlib.closing(ui.socket):
            wait(lambda: ui.js("document.readyState === 'complete' && !!document.querySelector('#menu')"), "old UI")
            def ready():
                state = ui.js("import('/ipc.js').then(m=>m.call('update.status'))")
                if state["error"]:
                    raise RuntimeError(state["error"])
                return state if state["phase"] == "ready" else None
            before = wait(ready, "signed update", 35)
            assert before["version"] == version and not before["portable"]
            assert set(requests) == set(files)
            print("Downloaded and verified", before["current"], "->", version, flush=True)
            ui.js("import('/ipc.js').then(m=>{m.call('update.install');return true})")
        new = wait(successor, "restart with isolated profile", 25)
        new_port = wait(lambda: (n if (n := port()) != old_port else None), "updated browser", 20)
        ui = View(new_port, "index.html")
        with contextlib.closing(ui.socket):
            wait(lambda: ui.js("document.readyState === 'complete' && !!document.querySelector('#menu')"), "new UI")
            after = ui.js("import('/ipc.js').then(m=>m.call('appinfo.diagnostics'))")
            assert after["version"] == version and not after["interrupted"]
            assert exe.read_bytes() == binary
            wait(lambda: ui.js("import('/bar/state.js').then(m=>m.state.tabs.some(t=>t.url==='pellucid:settings'))"), "restored tab")
            ui.js("import('/ipc.js').then(m=>{m.call('app.quit');return true})")
        new.wait(12)
        child.wait(10)
        print("Signed download, restart, version, settings tab and clean exit passed")
    finally:
        server.shutdown()
        server.server_close()
        if child and child.poll() is None:
            owned = successor()
            if owned:
                owned.terminate()
                owned.wait(6)
            if child.poll() is None:
                child.kill()
                child.wait(5)
        handle.CloseDesktop()
        if entry() == str(program):
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER, KEY)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--old-debug", type=Path, required=True)
    parser.add_argument("--release", type=Path, required=True)
    args = parser.parse_args()
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY):
            parser.error("A PellucidTest entry already exists. Refusing to modify it.")
    except FileNotFoundError:
        pass
    scratch = Path(tempfile.mkdtemp(prefix="pellucid-upgrade-"))
    try:
        check(args.old_debug.resolve(), args.release.resolve(), scratch)
    finally:
        for i in range(60):
            try:
                shutil.rmtree(scratch)
                break
            except OSError:
                if i == 59:
                    raise
                time.sleep(0.25)
