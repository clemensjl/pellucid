"""Silent NVDA 2026.3.3 smoke probe for a local Pellucid build on Windows."""
import argparse
import contextlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
import winreg

import psutil
import win32process

from native_accessibility import View, isolated, wait


CONFIG = """[general]
language = en
showWelcomeDialogAtStartup = False
playStartAndExitSounds = False
askToExit = False
saveConfigurationOnExit = False
[speech]
synth = silence
[braille]
display = noBraille
[update]
autoCheck = False
askedAllowUsageStats = True
allowUsageStats = False
[development]
enableScratchpadDir = True
"""

# This plugin lives only in the temporary NVDA profile. It reports matches for
# known test labels, never arbitrary speech, document contents or window titles.
PLUGIN = r'''
import os
from pathlib import Path
import globalPluginHandler
import speech
import speech.extensions
import synthDriverHandler
import wx

root = Path(os.environ["PELLUCID_TEST_DIR"])
window = int(os.environ["PELLUCID_TEST_HWND"])
labels = ["Start browsing", "Setup and import", "Interface size", "Reduce motion", "Turn off transparency"]

def record(message):
    with (root / "matched.txt").open("a", encoding="utf-8") as file:
        print(message, file=file)

class GlobalPlugin(globalPluginHandler.GlobalPlugin):
    def __init__(self):
        super().__init__()
        self.mode = "automatic"
        if synthDriverHandler.getSynth().name != "silence":
            record("not silent")
            return
        speech.extensions.pre_speech.register(self.capture)
        record("silent")
        wx.CallLater(100, self.poll)

    def capture(self, speechSequence, **kwargs):
        spoken = " ".join(item for item in speechSequence if isinstance(item, str))
        for label in labels:
            if label.lower() in spoken.lower():
                record(self.mode + " " + label)

    def poll(self):
        if (root / "finish").exists():
            import core
            speech.extensions.pre_speech.unregister(self.capture)
            core.triggerNVDAExit()
            return
        req = root / "request"
        if req.exists():
            idx = int(req.read_text())
            req.unlink()
            label = labels[idx]
            try:
                # Ask NVDA to announce an element retrieved from our isolated
                # webview. Keep these requests separate from focus announcements.
                import UIAHandler
                from NVDAObjects.UIA import UIA
                client = UIAHandler.handler.clientObject
                app = client.ElementFromHandle(window)
                cond = client.CreatePropertyCondition(30005, label)
                # The row heading and its control share a label. Ignore static text.
                matches = app.FindAllBuildCache(4, cond, UIAHandler.handler.baseCacheRequest)
                elements = [matches.GetElement(i) for i in range(matches.Length)]
                controls = [el for el in elements if el.CurrentIsKeyboardFocusable]
                if not controls:
                    record("absent " + label)
                else:
                    element = max(controls, key=lambda el: el.CurrentHasKeyboardFocus)
                    obj = UIA(UIAElement=element)
                    if element.CurrentHasKeyboardFocus:
                        record("uia-focused " + label)
                    self.mode = "query"
                    speech.speakObject(obj)
                    self.mode = "focus-report"
                    obj.reportFocus()
            except Exception as exc:
                record("error " + type(exc).__name__ + " " + label)
            finally:
                self.mode = "automatic"
                record("done " + label)
        wx.CallLater(100, self.poll)
'''


def available():
    if any((p.info["name"] or "").lower().startswith(("nvda", "narrator"))
           for p in psutil.process_iter(["name"])):
        raise RuntimeError("A screen reader process already exists")
    key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Accessibility\ATs\nvda_nvda_v1"
    for mode in (winreg.KEY_WOW64_32KEY, winreg.KEY_WOW64_64KEY):
        try:
            with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, key, 0, winreg.KEY_READ | mode):
                raise RuntimeError("Use a machine without a registered NVDA installation")
        except FileNotFoundError:
            pass


