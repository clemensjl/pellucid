"""Exercise the update prompt with a local mock. No installation or network requests."""
from accessibility import BASE, preview
from playwright.sync_api import sync_playwright


def check(browser, en, accept):
    page = browser.new_page(viewport={"width": 960, "height": 640})
    page.set_default_timeout(6000)
    page.route("**/*", preview)
    page.goto(BASE + ("?en&" if en else "?") + "lite&tab=pellucid:settings")
    page.wait_for_function("mock.calls.some(m => m.cmd === 'update.status')")
    page.evaluate("""() => {
      document.activeElement.blur();
      mock.handlers['update.install'] = () => { window.installed = true; };
      mock.handlers['update.check']();
    }""")
    overlay = page.frame_locator("iframe").first
    later = overlay.get_by_role("button", name="Later" if en else "Später")
    later.wait_for()
    assert later.evaluate("el => el === document.activeElement")
    assert not page.evaluate("!!window.installed")
    if accept:
        overlay.get_by_role("button", name="Update now" if en else "Jetzt aktualisieren").click()
        page.wait_for_function("window.installed === true")
    else:
        later.click()
        page.evaluate("mock.handlers['update.check']()")
        page.wait_for_timeout(1400)
        assert not page.evaluate("window.installed || mock.overlay.wanted")
    page.close()


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch(headless=True)
        for en in (True, False):
            for accept in (True, False):
                check(browser, en, accept)
        print("Update dialog passed in English and German")
        browser.close()
