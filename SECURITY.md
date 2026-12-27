# Security

## Reporting a vulnerability

Please report security problems privately. Open this repository's [Security tab](https://github.com/clemensjl/pellucid/security) and choose **Report a vulnerability**. Your report won't be public. Please don't open a public issue.

Please include:

- your Pellucid version (Settings → About) and Windows version
- steps to reproduce the problem, or a small page or file that triggers it
- what an attacker could gain

You can write in English or German. Pellucid is a small project, so there is no guaranteed response time and no bug bounty.

## Supported versions

Only the latest release receives fixes.

## What to report

- a website or extension that reaches Pellucid's own interface or runs commands in it
- a PDF that escapes the sandboxed process
- the AI assistant doing something its approval rules should have blocked
- an update that Pellucid accepts without a valid signature
- API keys, sign-ins, or browsing data ending up where they shouldn't

Known gaps are listed in [docs/entwurf.md](docs/entwurf.md) (assistant) and [docs/erweiterungen.md](docs/erweiterungen.md) (extensions), both in German. New ways to exploit them are still worth reporting.

Report problems in the browser engine to [Microsoft](https://msrc.microsoft.com/report) and problems in PDFium to [Chromium](https://www.chromium.org/Home/chromium-security/reporting-security-bugs/). If Pellucid ships an outdated version of PDFium, please let us know.
