# Security

## Reporting a vulnerability

Please report security problems privately: open the [Security tab](https://github.com/clemensjl/pellucid/security) of this repository and choose **Report a vulnerability**. The report is not public. Do not open a public issue for it.

Helpful details:

- the version of Pellucid (Settings → About) and of Windows
- the steps, or a small page or file that triggers the problem
- what an attacker gains from it

Reports in English and German are welcome. Pellucid is a small project: there is no guaranteed response time and no bounty.

## Supported versions

Only the latest release receives fixes.

## What belongs here

- a website or extension that reaches Pellucid's own interface or runs commands in it
- a PDF that escapes the sandboxed process
- the AI assistant doing something its approval rules should have stopped
- an update that Pellucid accepts without a valid signature
- API keys, sign-ins or browsing data ending up where they should not

Gaps that are already known are listed in [docs/entwurf.md](docs/entwurf.md) (assistant) and [docs/erweiterungen.md](docs/erweiterungen.md) (extensions), both in German. A new way to exploit one of them is still worth a report.

Problems in the browser engine belong to [Microsoft](https://msrc.microsoft.com/report), problems in PDFium to [Chromium](https://www.chromium.org/Home/chromium-security/reporting-security-bugs/). If Pellucid ships an outdated PDFium, please tell us.
