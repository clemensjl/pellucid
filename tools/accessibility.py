"""Keyboard and layout smoke checks against the isolated UI preview. Requires Playwright Chromium."""
import argparse
from pathlib import Path
from playwright.sync_api import sync_playwright


ROOT = Path(__file__).resolve().parents[1]
BASE = "http://127.0.0.1:8801/"


def preview(route):
    # Serve only the checked-in mock and UI files, with no network or access to a browser profile.
    if not route.request.url.startswith(BASE):
        return route.abort()
    path = route.request.url[len(BASE):].split("?")[0] or "index.html"
    file = ROOT / "tools/mock.js" if path == "mock.js" else ROOT / "ui" / path
    if ".." in path or not file.is_file():
        return route.fulfill(status=404)
    if path.endswith(".html"):
        body = file.read_bytes().replace(b'<meta charset="utf-8">', b'<meta charset="utf-8"><script src="/mock.js"></script>', 1)
        return route.fulfill(body=body, content_type="text/html; charset=utf-8")
    if path.endswith(".js"):
        return route.fulfill(path=file, content_type="text/javascript; charset=utf-8")
    return route.fulfill(path=file)


def check(browser, en, width, height, forced, output):
    page = browser.new_page(viewport={"width": width, "height": height}, forced_colors=forced, reduced_motion="reduce")
    page.set_default_timeout(5000)
    page.route("**/*", preview)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    name = f"{'en' if en else 'de'}-{width}-{forced}"
    url = BASE + ("?en&" if en else "?") + "lite&"
    def screenshot(step):
        if output:
            page.screenshot(path=output / f"{name}-{step}.png")
    def activate(label):
        button = page.get_by_role("button", name=label, exact=True)
        button.focus()
        button.press("Enter")
    try:
        page.goto(url + "setup")
        page.locator(".pg-hello-ways").wait_for()
        screenshot("welcome")
        activate("Setup and import" if en else "Einrichtung mit Import")
        page.locator('[data-step="variant"]').wait_for()
        assert page.evaluate('document.activeElement.closest(".pg-setup") !== null')
        page.goto(url + "setup")
        activate("Start browsing" if en else "Direkt loslegen")
        page.locator("#setup").wait_for(state="hidden")
        page.goto(url + "tab=pellucid:settings")
        zoom = page.locator('[data-id="ui_zoom"] select')
        zoom.wait_for()
        page.locator("#skip").press("Enter")
        assert page.evaluate("document.activeElement.matches('h1')")
        assert page.locator(".pg-doc").evaluate("el => el.scrollWidth <= el.clientWidth + 1")
        for key in ("opaque", "reduce_motion"):
            field = page.locator(f'[data-id="{key}"] input')
            assert field.get_attribute("aria-label") and field.get_attribute("aria-describedby")
            field.press("Space")
        page.locator("html[data-opaque][data-still]").wait_for()
        rail = page.locator("#sidebar")
        toggle = page.locator('[data-id="sidebar"] input')
        assert rail.is_hidden()
        current_tab = page.locator("#side-tabs button[aria-current=page]")
        toggle.press("Space")
        current_tab.wait_for()
        assert rail.bounding_box()["width"] == page.locator("#main").bounding_box()["x"]
        current_tab.press("ArrowDown")
        assert page.evaluate("document.activeElement.matches('#side-tabs button:not([aria-current])')")
        page.keyboard.press("Home")
        assert current_tab.evaluate("el => el === document.activeElement")
        screenshot("sidebar")
        toggle.press("Space")
        rail.wait_for(state="hidden")
        assert page.locator("#main").bounding_box()["x"] == 0
        zoom.select_option("200")
        assert zoom.input_value() == "200"
        zoom.evaluate('el => el.scrollIntoView({block:"center"})')
        zoom.focus()
        screenshot("accessibility")
        # A burst of state changes must not steal focus or open the downloads menu.
        def download(n, state):
            page.evaluate("d => mock.emit('download', d)", dict(id=n, name="test.pdf", state=state,
                                                                total=100, received=40))
        download(1, "running")
        download(2, "running")
        download(1, "done")
        assert page.locator("#downloads .ring").count() == 1
        notice = page.locator("#downloads .dl-notice")
        assert notice.evaluate("el => getComputedStyle(el).animationName") == "none"
        assert page.locator("#downloads").get_attribute("data-notice") == "done"
        assert page.locator("#say").text_content().endswith("test.pdf")
        assert zoom.evaluate("el => document.activeElement === el")
        assert not page.evaluate("mock.overlay.wanted")
        screenshot("completed")
        download(2, "failed")
        assert page.locator("#downloads .ring").count() == 0
        assert page.locator("#downloads").get_attribute("data-notice") == "failed"
        page.evaluate("document.documentElement.removeAttribute('data-still')")
        page.emulate_media(reduced_motion="no-preference")
        download(3, "running")
        assert notice.evaluate("el => getComputedStyle(el).animationName") == "download-arrive"
        download(3, "done")
        notice.wait_for(state="hidden")
        download(3, "done")
        assert notice.count() == 0
        assert not errors, errors
        print(name, "passed")
    except Exception:
        screenshot("failure")
        print(name, "page errors", errors)
        raise
    finally:
        page.close()


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--screenshots", type=Path)
    output = args.parse_args().screenshots
    if output:
        output.mkdir(exist_ok=True, parents=True)
    with sync_playwright() as pw:
        chromium = pw.chromium.launch(headless=True)
        for case in [(False, 1280, 720, "none"), (True, 683, 384, "none"), (False, 400, 460, "active")]:
            check(chromium, *case, output)
        chromium.close()
