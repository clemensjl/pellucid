# Measuring Pellucid on Windows

Use a release build from a trusted checkout. On Windows x64, run the following in PowerShell with Python 3.10 or later. These two packages are test dependencies only.

```powershell
python -m pip install psutil pywin32
cargo build --release --locked -p pellucid
$target = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
$exe = Join-Path $target 'release\pellucid.exe'
python tools/benchmark.py --exe $exe --rounds 3
python tools/benchmark.py --exe $exe --rounds 3 --auto --settle 160
```

Each line on standard output is a JSON record. Use `--counts 1 5` for a quick check. Each run has its own temporary profile and invisible desktop. The runner serves 1, 5, 10, 20 and 50 simple pages in sequence on the same loopback origin. Each page contains 200 paragraphs. The next tab opens after the current page reports its load event. The runner disables preloading, updates, ad blocking and gaming mode in its test profile. The default run also disables automatic sleep. The second command allows time for the automatic policy to act.

- **first_frame_ms** measures the first frame reported by Pellucid, starting at app initialization. A missing timing event produces null.
- **private_commit_bytes** is the median of five snapshots taken 250 ms apart. Each snapshot sums the Windows private commit of Pellucid and its descendants. Private commit can include memory outside RAM.
- **samples_bytes** contains those individual snapshots. Convert to MiB by dividing by 1,048,576.

For comparisons, record Windows and WebView2 versions, CPU, RAM, power mode, build hash and background load. Alternate build order and compare medians across rounds. Fresh profiles do not clear the Windows file cache. A single local origin can share renderer processes, so these numbers cannot predict memory on a mix of real sites. The benchmark does not verify how many individual tabs were suspended.

## Local sample from 1 January 2027

One round per fresh profile, 3 seconds of settling time, automatic sleep off. This is a baseline for loaded tabs. It cannot establish how much memory automatic sleep saves.

| Pages | First frame (ms) | Private commit (MiB) |
|---:|---:|---:|
| 1 | 937 | 310.3 |
| 5 | 627 | 471.2 |
| 10 | 809 | 610.0 |
| 20 | 678 | 908.5 |
| 50 | 554 | 1,788.0 |

Windows build 26300, WebView2 159.0.4402.78, AMD Ryzen 9 5900X, 31.9 GiB usable RAM. Local release build SHA-256 `896ac82899e2f057e7778aadfa0c3d53ce5ef645d92dd28b76a8a4d819118662`. Background load and power mode were uncontrolled. First frame refers to opening the first page in each run, before the remaining tabs were added.

### Separate three-minute snapshot with automatic sleep

The same build with `--counts 50 --rounds 1 --auto --settle 180` recorded **1,452.9 MiB** of private commit three minutes after the last page loaded. Its first frame took 638 ms. The policy handles tabs in batches, so this is an intermediate sample. The baseline above uses a shorter wait. A controlled comparison would need equally timed runs with automatic sleep on and off.

### Matched 50-page comparison on the updated build

Both runs used the same executable (SHA-256 `fde1db1101bc84ce78d608cf618385e5bb9996cf4842755366e3d1bc38339d63`) on the machine described above. Each run started with a fresh profile and used `--counts 50 --rounds 1 --settle 180`. The second run added `--auto`.

| Automatic sleep | First frame (ms) | Private commit (bytes) | Private commit (MiB) |
|---|---:|---:|---:|
| Off | 480 | 1,798,864,896 | 1,715.5 |
| On | 578 | 1,530,380,288 | 1,459.5 |

With automatic sleep enabled, the process tree used **256.0 MiB (14.9%) less private commit** at the three-minute mark in this pair of runs. The policy processes tabs in batches and may still have been working. This single comparison on local pages cannot establish average savings across websites or predict physical RAM use.

## Public websites and local behavior checks on the 0.1.1 draft

The 0.1.1 draft used here had SHA-256 `a35929bb7a39887b7a73cb68607e0325ee1e7af426a9060375bb2f95b8617333`. These optional checks require Windows, the packages above and `websocket-client`. Both commands start a separate desktop and disposable profile with local WebView2 debugging enabled. Close other debugging clients first. Use a trusted machine and avoid signing in. The public run sends requests to the 20 sites listed in [practice.py](../tools/practice.py) and their embedded resources.

```powershell
python -m pip install websocket-client
python tools/practice.py --exe $exe --public-sites
python tools/practice.py --exe $exe --checks
```

In the public run, the same browser session grew from 5 to 10 to 20 public pages. The internal start tab stayed open. Ad blocking was enabled and automatic sleep was off. At each checkpoint the runner waited ten seconds, sampled private commit five times at 250 ms intervals, then checked the pages. A successful load required a completed document with nonempty body text, no reported navigation error and a navigation response status of 200–399.

| Public pages attempted | Loaded at checkpoint | Private commit (MiB) | Other outcomes |
|---:|---:|---:|---|
| 5 | 5 | 810.7 | None |
| 10 | 9 | 842.1 | GNU still loading |
| 20 | 19 | 1,589.3 | GNU finished, Blender returned HTTP 403 |

This was one run. Page content, network conditions and server responses change. The checks verify document loading only. They do not test sign-in, interaction or visual correctness.

The local run used [practice_checks.py](../tools/practice_checks.py) and called the same suspend command as the task manager. WebView2 reported active audio while the test tab itself was muted. Pellucid declined to suspend that tab and another tab downloading a file. All 557,056 bytes matched the local fixture. A typed textarea draft survived suspension and resumption with only one page request. A separate reading tab also suspended and resumed. These checks cover manual suspension, not automatic unloading.

The follow-up release build with the sidebar and download indicator (SHA-256 `62db32b18be701bc4e05848bebbcc21bab9bb18fb38e36353d86e6a9b53f8066`) also rejected suspension of an excluded host and port. After removing the exception, the reading tab could be suspended. The progress ring and completion indicator appeared during a verified 557,056-byte download.

### Automatic sleep with a form draft

On the same local build, seven loopback pages were opened in a fresh profile with an awake target of two. A textarea on the first page received keyboard input. After 165 seconds the task manager reported one suspended form, four unloaded reading pages and two awake pages. Returning to the form preserved the entered text with one HTTP request in total. The four unloaded pages each made a second request. This checks the behavior of simple pages under a fixed target, not arbitrary web apps.

The GitHub candidate from `2a51828` (SHA-256 `29c36e41a6759cc5064c53fccf72d0eab84512cdfc71c739f4453bb8a23682ac`) passed the local `--checks` run, including the download indicator and site exception.

## Reading the task manager

Press Shift+Esc. Select Refresh for a new snapshot. Each row shows the private working set of the Windows renderer hosting the page's main frame. Two rows with the same PID refer to the same process, so count it once. Subframes in separate renderers, browser services and GPU memory are outside that number. This differs from the process-tree private commit measured above. If WebView2 cannot map a frame or Windows cannot report a working set, the page displays the value as unavailable.

## Manual checks in a disposable profile

1. Open seven local pages, including one with a text field. Type in the field and leave at least one other page untouched. After three minutes, verify that the draft survives and an unloaded page reloads when selected.
2. Keep a site awake by entering its exact host and optional port in the task manager. Confirm it remains awake. Remove the exception and suspend it manually. Select it to resume.
3. Set the target to 1. Confirm tabs playing sound or downloading remain usable. Switch to 0 for automatic targets. Set automatic sleep to Never in Settings and verify that tabs no longer sleep automatically.
4. Repeat with the keyboard. Check tab order and feedback after refreshing, saving an invalid address, and trying to suspend a protected page.
