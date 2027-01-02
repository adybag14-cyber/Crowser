# Web Platform Tests comparison

The [0.3.4 comparison](../../bench/wpt/0.3.4/README.md) includes a [named subtest archive](../../bench/wpt/0.3.4/SUBTESTS.md), [gains and losses](../../bench/wpt/0.3.4/CHANGES.md), [one-worker repeats](../../bench/wpt/0.3.4/RECHECKS.md) and a [lower-concurrency check](../../bench/wpt/0.3.4/ENCODING.md). The [full wpt.fyi inventory](../../bench/wpt/dashboard/README.md) uses a separate runner configuration and all 130,328 URLs in Chrome stable run 5112853464612864. The instructions below describe the older selection only.

This lab pairs complete files by ID on Linux. It uses the testharness, reftest and crashtest entries from the same directory and exclusion list as [Blood Browser's WPT selection](https://github.com/context-dot-dev/blood-browser/blob/7930f96fe879378198cea02b83ea434246986418/tests/lab/wpt.json). The list is pinned at [WPT 38815ba2](https://github.com/web-platform-tests/wpt/tree/38815ba225aac5315b7a87d3f9e300f48053e2e7). Testdriver, tentative, shadow-realm, HTTP/3 and the explicit upstream skip directories are excluded. The script generates the inventory without inspecting outcomes.

- A harness file passes only with an OK status and at least one subtest, all passing. A partial file is a non-pass. The vendor hook records counts and a few diagnostics. It uses the same 5-second ordinary and 20-second long harness settings for both browsers.
- A reftest compares each browser to its own references, using decoded RGBA values, match/mismatch rules and manifest fuzz tolerances. Plain white results are flagged separately. They can agree even when nothing useful was drawn.
- A crash test passes when the browser renders a picture in budget. It tests a much narrower condition than functional conformance.
- An error, timeout or missing harness report counts against the run. A missing or duplicated file prevents the report from being generated. Each result file can resume unstarted IDs. Keep a fresh results directory for a different executable or different measurement configuration.
- The paired count is the intersection of file passes. The report also gives the intersection requiring equal reported subtest counts. Even matching counts cannot guarantee identical subtest identities.

## Why 50,743 IDs can produce more than a million subtests

The selection contains **21,686 functional testharness IDs, 27,375 visual references and 1,682 crash checks**. One JavaScript source can generate multiple URLs, and a [testharness page](https://web-platform-tests.org/writing-tests/testharness.html) can register many named tests. Those subtests can each run multiple assertions. The familiar estimate of roughly two million comes from counting subtests across a wider suite. [Servo’s 2023 overview](https://servo.org/blog/2023/07/20/servo-web-platform-tests/) gives an example of this distinction.

[See the 0.3.1 Linux musl subtest breakdown](../../bench/wpt/0.3.1/SUBTESTS-MUSL.md), including missing reports, equal-count cases, a directory breakdown and the effect of generated encoding tables. A browser that fails before reporting a single subtest still loses the file. The same IDs can yield different subtest totals and matching counts cannot guarantee matching identities.

Run `python3 -B tests/wpt/subtests.py 0.3.1 --musl --check` to reproduce the report from the committed data. For a CPU-specific build, use its version and omit `--musl`.

## Prepare

Use a disposable Linux x86-64 environment. Requirements include Python 3.12 with venv and pip, Node 24, npm, certutil, curl, unzip, iproute2, util-linux, standard headless Chrome libraries, and permission to create private network, mount and PID namespaces. Use a lab location under /var/local or /srv on the Linux filesystem. The examples assume the release executable and upstream checkout from [TESTING.md](../../TESTING.md).

```sh
export TESTROOT=/var/local/crowser-wpt
sudo bash tests/wpt/prepare.sh "$TESTROOT" "$CROWSER" "$UP"
```

The preparer downloads the pinned WPT source and Chrome for Testing headless shell 151.0.7922.108. It checks their SHA-256 values and generates a manifest using WPT’s own tools. The lab copies Blood’s MIT-licensed PNG reader and uses Playwright Core to drive the Chromium control. The Rust executable is invoked directly. The engines run separately.

## Run

Start each command in a separate shell or sequentially. Choose concurrency to fit the machine. Each call uses a new loopback-only network namespace and disposable browser home, runs as an unprivileged user, and uses a private hosts file. The script shadows /mnt, /home and /tmp inside that namespace. Private test domains never require an edit to the host system's DNS or browser profile.

```sh
cd "$TESTROOT"
sudo ./isolate.sh chromium testharness chrome-harness 6
sudo ./isolate.sh candidate testharness rust-harness 6
sudo ./isolate.sh chromium reftest chrome-ref 4
sudo ./isolate.sh candidate reftest rust-ref 4
sudo ./isolate.sh chromium crashtest chrome-crash 2
sudo ./isolate.sh candidate crashtest rust-crash 2
```

The runner uses the normal HTTP, HTTPS and HTTP/2 listeners. WPT’s certificate is trusted only inside the test lab. The WPT server’s Python process has a small TLS shutdown hook for responses delimited by connection close. It sends the TLS end-of-stream alert before closing the underlying transport. Tests, assertions, HTTP payloads and expected outputs are unchanged. The native child process has a 1 GiB address-space budget to limit the impact of pathological test documents.

For a quick check, append the number of files and an optional path prefix. This selects a deterministic SHA-256 sample from the matching paths. Give sample runs different result names. A sample is insufficient input for a full report.

## Report

From the Crowser root run the command below.

```sh
python3 tests/wpt/report.py "$TESTROOT" --out bench/wpt/0.2.2
```

The report records per-directory totals and exports all file outcomes as a gzipped CSV. The original lab's first Chromium runs used the automation library's certificate exception. It did not extend to service workers. To remove this infrastructure difference, the complete secure Chromium groups were repeated with the isolated trust store. Use the following commands to reproduce the replacement policy. The default setup above already installs the trust store.

```sh
(cd "$TESTROOT" && sudo ./isolate.sh chromium testharness verified-harness 3 0 @secure)
(cd "$TESTROOT" && sudo ./isolate.sh chromium reftest verified-ref 2 0 @secure)
python3 tests/wpt/report.py "$TESTROOT" --secure-controls --out bench/wpt/0.2.2
```

This uses every repeated secure result in place of the corresponding first result, regardless of whether it passed or failed. Raw failure messages stay outside the release summary because they contain machine-specific URLs, ports and paths.

## Comparing releases

The archived comparison used the original native release at [628f68c](https://github.com/adybag14-cyber/Crowser/commit/628f68c3ec660c02a4d96867f5c1063e9676b1c0) as candidate and [3785830](https://github.com/adybag14-cyber/Crowser/commit/3785830a95d19d1bd2a96d17263673b02374db8e) as nextbrowser. Copy the latter executable to the lab under that name. Copy [fea22f6](https://github.com/adybag14-cyber/Crowser/commit/fea22f6f1a186e6a2c2cc820e580769ad28c3801) to the lab as finalbrowser for the 0.2.2 measurements. Reuse exactly the same Chromium results. Copy the verified Blood 0.1.1 Linux x64 executable to the same lab under the name blood-browser. Its CLI reads the system bundle, so the Blood run bind-mounts the WPT CA over the Ubuntu certificate bundle in the private mount namespace. The host trust store stays unchanged. The release comparison commands below assume the repeated secure controls described above. Omit the secure flag for a fresh lab using trusted HTTPS from the start.

```sh
(cd "$TESTROOT" && sudo ./isolate.sh blood-browser testharness blood-harness 4)
(cd "$TESTROOT" && sudo ./isolate.sh blood-browser testharness blood-trusted 3 0 @secure)
(cd "$TESTROOT" && sudo ./isolate.sh blood-browser reftest blood-ref 3)
(cd "$TESTROOT" && sudo ./isolate.sh blood-browser crashtest blood-crash 2)
(cd "$TESTROOT" && sudo ./isolate.sh nextbrowser testharness new-harness 6)
(cd "$TESTROOT" && sudo ./isolate.sh nextbrowser reftest new-ref 3)
(cd "$TESTROOT" && sudo ./isolate.sh nextbrowser crashtest new-crash 2)
(cd "$TESTROOT" && sudo ./isolate.sh finalbrowser testharness tip-harness 6)
(cd "$TESTROOT" && sudo ./isolate.sh finalbrowser reftest tip-ref 3)
(cd "$TESTROOT" && sudo ./isolate.sh finalbrowser crashtest tip-crash 2)
python3 tests/wpt/report.py "$TESTROOT" --secure-controls --version 0.2.0 --out bench/wpt/0.2.0
python3 tests/wpt/report.py "$TESTROOT" --secure-controls --version 0.2.1 \
  --binary nextbrowser --prefix new --out bench/wpt/0.2.1
python3 tests/wpt/report.py "$TESTROOT" --secure-controls --version 0.2.2 \
  --binary finalbrowser --prefix tip --out bench/wpt/0.2.2
python3 tests/wpt/report.py "$TESTROOT" --secure-controls --version blood-0.1.1 \
  --binary blood-browser --prefix blood --blood-secure-rerun --out bench/wpt/blood-0.1.1
python3 tests/wpt/compare.py
```

The original Blood run began after HTTP became ready, before HTTPS was listening. The first four secure URLs were refused. The runner now waits for both a verified HTTPS connection and an HTTP/2 connection. The recorded Blood comparison replaces every one of the 1,059 secure harness IDs with the corresponding repeated result. The change is limited to startup readiness. The other runs had no connection refusals at startup. The secure rerun is optional for future runs that use the updated readiness check.

The summary refuses to compare different ID sets or changed Chromium outcomes. The complete inventory hash is pinned in the report program. Only the file totals, pass transitions and category counts are compared across runs. Conformance timing is affected by concurrency and should not be interpreted as a speed test.

## Comparing independent engine builds

Build the revision named by the report with `cargo build --release --locked` and the checked-in native flags. These names identify the d223789 checkpoint. Use the same verified controls and selection as above. Each result file must start empty for a new executable. The driver can resume an interrupted run of that executable.

```sh
cp target/release/crowser "$TESTROOT/independent01"
(cd "$TESTROOT" && sudo ./isolate.sh independent01 testharness ind01-harness 8)
(cd "$TESTROOT" && sudo ./isolate.sh independent01 reftest ind01-ref 5)
(cd "$TESTROOT" && sudo ./isolate.sh independent01 crashtest ind01-crash 2)
python3 tests/wpt/report.py "$TESTROOT" --secure-controls --version 0.3.0-dev \
  --binary independent01 --prefix ind01 --out bench/wpt/0.3.0-dev
python3 tests/wpt/progress.py --version 0.3.0-dev --previous 0.2.2
```

For the next two checkpoints keep the same three commands and concurrency counts. Use these versions, executable names, prefixes and matching output folders. The 0.2.2 baseline stays fixed in the published reports.

| Native source | Version | Executable | Result prefix |
| --- | --- | --- | --- |
| d223789 | 0.3.0-dev | independent01 | ind01 |
| e031853 | 0.3.0-dev.2 | independent02 | ind02 |
| aa66453 | 0.3.0-dev.3 | independent03 | ind03 |
| ef8747c | 0.3.0-dev.5 | independent05 | ind05 |
| 96ee925 | 0.3.0-dev.7 | independent07 | ind07 |
| 2b394c1 | 0.3.0-dev.8 | independent08 | ind08 |
| 88013a9 | 0.3.0-dev.9 | independent09 | ind09 |
| 79dc205 | 0.3.0-dev.11 | independent11 | ind11 |
| 2b105b1 | 0.3.0-dev.12 | independent12 | ind12 |
| 249d7d1 | 0.3.0-dev.13 | independent13 | ind13 |
| 00ca656 | 0.3.0-dev.17 | independent17 | ind17 |
| 1a75c61 | 0.3.0-dev.23 | independent23 | ind23 |
| b4357e7 | 0.3.0-dev.26 | independent26 | ind26 |
| cb76b14 | 0.3.0-dev.33 | independent33 | ind33 |
| 384899b | 0.3.0-dev.40 | independent40 | ind40 |
| b965581 | 0.3.0-dev.49 | independent49 | ind49 |
| b2757cf | 0.3.0-dev.56 | independent56 | ind56 |
| 48c6d55 | 0.3.0-dev.60 | independent60 | ind60 |
| ac3fca4 | 0.3.0-dev.65 | independent65 | ind65 |
| b016285 | 0.3.0-dev.72 | independent72 | ind72 |
| 99d1992 | 0.3.0-dev.79 | independent79 | ind79 |
| 1454fd5 | 0.3.0-dev.85 | independent85 | ind85 |
| bf03ed4 | 0.3.0-dev.90 | independent90 | ind90 |
| 271616b | 0.3.0-dev.98 | independent98 | ind98 |
| 2020986 | 0.3.0-dev.106 | independent106 | ind106 |
| 466a5c8 | 0.3.0-dev.112 | independent112 | ind112 |
| a4e483a | 0.3.0-dev.116 | independent116 | ind116 |
| 6a9031c | 0.3.0-dev.133 | independent133 | ind133 |
| 6942aa0 | 0.3.0-dev.135 | independent135 | ind135 |
| 499fef5 | 0.3.0-rc.7 | independentrc07 | indrc07 |
| 4865f40 | 0.3.0 | independent301 | ind301 |

The dev.5 controller and streaming run uses additional workers to shorten the overall run. This changes scheduling pressure and can affect timeouts. The case list, per-file limits, flags, references and controls are unchanged. The 0.3.0-dev.4 build is used for the separate 360-case protocol matrix.

```sh
(cd "$TESTROOT" && sudo ./isolate.sh independent05 testharness ind05-harness 12)
(cd "$TESTROOT" && sudo ./isolate.sh independent05 reftest ind05-ref 8)
(cd "$TESTROOT" && sudo ./isolate.sh independent05 crashtest ind05-crash 2)
python3 tests/wpt/report.py "$TESTROOT" --secure-controls --version 0.3.0-dev.5 \
  --binary independent05 --prefix ind05 --out bench/wpt/0.3.0-dev.5
python3 tests/wpt/progress.py --version 0.3.0-dev.5 --previous 0.2.2
python3 tests/wpt/history.py --through 0.3.0-dev.5
```

The subsequent e876c6f change to same-document traversal and modal dialogs was checked separately in the debug profile with `./isolate.sh dialog06 testharness dialog-history 2 0 html/browsers/history/` after copying that debug executable into the lab as `dialog06`. Its 144 file outcomes are kept out of the native runs.

The progress report compares the previous Rust result, current Rust result, Blood and Chromium by exact file ID. It verifies the control selection, Chromium binary, per-file outcome and subtest counts before counting gains and losses. Pass `--require-parity` to return a failing status if even one Chromium file pass is missing. A clean result on this selection would still require checking subtest identity and the rest of WPT before making a browser-wide claim.

## Reproducing the native comparisons from dev.98 through 0.3.0

Build [the release source](https://github.com/adybag14-cyber/Crowser/tree/4865f40ccf38f4ac743affdcefbc20fcd239fff4) on Linux x64 with `cargo +1.99.0 build --release --locked`. Use the measurement scripts from main. The table maps each source commit to its binary name and output prefix. Copy the corresponding native binary into the prepared private lab. These runs use 12 functional workers, eight visual workers and three crash workers. The following example compares 0.3.0 with dev.135, assuming the older reports and pinned controls are already present. Use fresh result paths. The shell waits for all three processes.

~~~sh
(
  cd "$TESTROOT" || exit 1
  sudo ./isolate.sh independent301 testharness ind301-harness 12 & a=$!
  sudo ./isolate.sh independent301 reftest ind301-ref 8 & b=$!
  sudo ./isolate.sh independent301 crashtest ind301-crash 3 & c=$!
  status=0
  for worker in "$a" "$b" "$c"; do wait "$worker" || status=1; done
  exit "$status"
) || exit 1
python3 tests/wpt/report.py "$TESTROOT" --secure-controls --version 0.3.0 \
  --binary independent301 --prefix ind301 --out bench/wpt/0.3.0
python3 tests/wpt/progress.py --version 0.3.0 --previous 0.3.0-dev.135
python3 tests/wpt/history.py --through 0.3.0
python3 tests/wpt/progress.py --check-only --require-blood-lead
~~~

The [browser client matrix](../../bench/dev/CONTROLLER.md) uses the upstream automation clients and a separate set of 360 named cases. Directory diagnostics never replace cases in a full run.

## Checking a changed visual result

Both old images in one [vertical writing-mode test](https://github.com/web-platform-tests/wpt/blob/38815ba225aac5315b7a87d3f9e300f48053e2e7/css/css-writing-modes/abs-pos-non-replaced-icb-vlr-003.xht) matched even though neither rendered the required green square. The HTML parser left the CDATA markers around the stylesheet. The old style path ignored the affected rules. The new capture path applies them, exposing a positioning error. The result rightly counts as a failure in 0.2.1. This example does not explain every change.

To inspect those particular pixels locally, run the following in the prepared lab with Pillow installed.

```python
import io
import subprocess
from pathlib import Path
from PIL import Image

files = [
    "css-writing-modes/abs-pos-non-replaced-icb-vlr-003.xht",
    "reference/ref-filled-green-100px-square.xht",
]
for binary in ("./candidate", "./nextbrowser"):
    for name in files:
        url = (Path("suite/css") / name).resolve().as_uri()
        png = subprocess.check_output([binary, "screenshot", url,
                                       "--viewport", "800x600", "--animations", "run"])
        image = Image.open(io.BytesIO(png)).convert("RGB")
        counts = {color: n for n, color in image.getcolors(800 * 600)}
        print(binary, name, counts.get((0, 128, 0), 0), counts.get((255, 0, 0), 0))
```

| Version | Page | Pure green pixels | Pure red pixels |
| --- | --- | ---: | ---: |
| 0.2.0 | Test | 0 | 0 |
| 0.2.0 | Reference | 0 | 0 |
| 0.2.1 | Test | 10,000 | 5,392 |
| 0.2.1 | Reference | 9,900 | 0 |

This local replay is a diagnostic. The original report uses all RGBA bytes from the HTTP run.


## Independent engine goal

The [dev.85 comparison](../../bench/wpt/0.3.0-dev.85/README.md) reached the functional milestone with 15,035 passes, 152 ahead of Blood. Run `python tests/wpt/progress.py --require-functional-lead --check-only` against a complete published comparison. With the pinned Blood 0.1.1 control, 14,884 passes are required. The gate validates the full inventory and never adds later directory results to the total.

The [dev.98 comparison](../../bench/wpt/0.3.0-dev.98/README.md) first cleared both thresholds on a single binary, with 15,123 functional passes and 18,010 visual matches. The additional white-image table shows how the outcome changes under two filters. It counts only nonwhite passes per browser, then independently compares the common set of IDs that had no all-white pass in any browser. These filters leave the main inventory and lead checks unchanged.

Run `python tests/wpt/progress.py --require-blood-lead --check-only` to verify the latest published comparison. Set `--version` and `--previous` explicitly for older comparisons. This requires both file totals to exceed the corresponding Blood control. Ties fail. The command checks the same ID inventory, selection and Chromium control and reports each side's unique passes. Crash checks are counted separately. Use `--require-parity` for the stronger criterion of covering every Chromium pass, including crash tests.

### Directory diagnostics

[Dev.41 WebSockets](../../bench/wpt/diagnostics/0.3.0-dev.41/websockets-testharness/README.md) compares all 712 selected WebSocket IDs. To publish a directory check from a matching checkout, use the full-run controls with the original deadlines. This command checks IDs and harness outcomes and writes a separate report. It never updates the full-suite score.

```sh
python3 tests/wpt/directory.py /var/local/crowser-wpt open41 open41-sockets websockets cc6e123b9adf875744a91614464044d7a4473548 --baseline 0.3.0-dev.33 --profile debug
```

To report several complete directories for the same build, add one or more `--also RUN DIRECTORY KIND` arguments. Each kind is `testharness` or `reftest`. The reporter checks for overlapping directories within each kind and writes a linked index. Each directory retains its own denominator and per-file data.

```sh
python3 tests/wpt/directory.py /var/local/crowser-wpt independent46 native46-syntax html/syntax a98914356b3bbbf1376f8435b7b85a28a322d013 --baseline 0.3.0-dev.40 --profile release --also native46-websockets websockets testharness
```

## Fresh control runs for 0.3.0

Keep the historical controls for all release-to-release comparisons. For a separate fresh comparison, start in the prepared Linux lab with the pinned browsers, suite, certificates and runner. Use new output names for a new measurement. Run Blood to completion, followed by Chrome.

```sh
nice -n 12 ./isolate.sh blood-browser crashtest full030blood-crash 3
nice -n 12 ./isolate.sh blood-browser testharness full030blood-harness 6
nice -n 12 ./isolate.sh blood-browser reftest full030blood-ref 6
bash "$CROWSER_SOURCE/tests/wpt/rerun-chrome.sh"
```

The Chrome helper takes cumulative prefixes in the runner’s deterministic hash order with a new browser process for each batch. It uses 450 crash IDs with two workers, 420 functional IDs with four workers and 245 reference IDs with four workers. The last batch of each group takes the remainder. After an interrupted browser, the runner resumes from the existing JSONL records. It never replaces a recorded result. A partial 876-file crash run with resource errors is excluded from this full rerun. Preserve both logs.

After generating the 0.3.0 fixed-control report, run these commands at the repository root. The first command verifies the inventory and all three executable hashes before writing a fresh paired report. The last two verify the saved data without needing the browser lab. The parity gate fails for any missing Chrome pass, including cases where Crowser leads in total passes.

```sh
python3 tests/wpt/recheck.py --lab /var/local/crowser-wpt --version 0.3.0 --binary independent301
python3 tests/wpt/recheck.py --check --require-blood-lead
python3 tests/wpt/recheck.py --check --require-parity
```

## Three-way CDP timing

Use the same Linux lab and pinned binaries for the additional [CDP timing driver](../../bench/cdp_latency.mjs). Copy it and Blood’s unmodified `tests/lab/png.mjs` into the lab. The browser commands run in the same private network and mount namespaces as the client tests, with loopback enabled, a temporary home and no external route. Run as the lab’s unprivileged account. Chrome is a dedicated headless test shell in this isolated environment. Its full launch flags are stored with the timings.

```sh
./node cdp_latency.mjs ./independent301 ./blood-browser \
  ./chrome-headless-shell-linux64/chrome-headless-shell ./png.mjs \
  ./results/0.3.0-cdp-latency.json 300 12
```

Copy the resulting JSON file into `bench/dev` and run `python3 -B bench/cdp_latency.py 0.3.0`. Add `--check` to verify the checked-in medians, paired intervals, sample counts, browser hashes and report text. These operations use persistent browser processes. The separate CLI repeat measures fresh processes.

The earlier [preflight](../../bench/wpt/preflight-fb2153d/README.md) used a different native executable at fb2153d, internally labeled 0.3.0. Its raw logs begin with `ind300`. The release measurements at 4865f40 use `ind301`. The two runs are independent and no earlier Crowser file outcome is substituted.

## Inspecting individual files

Open [the 0.3.0 file explorer](../../bench/wpt/0.3.0/explore.html) from a local checkout in a browser with gzip DecompressionStream support. All 50,743 IDs are embedded. It works offline. The control selector switches between archived and fresh measurements, while the previous Crowser column always uses dev.135. The directory and path filters update the chart. The outcome selector filters individual rows. White indicates a passing reference pair with both images all white.

After producing both comparison reports, regenerate the page and verify the embedded records with the following commands.

```sh
python3 -B tests/wpt/explorer.py
python3 -B tests/wpt/explorer.py --check
```

## Repeating lost passes

Use a separate output name and run every loss relative to dev.135. The [diagnostic](../../bench/wpt/0.3.0/REGRESSIONS.md) records a second result for each of those files. It never substitutes a passing repeat for a failure in the full run. The script checks the selection, binary and controls, creates a separate temporary directory inside the lab and links the existing runner and fixtures there. Run with the same permissions and namespace support used for the primary tests.

```sh
sudo python3 -B tests/wpt/lost.py --lab "$TESTROOT" --binary independent301 --name losses301
python3 -B tests/wpt/lost.py --check
```

The lab retains the original JSONL under the diagnostic name for each nonempty group. Existing complete results for that name are reused. The checker verifies the exact set of lost files against the two full runs, the saved repeat inventory and the report.

## Linux musl download

### Stable 0.3.1

Install the verified executable in the private lab as `cli-musl031`. Keep the same manifest and browser budgets as in the main comparison. The package report uses the pinned control outcomes from the previous preview. It counts only package outcomes for Crowser. The 32-case diagnostic uses its own result name and never replaces results in the full run.

```sh
python3 -B tests/wpt/release_css.py --lab "$TESTROOT" --binary cli-musl031 --name stable031-css
python3 -B tests/wpt/release_css.py --check
(
  cd "$TESTROOT" || exit 1
  sudo ./isolate.sh cli-musl031 testharness ind031musl-harness 12 & a=$!
  sudo ./isolate.sh cli-musl031 reftest ind031musl-ref 8 & b=$!
  sudo ./isolate.sh cli-musl031 crashtest ind031musl-crash 3 & c=$!
  status=0
  for worker in "$a" "$b" "$c"; do wait "$worker" || status=1; done
  exit "$status"
) || exit 1
python3 -B tests/wpt/download.py --version 0.3.1 --lab "$TESTROOT" --binary cli-musl031 --prefix ind031musl
python3 -B tests/wpt/download.py --version 0.3.1 --check
```

On the Linux musl x64 download the SVG transfer table case missed the 1 GiB address-space and timing budget in both the full run and a separate one-worker attempt. The retry command was `./isolate.sh cli-musl031 crashtest pkg031-crash-repeat 1 0 css/filter-effects/crashtests/fecomponenttransfer-tablevalues-crash.html`. The result remains in the primary denominator.

### Stable 0.3.0

This [separate comparison](../../bench/wpt/0.3.0/MUSL.md) uses the executable extracted from the verified archive for the Linux musl x64 release. Verify the archive and BUILD.json before installing the executable into the lab as `independent301musl`. Keep the native CPU run and the [fresh browser controls](../../bench/wpt/0.3.0/RECHECK.md) intact.

```sh
(
  cd "$TESTROOT" || exit 1
  sudo ./isolate.sh independent301musl testharness ind301musl-harness 12 & a=$!
  sudo ./isolate.sh independent301musl reftest ind301musl-ref 8 & b=$!
  sudo ./isolate.sh independent301musl crashtest ind301musl-crash 3 & c=$!
  status=0
  for worker in "$a" "$b" "$c"; do wait "$worker" || status=1; done
  exit "$status"
) || exit 1
python3 -B tests/wpt/download.py --lab "$TESTROOT"
python3 -B tests/wpt/download.py --check
```

The report generator compares the package and selection hashes against the archived release evidence, validates each raw outcome and matches every ID. The checker reads the saved files offline.

For the missed SVG crash check, a separate single-worker run selected the full path as a prefix with `./isolate.sh independent301musl crashtest pkg301-crash-repeat 1 0 css/filter-effects/crashtests/fecomponenttransfer-tablevalues-crash.html`. The subsequent diagnostic passed the unmodified file through `--html` inside a disposable network namespace with the same 800 × 600 viewport, 6,000 ms browser timeout, running animations and a 30-second external deadline. The 1 GiB and 2 GiB caps applied to the process address space. These diagnostics do not change the file inventory or results.

## Supplementary IndexedDB files

IndexedDB lies outside the historical selection. Generate its separate list from the same upstream tree using the standard exclusion rules. Use an already prepared lab and a candidate with a verified primary WPT report. Run the exact same harness and isolation settings with only the test list changed in a private mount namespace. The following commands run from the Crowser root. Set `VERSION` and `BINARY` to the primary report version and executable name.

```sh
set -eu
mkdir -p "$TESTROOT/js301/manifest-cache"
(
  cd "$TESTROOT/suite"
  ./_venv3/bin/python3 wpt manifest --no-download --no-parallel --rebuild \
    --cache-root ../js301/manifest-cache --tests-root "$PWD" \
    -p ../js301/manifest-indexed.json IndexedDB
)
python3 -B tests/wpt/choose_indexed.py "$TESTROOT/js301/manifest-indexed.json" "$TESTROOT/js301/indexed-list.json"
chmod 644 "$TESTROOT/js301/indexed-list.json"
(
  cd "$TESTROOT"
  echo '1163e7eb10372789711fbb2ffd59702c735990c1d313d0949ea359f57dd244d6  js301/indexed-list.json' | sha256sum -c -
  for engine in "$BINARY" blood-browser chromium; do
    sudo unshare --mount --propagation private bash -ec '
      mount --bind "$PWD/js301/indexed-list.json" "$PWD/list.json"
      exec ./isolate.sh "$1" testharness "$2" 5 0 IndexedDB/
    ' _ "$engine" "indexed-$engine"
  done
)
python3 -B tests/wpt/indexed_report.py --version "$VERSION" --lab "$TESTROOT" \
  --binary "$BINARY" --runs "indexed-$BINARY" indexed-blood-browser indexed-chromium
python3 -B tests/wpt/indexed_report.py --version "$VERSION" --check
```

The raw comparison includes the subtest counts, outcome and elapsed milliseconds for all 829 files. A higher total and full coverage of each control's passes are distinct checks. Use `--require-blood-lead` or `--require-parity` respectively. The latter requires passing every file that either control passed.

## Passing the same files

`same_files.py` uses the validated second runs in each version's `recheck.csv.gz` to compare each control and their union against Crowser. It rejects any change to the control outcome for a file. The aggregate lead and per-file coverage can differ when each browser has passes the other misses.

```sh
python3 -B tests/wpt/same_files.py --version 0.3.1-dev.7 --previous 0.3.1-dev.6
python3 -B tests/wpt/same_files.py --version 0.3.1-dev.7 --previous 0.3.1-dev.6 --check
```

Add `--require-coverage blood`, `--require-coverage chrome` or `--require-coverage either` to check whether Crowser passed every file that passed in the specified control or union. Each comparison includes all three groups.

## Corner shape pixel audit

This diagnostic checks the 113 corner-shape pairs that used to produce two blank images. Use the prepared Linux lab and the exact executable hashes in the two WPT reports. The diagnostic serves only the local checkout. The UI output and reference pixels are counted separately whether the images match or differ.

```sh
set -eu
mkdir -p "$TESTROOT/js301/runner"
cp tests/wpt/corner_pixels.mjs bench/js/transport.mjs "$TESTROOT/js301/runner/"
(
  cd "$TESTROOT"
  for number in 07 08; do
    sudo unshare --mount --net --pid --fork --mount-proc bash -ec '
      test "$BASHPID" -eq 1
      mount --make-rprivate /
      for p in /mnt /home /tmp /run/user; do
        if test -d "$p"; then mount -t tmpfs -o size=768m,mode=1777 tmpfs "$p"; fi
      done
      ip link set lo up
      ulimit -c 0
      exec setpriv --reuid=nobody --regid=nogroup --clear-groups --no-new-privs env -i \
        PATH="$PWD:/usr/bin:/bin" HOME=/tmp TMPDIR=/tmp LANG=C.UTF-8 ./node \
        js301/runner/corner_pixels.mjs "./independentjs$1"
    ' _ "$number" > "js301/corner16native$number.log"
  done
)
python3 -B tests/wpt/corner_report.py --lab "$TESTROOT"
python3 -B tests/wpt/corner_report.py --check
```

For the first build with contour painting, include `10` alongside `07 08` in the diagnostic loop, then append `--latest 10` to both report commands. Use 07, 08, 10 and 12 and pass `--latest 12` to compare the later clipping fixes as well. Each release is matched to its own binary and unchanged full WPT report.

## IndexedDB repeat checks

For dev.12 the first run timed out on seven previously passing variants. Repeat both complete groups with the same IndexedDB manifest mount as above. Use two workers and run one group at a time. With `BINARY=independentjs12` and `VERSION=0.3.1-dev.12`, run the following inside the mounted lab.

```sh
./isolate.sh "$BINARY" testharness idb12multi 2 0 IndexedDB/idbindex-multientry
./isolate.sh "$BINARY" testharness idb12small 2 0 IndexedDB/interleaved-cursors-small
```

After generating the primary and supplemental reports, run from the repository root.

```sh
python3 -B tests/wpt/indexed_repeat.py --version "$VERSION" --lab "$TESTROOT" --binary "$BINARY" --workers 2 \
  --group idb12multi IndexedDB/idbindex-multientry --group idb12small IndexedDB/interleaved-cursors-small
python3 -B tests/wpt/indexed_repeat.py --version "$VERSION" --check
```

## Coverage since 0.3.0

The sprint comparison reads the committed inventories for the release and every numbered development build through the specified number. It checks identical file IDs and the same Blood and Chrome outcomes before summarizing gains, losses, visible matches and misses common to both controls. The compressed CSV keeps every remaining reference miss, both Crowser endpoint results and how many builds passed the file.

Run from the repository root. Replace 16 with an earlier complete build number to compare another endpoint. Dev.15 stopped at the portable CLI regression before its full run.

```sh
python3 -B tests/wpt/sprint.py --through 16 --preview
python3 -B tests/wpt/sprint.py --through 16
python3 -B tests/wpt/sprint.py --through 16 --check
```

The first command only prints the result. The second writes `SPRINT.md` and `missing.csv.gz` beside the latest full report. The third verifies both files from the underlying runs. A file passing on an earlier build still counts as a miss if it failed at the endpoint. Separate retries are excluded.

## Offline explorer for the full Chrome inventory

Use two verified full comparison folders from the same run. Each must contain the original `comparison.json` and `urls.csv.gz` generated by `dashboard_compare.py`. For example, with the working directory at the repository root, run the following after both comparisons have passed their checks.

```bash
base=dist/wpt-local-5112853464612864
python3 -B tests/wpt/dashboard_explorer.py "$base/full-m28" "$base/full-m79"
python3 -B tests/wpt/dashboard_explorer.py "$base/full-m28" "$base/full-m79" --check
```

Open `full-m79/explorer.html` locally in a browser with gzip stream support. The page embeds all seven groups and requires no server. The generator compares the reference results and URL identities before building the page. Check mode independently rebuilds the payload and compares it to the decompressed data. Use `--output` for a fresh destination when updating the template.

The URL and named-subtest views have different denominators. Row details show how many named checks a browser reported, matched, passed and missed. Selecting **Exclude all-white passes** keeps the original URLs and removes credit for all-white local reference images. Some tests legitimately expect white. Chrome has no equivalent image flag in this dataset. CSV export preserves both original page results and the selected filter’s pass flags. This tool never changes the runner or its measurements.

### Compare individual complete groups

The changes report still requires all seven groups by default. To measure the same complete groups on two different builds, pass an explicit list to `dashboard_changes.py` after each input comparison has passed verification. A full earlier report and a later partial report may be used together. Both must contain all the requested groups from the pinned inventory and the same control data.

```sh
python3 -B tests/wpt/dashboard_changes.py --lab "$lab" --earlier "$prior" --later "$recent" --output "$changes" --groups testharness test262
python3 -B tests/wpt/dashboard_changes.py --lab "$lab" --earlier "$prior" --later "$recent" --output "$changes" --groups testharness test262 --check
```

The result states its scope. A partial comparison cannot establish a new whole-suite result. The normalizer, URL list, per-test score and exact name checks remain unchanged.

## All named results for a release

First validate the seven groups with `dashboard_compare.py --check` using the [pinned inventory](../../bench/wpt/dashboard/README.md). The named report reopens the Chrome database in read-only mode, verifies the two browser archives, checks every URL against the CSV and rebuilds all three sets of names from the merged outcomes. The comparison uses exact strings and a one-based occurrence within each URL. Missing results are JSON nulls. Extra local checks stay in the archive without changing the denominator.

```sh
python3 -B tests/wpt/test_dashboard_subtests.py
python3 -B tests/wpt/dashboard_subtests.py export --lab "$lab" "$current"
python3 -B tests/wpt/dashboard_subtests.py export --lab "$lab" "$current" --check
python3 -B tests/wpt/dashboard_subtests.py search "$current/subtests.jsonl.gz" 'font-style' --limit 5
python3 -B tests/wpt/dashboard_explorer.py "$prior" "$current" --subtests
python3 -B tests/wpt/dashboard_explorer.py "$prior" "$current" --subtests --check
```

For a change of Blood versions, pass `--changed-blood` to both explorer commands. This keeps the Chrome checks fixed and uses the current Blood values. The [release comparison script](dashboard_delta.py) verifies the complete CSV and named archives without needing the original lab. It also lists each new and lost URL pass and writes every named pass change with the earlier, later and control outcomes to `changed-names.jsonl.gz`.

```sh
python3 -B tests/wpt/dashboard_delta.py "$prior" "$current"
python3 -B tests/wpt/dashboard_delta.py "$prior" "$current" --check
```

Open `explorer.html` and choose **Load subtest names** to read the matching `subtests.jsonl.gz`. The browser verifies the compressed digest and uses offsets to open individual URLs. It does not send the data to a server. If you want a single larger HTML file, replace `--subtests` with `--embed-names --output "$current/standalone.html"` in both explorer commands.
