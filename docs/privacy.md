# Privacy: data and connections

*Deutsch: [privacy.de.md](privacy.de.md)*

Pellucid has no telemetry, no accounts, and no servers of its own. It still connects to other computers, and so does the Microsoft component it's built on. This page lists every connection Pellucid itself opens, checked against the source code of version 0.1.0. As with any request on the internet, the other side sees your IP address.

The websites you open decide what else they load, minus what the shield blocks. Blocked requests never leave your PC.

## Connections Pellucid opens

| What | Destination | When | What is sent | How to turn it off |
|---|---|---|---|---|
| **Search suggestions** (on by default) | The search engine you chose. Google by default: `www.google.com`. Others: `duckduckgo.com`, `api.bing.com`, `search.brave.com`, `ac.ecosia.org`, `www.startpage.com` | While you type in the address bar or on the start page | The text typed so far, without cookies. Text containing `/`, `\`, `:`, or `@` isn't sent, and neither are plain numbers | Settings → General → Show search suggestions as you type |
| **Preloading, same website** (on by default) | The website you are on | When the pointer rests on a link for about 60 ms, or you press the mouse button on it | A normal page request with that website's cookies, as if you had clicked. At most 24 pages per open page. Links that look like actions (sign out, buy, delete) are skipped | Settings → Extras → Preloading |
| **Preloading, other websites** (on by default) | The website the link leads to | As above | Only a DNS lookup and an encrypted connection. No page is requested and no cookies are sent, but the server sees your IP address and the host name | Same setting |
| **Preloading as you type** (on by default) | The website of the top suggestion, once it is completed in the address bar | While you type | Only a connection, as above | Same setting |
| **Filter lists** (on by default) | `easylist.to` (3 lists) and `ublockorigin.github.io` (5 lists) | First about 4 minutes after startup, then at most once a day. Also when you click Update now | A request for each list with the version you already have | Settings → Protection → Block ads and trackers. This turns off blocking as well |
| **Updates** (on by default) | `github.com` and the GitHub server it redirects to for downloads | 20 seconds after startup, then at most every 6 hours, or every 30 minutes after a failure | A request for `update.json` and, if there's a new version, its download. Includes the app name “Pellucid” but not your version | Settings → About → Check for updates automatically. You can still check manually |
| **Extensions** | Chrome Web Store: `clients2.google.com`. Edge Add-ons: `edge.microsoft.com`. Both redirect to their download servers | When you add an extension, then once a day for the ones you installed, including disabled ones | IDs and versions of your extensions and the version of WebView2 | Remove the extensions. Without extensions from a store, no requests are made |
| **Website icons** | The icon address given by the website | While that page is open. Pellucid then keeps its own copy, so restored tabs you have not opened yet request nothing | An image request, usually answered from the cache. The shield may not filter it | No setting |
| **Large PDFs** | The server the PDF comes from | When a PDF takes longer than 0.7 seconds to load | The rest of the same file, with the cookies the browser would send | No setting |

Preloading pauses on metered connections, in battery saver mode, when memory is low, while Turbo is active, in PDFs, and in tabs where the assistant is working. It never connects to devices on your home network.

## AI, only if you choose AI mode

None of this happens in *Lite* mode.

| Provider | Destination |
|---|---|
| Anthropic | `api.anthropic.com` |
| OpenAI | `api.openai.com` |
| OpenRouter | `openrouter.ai` |
| ChatGPT plan | `auth.openai.com` for signing in and renewing access, `api.openai.com` for requests |
| Claude Code | Pellucid starts the program installed on your PC. It connects to its own servers |
| Ollama, LM Studio | `127.0.0.1` on your PC. Ollama follows the variable `OLLAMA_HOST`, which can point to another computer |
| Your own server | The address you enter |

- **When you ask,** the provider gets your question, the conversation so far, the text of the pages you attached, and any text you selected. When the assistant does a task, the provider also gets the content of the pages it works on. The provider's own terms cover what it does with this data.
- **When you connect a provider,** Pellucid loads its list of models and sends a short test question.
- **When you open the AI settings or the model picker,** Pellucid checks whether Ollama, LM Studio, and your own server respond. For an online provider you have connected, the model picker loads its list of models.
- **During AI setup and when you open the AI settings or the model picker,** if Claude Code or Codex is installed, Pellucid runs its own status command to see whether you are signed in. It does not read their credentials.
- **Signing in with ChatGPT** sends OpenAI a random identifier for this PC. It stays the same for later sign-ins, even after you sign out. It's deleted if you uninstall Pellucid along with your data.

## Microsoft WebView2

Pages are displayed by Microsoft Edge WebView2, which is part of Windows 11. Pellucid doesn't control everything it sends.

- **Microsoft Defender SmartScreen is on.** It protects against dangerous websites and downloads. According to Microsoft, addresses that aren't on a local list of well-known websites are sent to Microsoft. For downloads, it sends the file name, hash, and download address. Both include an identifier for your device. Pellucid has no setting for this. The Windows setting “SmartScreen for Microsoft Edge” turns it off, but also turns it off in Edge.
- **Diagnostic data and crash reports** follow the Windows setting under Privacy & security → Diagnostics & feedback. Microsoft always collects the data it calls required.
- Microsoft updates WebView2 separately from Pellucid.

Details from Microsoft: [Data and privacy in WebView2](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/data-privacy), [privacy in Microsoft Edge](https://learn.microsoft.com/en-us/legal/microsoft-edge/privacy).

Extensions make their own connections. An extension with access to all websites can read what you see there.

## What is stored on your PC

The installed app stores its profile in `%LOCALAPPDATA%\Pellucid`. The portable executable defaults to `Profile` beside the executable and `setup.ps1` uses `%LOCALAPPDATA%\Pellucid-Development\Profile`. An explicit `--data-dir` overrides the default. Windows Credential Manager remains shared across these profiles for the same Windows account.

Help and diagnostics uses a fixed list of fields for its copyable report. It contains the app and WebView2 versions, processor architecture and safe mode status. Copying is local. The report button opens GitHub without attaching any diagnostics.

WinGet-managed copies use `%LOCALAPPDATA%\Pellucid-WinGet\Profile` so that replacing the package directory during an upgrade preserves your data. Removing the package leaves this profile on disk.

The profile includes the following data.

- history, bookmarks, settings, open tabs and groups, and the list of downloads
- in the subfolder `web`, managed by WebView2: cookies, cache, website permissions, form entries, and saved passwords
- extensions, filter lists, website icons, and signatures you created for PDFs
- your place in PDFs you have opened, and drafts of unsaved PDF changes, unencrypted, so they can be restored after a crash

A private window keeps its data in a separate folder that is deleted when you close the window. Bookmarks you add and files you download there are kept.

**Clear browsing data:** WebView2 keeps a score for each website you have used, with the address and the time, in its file `web\EBWebView\Default\Preferences` and a copy of it. It offers no way to delete these entries, so the websites you visited can still be found there. To remove them, delete all your data as described below.

API keys and your ChatGPT sign-in are stored in Windows Credential Manager, under names starting with `Pellucid/`.

**Saved passwords:** WebView2 offers to save passwords, and it remembers what you type into forms. You can turn this off under Settings. Passwords that are already saved are still filled in until you delete them under “Clear browsing data”. Pellucid can’t list them or delete them one by one. Don’t save any passwords on a shared PC.

To delete everything, uninstall Pellucid under Windows Settings → Installed apps and select the option to delete your data. If you never installed it, delete the folder and the `Pellucid/` entries in Credential Manager yourself.
