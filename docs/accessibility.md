# Accessibility checks

In **Settings → Accessibility**, choose an interface size from 100% to 200%, reduce motion or turn off background transparency. Interface size changes browser controls independently of website zoom. Windows contrast themes and reduced-motion preferences also affect the interface.

## Keyboard navigation

- Use **Tab** to move forward or **Shift+Tab** to move back. The first focusable control offers a shortcut to content.
- Use **Ctrl+L** or **F6** to focus the address bar. Use **Up** and **Down** to review suggestions and **Escape** to dismiss them.
- On the tab strip, use **Left** and **Right** to move focus and **Enter** to select a tab. Use **Home** and **End** to reach the ends of the strip.
- In the browser menu, use **Up** and **Down** to move, **Right** to open a submenu and **Escape** to return.

## Automated preview checks

With Python and [Playwright for Python](https://playwright.dev/python/) installed, run the following from the repository root.

```powershell
python -m playwright install chromium
python tools/accessibility.py
```

Add `--screenshots <directory>` to save the views locally. The script runs headless Chromium with mock data and intercepts requests locally. It checks both setup choices, the keyboard shortcut to content, preference controls and horizontal overflow in settings. It includes a small viewport with forced colors. Selecting a zoom value in the preview checks the control, not the native rendering scale.

## Native Windows probe

Use a local build from the same checkout and a Python environment with `pywin32` and `websocket-client`.

```powershell
python tools/native_accessibility.py --exe .\target\release\pellucid.exe
```

The script starts only the supplied executable on a separate, invisible Windows desktop with a new temporary profile. It enables WebView2 accessibility and connects to an ephemeral local debugging port for that profile. It sends key events directly to the test views. It does not send system-wide input or change Windows display settings.

The probe checks named controls in the actual WebView2 accessibility trees for setup, settings and the menu. It also checks four control names through Windows UI Automation. It uses Enter for quick start, verifies the skip link and changes the interface zoom from 100% to 200% in six steps. It checks the focused control remains visible, toggles both accessibility switches and navigates the menu with the arrow keys and Escape.

This test cannot tell whether a screen reader announces a control correctly. It does not start NVDA or Narrator. Interface zoom and Windows display scaling must be tested separately.

### Local test result for 0.1.1

On Windows build 26300 with WebView2 159.0.4402.78, the English UI passed the native probe at 100%, 110%, 125%, 150%, 175% and 200% interface zoom. The initial viewport was 1344 × 852 CSS pixels and the final viewport was 672 × 426. An earlier build scrolled the zoom selector out of view at the two highest settings. After the focus fix, the selector stayed visible at all six sizes with no horizontal scrolling in settings.

Windows UI Automation exposed the names “Address and search bar”, “Interface size”, “Reduce motion” and “Turn off transparency”. The probe also opened a new tab, moved focus back with Left and selected Settings with Enter. This run used one Windows display scale and WebView2's forced accessibility mode.

## Silent NVDA check for 0.1.1

The Windows draft of 0.1.1 was tested with WebView2 159.0.4402.78 and [NVDA 2026.3.3](https://github.com/nvaccess/nvda/releases/tag/release-2026.3.3) on an isolated, inactive Windows desktop. The test used the portable reader with its silence synthesizer and separate temporary profiles.

The keyboard moved through **Start browsing**, **Setup and import**, **Interface size**, **Reduce motion** and **Turn off transparency**. For all five controls, the test verified DOM focus and the Windows UI Automation keyboard focus property. NVDA's object query and explicit focus report each produced the expected control name in its pre-speech stream. The probe ignored matching text headings.

No automatic focus announcement was captured on the inactive desktop. The explicit reports exercise NVDA's speech generation but do not establish automatic announcements, spoken timing or pronunciation. Narrator was not launched because silent startup without changing user settings could not be guaranteed.

To reproduce, use a dedicated Windows test machine without an installed or running NVDA instance. Use the same dependencies as the native probe plus `psutil`. Supply a verified portable copy of NVDA 2026.3.3. The script loads a temporary NVDA scratchpad plugin and prints only matches for known labels. Windows may keep NVDA accessibility proxy libraries loaded in other applications after the test. Keep the portable directory available until those applications exit normally.

```powershell
python tools/screenreader_nvda.py --exe .\target\release\pellucid.exe --nvda .\nvda-portable\nvda.exe
```

## Manual checks before release

Use a fresh test profile as described in [Contributing](../CONTRIBUTING.md). Record the Windows version, WebView2 version, display scale and assistive technology used for each run. These are manual checks, not a claim of WCAG conformance.

1. With NVDA and then Narrator, complete setup without a mouse. Confirm the focused control, selected choices and step changes are announced.
2. Navigate the tab strip and address suggestions. Confirm focus remains visible, the selected tab is announced and Escape returns to a usable control.
3. At 100%, 125%, 150% and 200% Windows display scaling, try a narrow window and a maximized window. Change interface size separately. Check that menu hit targets, window buttons, the split divider and the top of each website align visually and respond at their displayed positions.
4. Enable a Windows contrast theme. Check that selection, disabled states and keyboard focus are distinguishable. Repeat with motion reduced and transparency off.
5. Reopen the test profile and verify the preferences persist. Report problems with reproduction steps and a screenshot containing only test data.
