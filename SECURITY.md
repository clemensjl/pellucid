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

## Checking downloads

Release immutability is enabled for future publications. Version 0.1.0 predates this setting. Check the release page for the Immutable label on each version. The updater verifies an Ed25519 signature over the manifest and checks the downloaded executable against the signed size and SHA-256 digest.

For artifacts produced by the provenance workflow, check the exact file you downloaded with GitHub CLI. Replace the filename for the portable ZIP.

```powershell
gh attestation verify .\pellucid.exe -R clemensjl/pellucid --signer-workflow clemensjl/pellucid/.github/workflows/provenance.yml --source-ref refs/heads/main --deny-self-hosted-runners
```

Verify the source commit against the release tag. Stop if a release promises attestations and verification fails. This check is separate from Windows publisher signing. The current build does not carry an Authenticode publisher signature.

For local builds, maintainers can pass `-AuthenticodeThumbprint` and `-TimestampServer` to the release script. It checks for a code-signing certificate with a private key in the current user's certificate store. It signs the executable before packaging and hashing, then requires a valid signature and timestamp. This mode cannot be combined with `-BuildRun`. Signing an already attested executable would change its digest.

## What to report

- a website or extension that reaches Pellucid's own interface or runs commands in it
- a PDF that escapes the sandboxed process
- the AI assistant doing something its approval rules should have blocked
- an update that Pellucid accepts without a valid signature
- API keys, sign-ins, or browsing data ending up where they shouldn't

Known gaps are listed in [docs/entwurf.md](docs/entwurf.md) (assistant) and [docs/erweiterungen.md](docs/erweiterungen.md) (extensions), both in German. New ways to exploit them are still worth reporting.

Report problems in the browser engine to [Microsoft](https://msrc.microsoft.com/report) and problems in PDFium to [Chromium](https://www.chromium.org/Home/chromium-security/reporting-security-bugs/). If Pellucid ships an outdated version of PDFium, please let us know.
