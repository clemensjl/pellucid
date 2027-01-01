"""Exercise the actual installer only inside a fresh, disposable GitHub Windows VM."""
import os
import sys

if (sys.platform != "win32" or os.getenv("GITHUB_ACTIONS") != "true"
        or os.getenv("PELLUCID_RUNNER") != "github-hosted" or os.getenv("RUNNER_OS") != "Windows"):
    sys.exit("Refusing to touch an existing Windows account. Run install-smoke.yml on GitHub.")

import ctypes as c
from ctypes import wintypes as w
import hashlib
from pathlib import Path
import shutil
import sqlite3
import subprocess
import time
import tomllib
import winreg

local = Path(os.environ["LOCALAPPDATA"])
scratch = Path(os.environ["RUNNER_TEMP"])
installed = local / "Programs/Pellucid/pellucid.exe"
profile = local / "Pellucid"
shortcut = Path(os.environ["APPDATA"]) / "Microsoft/Windows/Start Menu/Programs/Pellucid.lnk"
managed = local / "Pellucid-WinGet/Profile"
package = local / "Microsoft/WinGet/Packages/clemensjl.Pellucid.Portable_smoke"
key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Pellucid"
version = tomllib.loads(Path("crates/app/Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
candidate = scratch / "Pellucid-candidate.exe"
previous = scratch / "Pellucid-0.1.0.exe"
user = c.windll.user32
kernel = c.windll.kernel32
user.FindWindowExW.restype = w.HWND
user.FindWindowExW.argtypes = [w.HWND, w.HWND, w.LPCWSTR, w.LPCWSTR]
user.GetWindowThreadProcessId.argtypes = [w.HWND, c.POINTER(w.DWORD)]
user.IsWindowVisible.argtypes = [w.HWND]
user.GetWindowTextW.argtypes = [w.HWND, w.LPWSTR, c.c_int]
user.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
kernel.OpenProcess.restype = w.HANDLE
kernel.QueryFullProcessImageNameW.argtypes = [w.HANDLE, w.DWORD, w.LPWSTR, c.POINTER(w.DWORD)]
kernel.CloseHandle.argtypes = [w.HANDLE]


def wait(check, description):
    end = time.monotonic() + 40
    while time.monotonic() < end:
        value = check()
        if value:
            return value
        time.sleep(0.15)
    raise RuntimeError(f"Timed out waiting for {description}")


def image(pid):
    handle = kernel.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
    if not handle:
        return None
    try:
        path = c.create_unicode_buffer(32768)
        size = w.DWORD(len(path))
        if kernel.QueryFullProcessImageNameW(handle, 0, path, c.byref(size)):
            return Path(path.value)
    finally:
        kernel.CloseHandle(handle)


def window(kind, exe, process=None, last=None):
    hwnd = None
    while hwnd := user.FindWindowExW(None, hwnd, kind, None):
        pid = w.DWORD()
        user.GetWindowThreadProcessId(hwnd, c.byref(pid))
        if process and (process.pid != pid.value or process.poll() is not None):
            continue
        # During uninstall the process renames its own executable before the final dialog.
        if hwnd != last and (process is not None or image(pid.value) == exe):
            return hwnd, pid.value


def post(hwnd, message, value):
    if not user.PostMessageW(hwnd, message, value, 0):
        raise c.WinError()


def confirm(exe, process, wipe=False, last=None):
    def ready():
        found = window("#32770", exe, process, last)
        if process.poll() is not None:
            raise RuntimeError(f"{exe.name} exited before confirmation: {process.returncode}")
        # A TaskDialog command link need not have its own child HWND.
        if found and user.IsWindowVisible(found[0]):
            title = c.create_unicode_buffer(128)
            user.GetWindowTextW(found[0], title, len(title))
            if title.value == "Pellucid":
                return found[0]
    hwnd = wait(ready, "Pellucid confirmation")
    if wipe:
        post(hwnd, 1137, 1)  # TDM_CLICK_VERIFICATION
    post(hwnd, 1126, 100)  # TDM_CLICK_BUTTON
    return hwnd


def registered():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as entry:
            return winreg.QueryValueEx(entry, "DisplayVersion")[0]
    except FileNotFoundError:
        return None


def close_browser(exe, data, process=None):
    hwnd, pid = wait(lambda: window("PellucidMain", exe, process), "browser window")
    wait(lambda: (data / "state.db").is_file() and (data / "web").is_dir(), "profile and WebView2")
    if window("PellucidMain", exe, process) != (hwnd, pid):
        raise RuntimeError("Browser exited during startup")
    post(hwnd, 16, 0)  # WM_CLOSE, only to the window owned by this exact executable
    wait(lambda: image(pid) != exe, "browser shutdown")
    if process:
        assert process.wait(timeout=10) == 0


def install(exe, expected):
    print("Installing", expected, flush=True)
    process = subprocess.Popen([exe])
    confirm(exe, process)
    assert process.wait(timeout=30) == 0
    close_browser(installed, profile)
    assert registered() == expected and shortcut.is_file()
    with installed.open("rb") as actual, exe.open("rb") as expected_exe:
        assert hashlib.file_digest(actual, "sha256").digest() == hashlib.file_digest(expected_exe, "sha256").digest()


def uninstall(wipe):
    print("Uninstalling, wipe =", wipe, flush=True)
    process = subprocess.Popen([installed, "--uninstall"])
    dialog = confirm(installed, process, wipe)
    confirm(installed, process, last=dialog)
    assert process.wait(timeout=30) == 0
    wait(lambda: not installed.parent.exists(), "program removal")
    assert registered() is None and not shortcut.exists()


if registered() or any(p.exists() for p in (installed.parent, profile, shortcut, candidate, package, managed.parent)):
    sys.exit("Expected a fresh runner without Pellucid.")
if not __debug__:
    sys.exit("Assertions must be enabled.")
shutil.copyfile("target/release/pellucid.exe", candidate)
install(previous, "0.1.0")
def verify_profile(write=False):
    db = sqlite3.connect(profile / "state.db")
    try:
        if write:
            db.execute("INSERT INTO kv(key, value) VALUES('smoke-test', 'keep')")
            db.commit()
        assert db.execute("SELECT value FROM kv WHERE key='smoke-test'").fetchone() == ("keep",)
    finally:
        db.close()


verify_profile(write=True)
install(candidate, version)
verify_profile()
uninstall(False)
verify_profile()
install(candidate, version)
verify_profile()
uninstall(True)
assert not profile.exists()

# Model replacement of an entire WinGet package directory, without modifying an installed package.
portable = package / "pellucid-portable.exe"
for attempt in (1, 2):
    package.mkdir(parents=True)
    shutil.copyfile(candidate, portable)
    close_browser(portable, managed, subprocess.Popen([portable]))
    assert not (package / "Profile").exists() and registered() is None
    saved = managed / "keep.txt"
    if attempt == 1:
        saved.write_text("retained", encoding="ascii")
        package.rename(package.with_name(package.name + "_previous"))
    else:
        assert saved.read_text(encoding="ascii") == "retained"
print("Windows setup and package replacement checks passed.")
