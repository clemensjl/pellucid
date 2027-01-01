# Pellucid roadmap

This is a release checklist. Dates depend on test results. See [shipped changes](CHANGELOG.md) and [open issues](https://github.com/clemensjl/pellucid/issues).

## 0.1.1 • Make the first session easier

The branch includes a one-step Lite start, a portable build, an optional tab sidebar, a task manager, download feedback and [HDR diagnostics](docs/hdr.md). Evidence below distinguishes automated checks from remaining hardware and assistive technology tests.

| Check | Evidence to collect |
| --- | --- |
| First launch | Installation, upgrade, reinstall and both uninstall choices passed on a fresh Windows Server runner. Check standard-user Windows 10 and 11 x64, first-run warnings, missing runtime and import separately. |
| Reading and keyboard navigation | UI Automation, interface zoom through 200% and explicit NVDA focus reports passed. [Automatic announcements, Narrator and Windows display scaling](docs/accessibility.md) remain open. |
| Memory | [Matched local comparison and mixed-site run](docs/benchmarks.md) recorded. A typed draft survived manual suspension. Audio, downloads and an excluded site stayed active. Check automatic unloading over a longer session. |
| Updates | [Local signed download and restart](docs/update.md) passed from the 0.1.0 debug build. Confirm a published update with an installed release copy. |
| Distribution | Verify each new build against workflow attestations. The managed profile survived a simulated package directory replacement. Test the actual WinGet client before submitting. |

## Next investigations

- Repeat mixed-site tests across machines with equivalent network and power settings.
- Investigate Windows publisher signing. The current update signature authenticates updates independently of Windows application signing.
- Expand language coverage once maintainers for new locales and fallback tests are available.

## Contribute

See [good first issues](https://github.com/clemensjl/pellucid/labels/good%20first%20issue) or start with [CONTRIBUTING.md](CONTRIBUTING.md). Please report security problems privately using [SECURITY.md](SECURITY.md).
