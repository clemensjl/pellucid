# Running Pellucid on Windows

Pellucid supports 64-bit Windows 10 and 11 on x64. For download verification and first-run warnings, see [Install](../README.md#install). The files described below are available starting with the release that ships them.

## Choose a download

- **Install for this account** by opening `pellucid.exe` and choosing **Install**. No administrator password is needed for Pellucid. In Windows Settings, use **Apps → Installed apps → Pellucid → Uninstall**. The checkbox for permanently deleting browser data is off by default.
- **Try without installing** skips the Start menu entry and uses the usual browser profile in `%LOCALAPPDATA%\Pellucid`. It can share data with an installed copy.
- **Portable ZIP** uses a separate browser profile. Extract `pellucid-portable.zip` to an empty writable folder and run `pellucid-portable.exe`. Keep that filename. The browser creates `Profile` alongside the executable, unless you pass `--data-dir`. Close the browser before replacing its files with a new ZIP. Preserve `Profile` and keep a backup. Never share that directory with a bug report.

The portable build still uses WebView2 and Windows Credential Manager. Passwords and sign-ins may be tied to the Windows account. AI credentials can be shared with another copy on that account. Removing the portable folder doesn't clear Windows credentials. See [Privacy](privacy.md).

Choose **Start browsing** to skip setup and open Lite with AI off. Choose **Setup and import** for the option to copy bookmarks or history. Import is also available in Settings. If WebView2 is missing, Pellucid offers to open [Microsoft’s WebView2 download page](https://developer.microsoft.com/microsoft-edge/webview2/). Install the Evergreen Runtime and restart Pellucid.

## Develop with an isolated profile

From a Git checkout in 64-bit PowerShell, run `.\setup.ps1`. On systems that block local scripts by default, use `powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\setup.ps1` for this process only, if your organization permits it.

| Command | Result |
| --- | --- |
| `.\setup.ps1 -CheckOnly` | Check Rust, MSVC and the Windows SDK, and look for the WebView2 runtime in its usual locations. |
| `.\setup.ps1 -InstallPrerequisites` | Ask WinGet to install missing prerequisites, build the locked release and start it. The build tools may need administrator access and several GB. |
| `.\setup.ps1 -BuildOnly` | Build and print the path without starting a browser. |
| `.\setup.ps1` | Build and open the development profile in `%LOCALAPPDATA%\Pellucid-Development\Profile`. |

For manual prerequisites see [Build from source](../README.md#build-from-source). If Visual Studio is already installed, use **Modify** in Visual Studio Installer to add the C++ desktop workload and Windows SDK. To select a Rust toolchain for just this shell, use `rustup toolchain install stable-x86_64-pc-windows-msvc` and then `$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-msvc'`. Restart PowerShell after changes to PATH.

The Windows unit tests exercise the setup functions with an isolated uninstall entry. For the actual dialogs, run [Windows installation and upgrade](../.github/workflows/install-smoke.yml) on GitHub Actions. The job requires a fresh GitHub-hosted Windows VM. It verifies the SHA-256 digest of the published 0.1.0 installer, installs it, upgrades through the candidate installer and checks a test record in the profile database. It uninstalls with data retention, reinstalls and uninstalls again with data deletion. It also checks the Start menu shortcut and the registered version. This exercises the installer upgrade path. The signed in-browser update channel has its own [release checks](update.md).

## Preparing a WinGet submission

The portable package is a submission candidate. It is not listed in the community repository yet. Use a verified release ZIP and its matching tag, for example:

```powershell
.\tools\winget.ps1 -Version 0.1.1 -Archive .\pellucid-portable.zip -Validate
```

This writes three manifests under `target\winget\manifests` and runs local validation. It does not publish. See [Microsoft’s manifest guide](https://learn.microsoft.com/windows/package-manager/package/manifest).

Package managers can replace the whole installation folder on upgrade. The managed package uses `%LOCALAPPDATA%\Pellucid-WinGet\Profile` outside that folder. The Windows smoke job simulates a full package directory replacement and verifies that the profile survives. Before submission, also test the real WinGet client in a disposable account, including custom installation paths and uninstall. Use `--data-dir` to explicitly choose a persistent folder when running from an unrecognized package path.