def probe(nvda, child, profile, startup):
    port = wait(lambda: next((f.read_text().splitlines()[0] for f in (profile / "web").glob("**/DevToolsActivePort")
                              if f.stat().st_size), None), "local DevTools port", 20)
    ui = View(port, "index.html")
    hwnd = int((profile / "lock").read_text(encoding="ascii"))
    if not startup.lpDesktop or win32process.GetWindowThreadProcessId(hwnd)[1] != child.pid:
        raise RuntimeError("Missing or unexpected test window")
    with contextlib.closing(ui.socket), tempfile.TemporaryDirectory(prefix="nvda-", dir=profile) as temp:
        folder = Path(temp)
        plugins = folder / "scratchpad" / "globalPlugins"
        plugins.mkdir(parents=True)
        (folder / "nvda.ini").write_text(CONFIG, encoding="utf-8")
        (plugins / "pellucidProbe.py").write_text(PLUGIN, encoding="utf-8")
        env = dict(os.environ, PELLUCID_TEST_DIR=temp, PELLUCID_TEST_HWND=str(hwnd), TEMP=temp, TMP=temp)
        log = folder / "matched.txt"

        def lines():
            return log.read_text(encoding="utf-8").splitlines() if log.exists() else []

        def query(index, label, selector):
            time.sleep(.8)
            if not ui.js(f"document.activeElement.matches({json.dumps(selector)})"):
                raise RuntimeError(f"Unexpected DOM keyboard focus on step {index}")
            req = folder / "next"
            req.write_text(str(index), encoding="ascii")
            req.rename(folder / "request")
            wait(lambda: "done " + label in lines(), "NVDA query of " + label)

        wait(lambda: ui.js("!!document.querySelector('.pg-hello-ways')"), "first launch")
        print("Pellucid", ui.js("import('/ipc.js').then(m=>m.call('appinfo.diagnostics'))"))
        available()
        reader = subprocess.Popen([nvda, "--minimal", "--no-sr-flag", "--config-path", temp,
                                   "--log-file", folder / "nvda.log"], cwd=nvda.parent,
                                  startupinfo=startup, env=env)
        try:
            wait(lambda: reader.poll() is not None or lines(), "silent NVDA plugin", 18)
            if "silent" not in lines():
                raise RuntimeError(f"No silent reader, exit code {reader.poll()}")
            ui.focus(".pg-hello-ways .main")
            query(0, "Start browsing", ".pg-hello-ways .main")
            ui.key("Tab")
            query(1, "Setup and import", ".pg-hello-ways button:not(.main)")
            ui.focus(".pg-hello-ways .main")
            ui.key("Enter")
            wait(lambda: ui.js("document.querySelector('#setup').hidden"), "quick start")
            # Return native focus to the controls WebView before traversing Settings.
            ui.js("import('/ipc.js').then(m=>m.call('app.focus',{to:'bar'}))")
            ui.focus('[data-id="ui_zoom"] select')
            query(2, "Interface size", '[data-id="ui_zoom"] select')
            ui.key("Tab")
            query(3, "Reduce motion", '[data-id="reduce_motion"] input')
            ui.key("Tab")
            query(4, "Turn off transparency", '[data-id="opaque"] input')
            result = lines()
            print(json.dumps(result, indent=2))
            for mode in ("uia-focused", "query", "focus-report"):
                if len({s for s in result if s.startswith(mode + " ")}) != 5:
                    raise RuntimeError(f"NVDA {mode} checks incomplete")
        finally:
            if reader.poll() is None:
                (folder / "finish").touch()
                try:
                    reader.wait(8)
                except subprocess.TimeoutExpired:
                    reader.terminate()
                    reader.wait(5)
            time.sleep(1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--nvda", type=Path, required=True, help="Portable NVDA 2026.3.3")
    args = parser.parse_args()
    if not args.exe.is_file() or not args.nvda.is_file():
        parser.error("Pass both executables")
    available()
    with isolated(args.exe.resolve()) as session:
        probe(args.nvda.resolve(), *session)
