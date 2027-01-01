# Pellucid roadmap

This is a release checklist. Dates depend on test results. See [shipped changes](CHANGELOG.md) and [open issues](https://github.com/clemensjl/pellucid/issues).

## 0.1.1 • Make the first session easier

The branch includes a one-step Lite start, a portable build, keyboard and display controls, a tab task manager, recovery after an interrupted session and a help page. The following checks are still required before describing the release as tested on new machines.

| Check | Evidence to collect |
| --- | --- |
| First launch | On a fresh Windows 10 and 11 x64 account, verify the first-run warning, missing runtime path, installation without admin, import and uninstall with both data choices. |
| Reading and keyboard navigation | Complete [the accessibility checks](docs/accessibility.md) with NVDA and Narrator, including 200% Windows scaling. Record versions and any inaccessible controls. |
| Memory | Run [the benchmark](docs/benchmarks.md) with and without automatic sleep. Verify a draft, audio, downloads and an excluded site. |
| Updates | [Local signed download and restart](docs/update.md) passed from the 0.1.0 debug build. Confirm a published update with an installed release copy. |
| Distribution | Verify the downloadable files against the workflow attestations. The managed profile survived a simulated package directory replacement. Test the actual WinGet client before submitting. |

## Next investigations

- Test real browsing sessions with a mix of origins and document repeatable startup and memory comparisons.
- Investigate Windows publisher signing. The current update signature authenticates updates independently of Windows application signing.
- Expand language coverage once maintainers for new locales and fallback tests are available.

## Contribute

See [good first issues](https://github.com/clemensjl/pellucid/labels/good%20first%20issue) or start with [CONTRIBUTING.md](CONTRIBUTING.md). Please report security problems privately using [SECURITY.md](SECURITY.md).
