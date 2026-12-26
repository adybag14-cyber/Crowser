# Web Platform Tests comparison

This lab pairs complete files by ID on Linux. It uses the testharness, reftest and crashtest entries from the same directory and exclusion list as [Blood Browser's WPT selection](https://github.com/context-dot-dev/blood-browser/blob/7930f96fe879378198cea02b83ea434246986418/tests/lab/wpt.json). The list is pinned at [WPT 38815ba2](https://github.com/web-platform-tests/wpt/tree/38815ba225aac5315b7a87d3f9e300f48053e2e7). Testdriver, tentative, shadow-realm, HTTP/3 and the explicit upstream skip directories are excluded. The script generates the inventory without inspecting outcomes.

- A harness file passes only with an OK status and at least one subtest, all passing. A partial file is a non-pass. The vendor hook records counts and a few diagnostics. It uses the same 5-second ordinary and 20-second long harness settings for both browsers.
- A reftest compares each browser to its own references, using decoded RGBA values, match/mismatch rules and manifest fuzz tolerances. Plain white results are flagged separately. They can agree even when nothing useful was drawn.
- A crash test passes when the browser renders a picture in budget. It tests a much narrower condition than functional conformance.
- An error, timeout or missing harness report counts against the run. A missing or duplicated file prevents the report from being generated. Each result file can resume unstarted IDs. Keep a fresh results directory for a different executable or different measurement configuration.
- The paired count is the intersection of file passes. The report also gives the intersection requiring equal reported subtest counts. Even matching counts cannot guarantee identical subtest identities.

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
python3 tests/wpt/report.py "$TESTROOT" --out bench/wpt
```

The report records per-directory totals and exports all file outcomes as a gzipped CSV. The original lab's first Chromium runs used the automation library's certificate exception. It did not extend to service workers. To remove this infrastructure difference, the complete secure Chromium groups were repeated with the isolated trust store. Use the following commands to reproduce the replacement policy. The default setup above already installs the trust store.

```sh
(cd "$TESTROOT" && sudo ./isolate.sh chromium testharness verified-harness 3 0 @secure)
(cd "$TESTROOT" && sudo ./isolate.sh chromium reftest verified-ref 2 0 @secure)
python3 tests/wpt/report.py "$TESTROOT" --secure-controls --out bench/wpt
```

This uses every repeated secure result in place of the corresponding first result, regardless of whether it passed or failed. Raw failure messages stay outside the release summary because they contain machine-specific URLs, ports and paths.
