"""Windows smoke test of the actual WebView2 accessibility tree and keyboard workflow."""
import argparse
import contextlib
import json
import os
from pathlib import Path
import platform
import shutil
import sqlite3
import subprocess
import tempfile
import time
import urllib.request
import uuid

import pywintypes
import websocket
import win32gui
import win32process
import win32service


def wait(read, description, timeout=10):
    until = time.monotonic() + timeout
    while time.monotonic() < until:
        result = read()
        if result:
            return result
        time.sleep(0.1)
    raise RuntimeError("Timed out waiting for " + description)


@contextlib.contextmanager
def isolated(exe):
    name = "PellucidAX" + uuid.uuid4().hex
    startup = subprocess.STARTUPINFO()
    startup.lpDesktop = name
    # Keep the debugging endpoint and all test data local to this child.
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("WEBVIEW2_")}
    env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = (
        "--remote-debugging-port=0 --force-renderer-accessibility --mute-audio")
    desktop = win32service.CreateDesktop(name, 0, 0x1ff, None)
    profile = Path(tempfile.mkdtemp(prefix="pellucid-ax-"))
    child = None
    try:
        with contextlib.closing(sqlite3.connect(profile / "state.db")) as db:
            settings = dict(auto_update=False, shield=False, preload=False, search_suggest=False,
                            restore=False, setup_done=False, language="en", variant="lite")
            db.execute("CREATE TABLE kv(key TEXT PRIMARY KEY, value TEXT NOT NULL)")
            db.execute("INSERT INTO kv VALUES('settings', ?)", (json.dumps(settings),))
            db.commit()
        child = subprocess.Popen([exe, "--data-dir", profile, "pellucid:settings"],
                                 startupinfo=startup, env=env)
        yield child, profile, startup
    finally:
        if child and child.poll() is None:
            try:
                hwnd = int((profile / "lock").read_text(encoding="ascii"))
                if win32process.GetWindowThreadProcessId(hwnd)[1] == child.pid:
                    win32gui.PostMessage(hwnd, 16, 0, 0)
                    child.wait(6)
            except (OSError, ValueError, pywintypes.error, subprocess.TimeoutExpired):
                pass
            finally:
                if child.poll() is None:
                    child.kill()
                    child.wait(5)
        desktop.CloseDesktop()
        for i in range(80):
            try:
                shutil.rmtree(profile)
                break
            except OSError:
                if i == 79:
                    raise
                time.sleep(0.25)


class View:
    def __init__(self, port, page):
        http = urllib.request.build_opener(urllib.request.ProxyHandler({}))

        def find():
            try:
                with http.open(f"http://127.0.0.1:{port}/json/list", timeout=2) as response:
                    return next((t["id"] for t in json.load(response)
                                 if t["url"] == "https://0.0.0.1/" + page), None)
            except OSError:
                return None

        target = wait(find, page)
        self.socket = websocket.create_connection(
            f"ws://127.0.0.1:{port}/devtools/page/{target}", suppress_origin=True, timeout=5)
        self.seq = 0

    def call(self, method, **params):
        self.seq += 1
        self.socket.send(json.dumps(dict(id=self.seq, method=method, params=params)))
        while True:
            msg = json.loads(self.socket.recv())
            if msg.get("id") == self.seq:
                if "error" in msg:
                    raise RuntimeError(msg["error"])
                return msg["result"]

    def js(self, code):
        reply = self.call("Runtime.evaluate", expression=code, returnByValue=True, awaitPromise=True)
        if "exceptionDetails" in reply:
            raise RuntimeError(reply["exceptionDetails"]["text"])
        return reply["result"].get("value")

    def focus(self, selector):
        if not self.js(f"""(() => {{
           const el = document.querySelector({json.dumps(selector)});
           el?.focus(); return !!el && document.activeElement === el;
        }})()"""):
            raise RuntimeError("Could not focus " + selector)

    def key(self, key):
        vk = dict(Tab=9, Enter=13, Escape=27, Space=32, ArrowLeft=37, ArrowDown=40)[key]
        for kind in ("keyDown", "keyUp"):
            params = dict(type=kind, windowsVirtualKeyCode=vk, nativeVirtualKeyCode=vk,
                          code=key, key=" " if key == "Space" else key)
            if kind == "keyDown" and key in ("Enter", "Space"):
                params["text"] = "\r" if key == "Enter" else " "
            self.call("Input.dispatchKeyEvent", **params)

    def check_tree(self, expected):
        tree = self.call("Accessibility.getFullAXTree")["nodes"]
        nodes = {(n["role"]["value"], n.get("name", {}).get("value"))
                 for n in tree if not n["ignored"]}
        missing = expected - nodes
        if missing:
            raise RuntimeError(f"Missing accessibility nodes {missing}")
        return len(tree)


def windows_tree(child, profile, startup):
    # Query the native app by handle on its private desktop, never the active desktop.
    hwnd = int((profile / "lock").read_text(encoding="ascii"))
    if win32process.GetWindowThreadProcessId(hwnd)[1] != child.pid:
        raise RuntimeError("Unexpected test window owner")
    script = r"""
    $ErrorActionPreference = 'Stop'
    Add-Type -AssemblyName UIAutomationClient
    $root = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]__HWND__)
    $items = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $labels = foreach ($item in $items) { $item.Current.Name }
    @('Address and search bar', 'Interface size', 'Reduce motion', 'Turn off transparency') |
      Where-Object { $labels -contains $_ }
    """.replace("__HWND__", str(hwnd))
    with subprocess.Popen(["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", script],
                          startupinfo=startup, creationflags=subprocess.CREATE_NO_WINDOW,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as probe:
        try:
            stdout, stderr = probe.communicate(timeout=15)
        except subprocess.TimeoutExpired:
            probe.kill()
            probe.wait(5)
            raise
        if probe.returncode:
            raise RuntimeError(stderr)
    labels = stdout.strip().splitlines()
    if len(labels) != 4:
        raise RuntimeError(f"Windows UI Automation found {len(labels)} of 4 control names")
    return labels


def run(child, profile, startup):
    def port():
        if child.poll() is not None:
            raise RuntimeError(f"Pellucid exited at startup with status {child.returncode}")
        for file in (profile / "web").glob("**/DevToolsActivePort"):
            lines = file.read_text(encoding="ascii").splitlines()
            if lines and lines[0].isdecimal():
                return int(lines[0])

    endpoint = wait(port, "test WebView2 port", 20)
    ui = View(endpoint, "index.html")
    with contextlib.closing(ui.socket):
        wait(lambda: ui.js("!!document.querySelector('.pg-hello-ways')"), "first launch")
        info = ui.js("import('/ipc.js').then(m=>m.call('appinfo.diagnostics'))")
        print("Windows", platform.version(), "Pellucid", info["version"], "WebView2", info["webview"])
        ui.check_tree({("button", "Start browsing"), ("button", "Setup and import")})
        ui.focus(".pg-hello-ways .main")
        ui.key("Enter")
        zoom = '[data-id="ui_zoom"] select'
        wait(lambda: ui.js(f"document.querySelector('#setup').hidden && !!document.querySelector('{zoom}')"),
             "settings after quick start")
        ui.focus("#skip")
        ui.key("Enter")
        wait(lambda: ui.js("document.activeElement.matches('h1')"), "skip link focus")
        expected = {("combobox", "Address and search bar"), ("combobox", "Interface size"),
                    ("switch", "Reduce motion"), ("switch", "Turn off transparency"), ("tab", "Settings")}
        ui.focus(zoom)
        initial = ui.js("devicePixelRatio")
        clipped = []
        for index, percent in enumerate((100, 110, 125, 150, 175, 200)):
            if index:
                ui.key("ArrowDown")
            wait(lambda: ui.js(f"document.activeElement.value === '{percent}' && "
                               f"Math.abs(devicePixelRatio - {initial * percent / 100}) < .02"), f"zoom {percent}%")
            time.sleep(.5)  # Allow the WebView resize and container queries to settle.
            count = ui.check_tree(expected)
            size = ui.js("""(() => {
                const doc = document.querySelector('.pg-doc');
                const rect = document.activeElement.getBoundingClientRect(), area = doc.getBoundingClientRect();
                return {width:innerWidth, height:innerHeight, ratio:devicePixelRatio,
                        overflow:doc.scrollWidth - doc.clientWidth, top:rect.top,
                        visible:rect.top >= area.top - 1 && rect.bottom <= area.bottom + 1 &&
                                rect.left >= area.left - 1 && rect.right <= area.right + 1};
            })()""")
            print("UI zoom", percent, "AX nodes", count, size)
            if size["overflow"] > 1 or not size["visible"]:
                clipped.append(percent)
        ui.key("Tab")
        ui.key("Space")
        wait(lambda: ui.js("document.documentElement.hasAttribute('data-still')"), "motion switch")
        ui.key("Tab")
        ui.key("Space")
        wait(lambda: ui.js("document.documentElement.hasAttribute('data-opaque')"), "transparency switch")
        print("Windows UI Automation", windows_tree(child, profile, startup))
        ui.focus("#menu")
        ui.key("Enter")
        menu = View(endpoint, "overlay.html")
        with contextlib.closing(menu.socket):
            wait(lambda: menu.js("!!document.querySelector('[role=menuitem]')"), "menu")
            menu.check_tree({("menuitem", "Settings"), ("menuitem", "Help and diagnostics")})
            previous = menu.js("document.activeElement.textContent")
            menu.key("ArrowDown")
            wait(lambda: menu.js("document.activeElement.textContent") != previous, "next menu entry")
            menu.key("Escape")
            wait(lambda: ui.js("document.getElementById('menu').ariaExpanded !== 'true'"), "menu close")
        ui.focus("#new")
        ui.key("Enter")
        wait(lambda: ui.js("document.querySelectorAll('[role=tab]').length === 2"), "new tab")
        ui.focus('[role="tab"][aria-selected="true"]')
        ui.key("ArrowLeft")
        wait(lambda: ui.js("document.activeElement.ariaLabel === 'Settings'"), "previous tab focus")
        ui.key("Enter")
        wait(lambda: ui.js("document.querySelector('[role=tab][aria-selected=true]')?.ariaLabel === 'Settings'"),
             "previous tab selection")
        # The tab strip updates before the settings view has been restored.
        wait(lambda: ui.js("document.querySelector('[data-id=sidebar] input')?.getClientRects().length"),
             "visible sidebar switch after returning to settings")
        ui.focus('[data-id="sidebar"] input')
        ui.key("Space")
        wait(lambda: ui.js("document.querySelector('#sidebar').offsetWidth === 48"), "compact tab sidebar")
        ui.check_tree({("navigation", "Open tabs"), ("button", "Show tab titles")})
        ui.focus("#side-toggle")
        ui.key("Enter")
        wait(lambda: ui.js("document.querySelector('#main').getBoundingClientRect().left > 48"), "expanded sidebar")
        ui.focus("#side-tabs [aria-current=page]")
        ui.key("ArrowDown")
        ui.key("Enter")
        wait(lambda: ui.js("document.querySelector('#side-tabs button:last-child').ariaCurrent === 'page'"), "sidebar selection")
        ui.js("import('/ipc.js').then(m=>m.call('tab.new',{url:'pellucid:support'}))")
        wait(lambda: ui.js("document.body.innerText.includes('Check 10-bit decoding')"), "HDR diagnostics")
        ui.js("[...document.querySelectorAll('button')].find(b=>b.textContent==='Check 10-bit decoding').focus()")
        ui.key("Enter")
        wait(lambda: ui.js("document.body.innerText.includes('1080p30')"), "codec probe")
        print(ui.js("document.body.innerText.split('\\n').filter(s=>/Dynamic range|1080p30/.test(s))"))
        if clipped:
            raise RuntimeError(f"Zoomed settings overflow or clipped focus at {clipped}")
        print("Keyboard and native accessibility checks passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    args = parser.parse_args()
    if not args.exe.is_file():
        parser.error("Pass the path to the Pellucid build to test.")
    with isolated(args.exe.resolve()) as session:
        run(*session)
