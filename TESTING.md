# Building and testing

The [0.3.4 full WPT comparison](https://github.com/adybag14-cyber/Crowser/tree/main/bench/wpt/0.3.4) uses every URL in the [pinned Chrome run](bench/wpt/dashboard/README.md). See [individual named subtests](https://github.com/adybag14-cyber/Crowser/blob/main/bench/wpt/0.3.4/SUBTESTS.md) for per-browser outcomes and the [instructions](tests/wpt/README.md#all-named-results-for-a-release) to verify the archive. The earlier directory-based WPT selection remains available for historical comparisons.

Run commands from the root of the checkout unless a subshell changes directories. The comparison targets Linux x86-64 because both programs are available on that platform. The CLI and browser servers do not need the comparison dependencies.

## Build and offline tests

Use a recent native compiler, linker, make, Git, curl and Rust 1.99. Run with fewer Cargo jobs on memory-constrained machines. The final fat-LTO link is single-threaded.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -j 2
cargo build --locked --release -j 2
export CROWSER="$(pwd)/target/release/crowser"
python3 tests/automation.py "$CROWSER"
python3 -B tests/stylesheet_imports.py "$CROWSER"
python3 -B tests/stylesheet_origins.py "$CROWSER"
python3 -B tests/indexed_db.py "$CROWSER"
```

The Rust tests launch the compiled binary and check DOM changes, timers, forms, metadata, nested extraction, link resolution, Markdown, CSV, screenshots, PDF structure, batch order and failure codes. The Python script uses loopback fixtures, a test-only bearer token and a simulated compatible API endpoint. It needs no model account.

## 0.3.1 stable verification

Start with the commands above. Use Rust 1.99, the locked dependencies and the release commit. Test the browser and the Web, DOM, layout and style component libraries separately. Verify the packaged executables with their matching version, commit and archive checksums before executing them.

```sh
cargo test --locked -p catpaw-web -p catpaw-dom -p catpaw-layout -p catpaw-style --lib
python3 -B packaging/verify.py "$DOWNLOADS" "$(git rev-list -n 1 v0.3.1)" --version 0.3.1
python3 -B packaging/check_upload.py "$DOWNLOADS" "$(git rev-list -n 1 v0.3.1)" --version 0.3.1
node bench/js/portable_check.mjs bench/js/0.3.1/portable-windows-x64.json bench/js/0.3.1/portable-linux-musl-x64.json
python3 -B tests/wpt/release_css.py --check
```

The first packaging command reads per-archive checksum sidecars from Actions. The second checks the ten verified archives and combined SHA256SUMS against the published release. The two portable JavaScript records are used by the last two checks. [Release results](bench/js/0.3.1/PORTABLE.md) and [test origins](tests/wpt/README.md) give the scope of these checks.

## 0.3.0 release verification

Use the same native Linux x64 executable for WPT, extraction, the controller matrix and timing. Record its checksum before running the tests. These additional integration suites serve their own local documents.

```sh
sha256sum "$CROWSER"
for suite in frame_policy frame_sandbox frame_order popup_groups document_refresh navigation_transitions \
    module_fetch module_preload resource_policy worker_imports stylesheet_origins cors_redirects \
    fetch_response http_cache http_wire cli_reads canvas_origins parser_render text_tracks \
    event_source live_events service_workers encoding automation
do
    python3 -B "tests/$suite.py" "$CROWSER" || exit 1
done
node tests/cdp_remote.mjs "$CROWSER"
```

Use [the WPT lab](tests/wpt/README.md) to recreate the anchored manifest, origin setup and controls. Run the client matrix once with the default options and separately with `--allow-local-files` in a disposable environment. Keep the two results distinct. The CLI and HTTP repeat uses 100 and 1,000 measurement pairs per job after four warmups. The persistent browser comparison uses 12 warmups and 300 rounds in balanced order. Portable builds use the same release profile with generic CPU targets. See the [archive checks](packaging/README.md).

### Linux release downloads

Run `packaging/verify.py` on the ten downloads with their original checksum sidecars. Keep each extracted Linux x64 executable in a separate directory. Use the same lab, Python environment, Blood binary and loopback setup for both. The 0.3.0 trials run inside private Linux mount and network namespaces with glibc 2.35 and loopback enabled. The libc6 package came from the signed Ubuntu jammy-updates index. Its version is 2.35-0ubuntu3.20 and its SHA-256 is `14ab238f55befd2808dad0a9b6ac1b2de5217fcd0ec9ea437b46c78de7bcf0c5`. The host retained its original glibc 2.31 for the native run.

```sh
for platform in linux-x64 linux-musl-x64
do
    python3 -B bench/compare.py "$BLOOD" "$LAB/crowser-0.3.0-$platform/crowser" \
        --runs 100 --warmup 4 --output "bench/dev/0.3.0-$platform.json" || exit 1
done
python3 -B bench/dev/portable.py 0.3.0 --archives "$DOWNLOADS"
python3 -B bench/dev/portable.py 0.3.0 --check
```

The generator reads the checksum manifest, two BUILD.json records and binaries from the archives. It ties both trial binaries to the WPT source revision and verifies the same 26 jobs, case ordering, normalized output digests, confidence intervals and winners. The second command verifies the saved results without requiring the downloads. Supply `--archives` with `--check` to recheck their bytes as well.

## Client libraries

The following setup keeps Node modules and the Python environment outside the repository. Use Python 3.12 and Node 24. No Chrome or driver download is needed.

```sh
export LAB="$(mktemp -d)"
export ROOT="$PWD"
python3 -m venv "$LAB/env"
. "$LAB/env/bin/activate"
python -m pip install selenium==4.55.0 websocket-client==1.9.2 pillow==13.0.0 pypdf==7.4.2
npm install --prefix "$LAB" --ignore-scripts --no-audit --no-fund \
  playwright-core@1.66.1 puppeteer-core@26.3.0 ws@8.23.4 \
  @modelcontextprotocol/sdk@1.32.3 @modelcontextprotocol/client@2.6.0 ajv@8 zod@4
(cd "$LAB" && node "$ROOT/tests/clients.mjs" "$CROWSER")
node tests/cdp_remote.mjs "$CROWSER"
python tests/selenium_client.py "$CROWSER"
```

The JavaScript test opens an ephemeral loopback fixture and starts one server per mode. Pass `playwright`, `puppeteer` or `mcp` after the binary path to select a single client. The Selenium check also connects to the session’s BiDi WebSocket.

## Upstream source and release reference

The source tests and the official binary have separate identities. Use the exact snapshot and the Linux x64 release below. The archive digest was recorded from the upstream release’s SHA256SUMS.

```sh
export UP="$LAB/blood-browser-src"
git clone https://github.com/context-dot-dev/blood-browser.git "$UP"
git -C "$UP" checkout --detach 7930f96fe879378198cea02b83ea434246986418
curl -fL -o "$LAB/blood-browser.gz" \
  https://github.com/context-dot-dev/blood-browser/releases/download/v0.1.1/blood-browser-linux-x64.gz
echo "0456b8a9be60a4f03fc6be2628e568885d238a7a9d7c631fa8f5a024e8e0bf03  $LAB/blood-browser.gz" | sha256sum -c -
gzip -dc "$LAB/blood-browser.gz" > "$LAB/blood-browser"
chmod +x "$LAB/blood-browser"
export BLOOD="$LAB/blood-browser"
"$BLOOD" version
```

## Compatibility

Run these separately. The stress and protocol suites exercise features with known differences and can return nonzero. See [COVERAGE.md](COVERAGE.md) for scope. The HTTP test intentionally stops and restarts workers belonging to its own temporary server.

```sh
python tests/extract_corpus.py "$CROWSER" "$UP/tests/extract/cases.jsonl" \
  --other "$BLOOD" --diff "$LAB/extraction-differences.jsonl"
python "$UP/tests/service/check.py" "$CROWSER"
python "$UP/tests/mcp/rpc.py" "$CROWSER"
python "$UP/tests/agent/scripts.py" "$CROWSER"
cp "$UP/tests/mcp/client.mjs" "$LAB/client.mjs"
cp "$UP/tests/mcp/transport.py" "$LAB/transport.py"
node "$LAB/client.mjs" "$CROWSER"
python3 -B "$LAB/transport.py" "$CROWSER"
node "$UP/tests/smoke/smoke.mjs" "$CROWSER" --js
cp -R "$UP/tests/cdp" "$LAB/cdp"
mkdir -p "$LAB/lab"
cp "$UP/tests/lab/png.mjs" "$LAB/lab/png.mjs"
python tests/cdp_matrix.py "$BLOOD" "$LAB/cdp" --out "$LAB/blood-cdp.json"
python tests/cdp_matrix.py "$CROWSER" "$LAB/cdp" --out "$LAB/cdp.json"
python bench/protocols.py "$LAB/blood-cdp.json" "$LAB/cdp.json"
```

Each matrix invocation returns exit code 1 if any cases fail. Both reports must contain all 360 cases before merging. Test groups use the upstream runner's connect mode, four requested jobs and an eight-second case timeout. The driver limits client memory and retries smaller groups when a runner cannot produce its report. A case that still hits a client limit in isolation is marked as a failure with the reason.

The extraction replay uses the CLI with scripts off and the corpus base URL. It reports exact agreement with the release separately from the expectations for the upstream component. It does not run Blood’s Markdown round-trip or fuzz harness.

## Performance

Stop other builds and suites before timing. Run the same two executables in the same Linux environment. Keep the Python environment above active. The comparison driver starts its own short-lived loopback servers. A mismatch or failed job is listed as excluded and makes the driver exit unsuccessfully.

```sh
python bench/compare.py "$BLOOD" "$CROWSER" --runs 100 --warmup 4
python bench/report.py
```

The report generator checks all jobs and normalized outputs against the original 0.1.0 and corresponding 0.2.1 trials. The samples in [history](bench/history) include the earlier 0.2.0 native trial. The [previous reports](https://github.com/adybag14-cyber/Crowser/tree/2d67f810329b26aaaf633a0be989cf7db64f2bc5/bench) record the initial native, glibc and musl tests. To regenerate the 0.2.1 baseline, check out [38ffadf](https://github.com/adybag14-cyber/Crowser/commit/38ffadf50e2482b1cfd59c4de9be58a53d462fc3) and use the same driver with `--runs 100 --warmup 4` and the appropriate output filename under bench/history.

To repeat the higher sample count on the native build, use the same inputs and four warm-up pairs. Run the native and release builds sequentially. The report checks both native binary digests against the first run.

```sh
python bench/compare.py "$BLOOD" "$CROWSER" --runs 1000 --warmup 4 --output bench/replication.json
python bench/report.py --replication
```

See [the generated report](bench/RESULTS.md) for the run host, units, uncertainty, equality checks and exclusions. Rebuild with the requested profile on the machine being measured. Any build using overridden Rust flags or a different profile is a different experiment.

## Portable archives and Web Platform Tests

See [release packaging](packaging/README.md) for native checks and binary verification and [the WPT lab](tests/wpt/README.md) for the pinned Chromium comparison.

To repeat the distributed binary benchmark, unpack the Linux musl x64 release to the lab directory and use the same Python environment and reference program as above.

```sh
python bench/compare.py "$BLOOD" "$LAB/crowser-0.2.2-linux-musl-x64/crowser" \
  --runs 100 --warmup 4 --output bench/portable.json
python bench/report.py --portable
```

The [Linux glibc run](bench/GNU.md) used the same script and the unmodified Linux x64 GNU archive. On an Ubuntu 22.04 installation with Python 3.12, use the commands below.

```sh
python bench/compare.py "$BLOOD" "$LAB/crowser-0.2.2-linux-x64/crowser" \
  --runs 100 --warmup 4 --output bench/gnu.json
python bench/report.py --gnu
```

For the recorded run, both programs ran as the same unprivileged user with only loopback networking in a fresh [Ubuntu Base 22.04.5 amd64](https://cdimage.ubuntu.com/ubuntu-base/releases/22.04/release/) filesystem under WSL2. The root image digest was `242cd8898b33ea806ef5f13b1076ed7c76f9f989d18384452f7166692438ff1a`, verified against the signed Ubuntu manifest. The existing Python 3.12 environment and its OpenSSL 1.1 libraries were copied in for the Python driver. The two browser processes used the base image's glibc 2.35. The other trials ran in Ubuntu 20.04. Compare browser ratios within each experiment, as the environment and host load differ.

Use the pinned WPT checkout to verify glyph bounds, font blocking, relative imports and fallback behaviour.

```sh
python tests/fonts.py "$CROWSER" "$TESTROOT/suite"
```

### Installed typefaces and language coverage

[PR #1](https://github.com/adybag14-cyber/Crowser/pull/1) reported missing Chinese text in screenshots on Apple Silicon. The two different characters 中 and 文 used to produce identical images. On a machine with a Chinese font, run the following checks with Pillow, the pinned WPT checkout and Node 22 or newer.

```sh
python3 tests/fonts.py "$CROWSER" "$TESTROOT/suite" --require-han
node tests/font_capture.mjs "$CROWSER" "$TESTROOT/captures"
```

Use a fresh output directory. The first check covers CSS fonts loaded, unavailable and blocked. The second uses a local fixture server, the default live DevTools viewport, an expanded capture, a clip and MCP over standard input. It checks extracted text as well as image differences. The live page has no web fonts or media.

The optional `CROWSER_FONT_DIR` process setting replaces the platform font roots with an OS path list of trusted absolute directories. An empty value disables installed fallback. Keep document font files outside those directories. On a minimal host, include the appropriate local script fonts. No fonts are fetched by the fallback code. Restart the process to pick up changes.

For broader checks, extract [CLDR 49.1 characters](https://www.npmjs.com/package/cldr-misc-full/v/49.1.0) and obtain the [CLDR 49 delta](https://unicode.org/Public/cldr/49/cldr-exemplars-delta-49.zip) and [Unicode 17 data](https://www.unicode.org/Public/17.0.0/ucd/). The UCD directory needs UnicodeData.txt and Scripts.txt. Pass the main directory, the UCD directory, a fresh output directory and optionally the release ZIP.

```sh
python3 tests/font_locales.py "$CROWSER" "$CLDR/main" "$UCD" results-on --delta "$DELTA"
python3 tests/font_locales.py "$CROWSER" "$CLDR/main" "$UCD" results-off --delta "$DELTA" --block
```

The language check renders each unique primary exemplar letter at least once and a sample of up to six per locale with its language tag. It flags blank ink and exact matches to missing and replacement glyph controls. `--catalog DIRECTORY` may be repeated to inventory available faces with fontTools, including the bundled DejaVu directory. Use the exact fonts supplied to the browser. The main and supplemental sets contain two neutral records with no letters. Combining marks in isolation, contextual substitution, writing direction and linguistic correctness need separate tests. Do not treat a count of painted letters as proof of complete support for a language.

## Development benchmark repeat

Build aa66453 in a separate checkout with its native release configuration to repeat the 0.3.0-dev.3 timings. Use the locked Linux executable from that source for both trials. Keep both program paths absolute. Use the same versions of Pillow and pypdf as above.

```sh
python bench/compare.py "$BLOOD" "$CROWSER" --runs 100 --warmup 4 --output bench/dev/0.3.0-dev.3.json
python bench/compare.py "$BLOOD" "$CROWSER" --runs 1000 --warmup 4 --output bench/dev/0.3.0-dev.3-repeat.json
python bench/dev/report.py 0.3.0-dev.3
python bench/dev/report.py 0.3.0-dev.3 --repeat
```

The report generator validates each output digest against the original release jobs. When WPT data is present it also checks that the binary SHA-256 matches the one used in the corresponding WPT report. Use a separate output directory for measurements with another binary.

### Engine follow-up checks

Use the test files from the same commit as the executable. Later checks cover functionality missing from older previews.

```sh
python3 tests/http_cache.py "$CROWSER"
python3 tests/frame_order.py "$CROWSER"
python3 tests/service_workers.py "$CROWSER"
python3 tests/cors_redirects.py "$CROWSER"
python3 tests/text_tracks.py "$CROWSER"
python3 tests/paint_assets.py "$CROWSER"
python3 tests/wpt/test_goal.py
```

The cache test uses a loopback HTTP origin, counts actual requests and verifies response bytes after reuse, bypass, invalidation and a conditional 304. The paint checks require Pillow and sample output pixels for backgrounds, transforms, SVG, masks and clips.

The service worker test checks a port transferred to the worker and back with an already queued message. It also checks that a modified typed array is returned with the same port in both the graph and event list. Rust integration tests cover transfers into frames and dedicated workers, failed graph serialization, stream locking, and error data cloning.

The redirect test uses two loopback servers to verify access checks on every redirect, including manual redirects, synchronous XHR and requests with credentials. It checks the paths the destination actually received. The text track test serves two caption resources and an invalid response. It verifies the cue contents, the live list, the events after source replacement and the original request count.

### WebSockets from dev.41

The secure loopback check uses Node 24, the ws package from the client setup and OpenSSL on PATH. It generates an ephemeral test authority and removes it at exit. The check requires a failed connection without the test authority. It checks text and binary messages, the closing handshake, cookie delivery, protocol selection, a denied CONNECT and HTTP/1.1 fallback.

```sh
(cd "$LAB" && node "$ROOT/tests/websocket_h2.mjs" "$CROWSER")
```

## Native dev.40 and dev.46 follow-ups

Use the same Linux host, absolute executable paths and benchmark dependencies for both binaries. Run in a scratch checkout with no previous timing files for the trial being generated. Keep the published dev.40 repeat available for the follow-up digest check. The binary under test for dev.40 came from 384899b. For dev.46 it came from a989143. Use the current measurement scripts on main.

```sh
python bench/compare.py "$BLOOD" "$CROWSER46" --runs 100 --warmup 4 --output bench/dev/0.3.0-dev.46.json
python bench/dev/report.py 0.3.0-dev.46
python bench/dev/confirm_html.py "$BLOOD" "$CROWSER46" 0.3.0-dev.46
python bench/dev/confirm_jobs.py "$BLOOD" "$CROWSER46" 0.3.0-dev.46
```

The first confirmation tests the only inconclusive comparable job from the dev.40 repeat. The second checks every job left inconclusive by the new 100-pair trial and reuses the first confirmation if present in that set. These follow-ups deliberately select jobs, so report their intervals individually. Different hosts may select different jobs. Both PDF jobs remain unranked until the documents agree.

## Frame, media and URL checks for dev.85

Use the built executable, the checkout and a local copy of the pinned WPT suite described in [the lab guide](tests/wpt/README.md). These loopback tests run independently of the WPT score.

```sh
for case in frame_policy frame_order frame_sandbox popup_groups document_refresh encoding module_fetch parser_render canvas_origins text_tracks event_source; do
    python3 "tests/$case.py" "$CROWSER" || exit 1
done
python3 tests/media_playback.py "$CROWSER" "$TESTROOT/suite"
python3 tests/wpt/test_goal.py
```

The popup checks exercise ordinary, strict, parameterized, malformed and repeated opener policies across two ports. The refresh checks cover a policy change after insertion and the headers actually received before and after a redirect. The encoding check distinguishes the original hyperlink from the result of assigning the search component.

For timings with the native executable from 1454fd5, use a fresh output path in a scratch checkout. Finish concurrent WPT and compiler work before timing. The report verifies the job inventory and comparable outputs against the earlier trials. It also compares the executable digest when the complete WPT summary is present.

```sh
python bench/compare.py "$BLOOD" "$CROWSER" --runs 100 --warmup 4 --output bench/dev/0.3.0-dev.85.json
python bench/dev/report.py 0.3.0-dev.85
python bench/compare.py "$BLOOD" "$CROWSER" --runs 1000 --warmup 4 --output bench/dev/0.3.0-dev.85-repeat.json
python bench/dev/report.py 0.3.0-dev.85 --repeat
```

## Dev.116 native verification

The [full report](bench/wpt/0.3.0-dev.116/README.md), [client matrix](bench/dev/CONTROLLER.md) and [speed trials](bench/dev/0.3.0-dev.116-repeat.md) use a single Linux x64 executable from a4e483a. Its SHA-256 is `78b4128edb62db37d51a000ee712e43ed96a4cb870fcc02f0ac61be6209e8aab`. The [lab instructions](tests/wpt/README.md) describe how to produce raw WPT results. Run these checks on a checkout with the published samples. The final command returns a nonzero status until Crowser covers every Chromium pass.

~~~sh
python3 tests/wpt/test_goal.py
python3 tests/wpt/progress.py --check-only --require-blood-lead
python3 bench/dev/report.py 0.3.0-dev.116
python3 bench/dev/report.py 0.3.0-dev.116 --repeat
python3 tests/wpt/progress.py --check-only --require-parity
~~~

For a new timing run, use the dev.85 comparison and report commands above with the matching version string in place of `0.3.0-dev.85`. Dev.98 and dev.116 were each measured with 100 and 1,000 pairs per job and four warmups. Both retained the same Blood control and all 26 jobs. Start from unused output paths in a scratch checkout. Timings for the portable archives would require separate results.

## Dev.133 native verification

The [WPT comparison](bench/wpt/0.3.0-dev.133/README.md), [automation results](bench/dev/0.3.0-dev.133-protocol.json) and [timing repeat](bench/dev/0.3.0-dev.133-repeat.md) use Linux x64 commit 6a9031c and executable SHA-256 `67f5b4f0d6bc45d25a3b0507b7a0145469d5da2880d9ddec3dbae85f51239095`. See the [WPT lab commands](tests/wpt/README.md#reproducing-the-native-comparisons-from-dev98-through-dev135) for the pinned selection and the matching build commands. Use fresh output paths when measuring. To check the stored results from the project root, run the following commands.

~~~sh
python3 tests/wpt/test_goal.py
python3 tests/wpt/progress.py --check-only --require-functional-lead
python3 tests/wpt/progress.py --check-only --require-blood-lead
python3 bench/dev/report.py 0.3.0-dev.133
python3 bench/dev/report.py 0.3.0-dev.133 --repeat
python3 tests/wpt/progress.py --check-only --require-parity
~~~

The parity check fails until every Chromium pass on this selection is covered, including files that do not affect the net lead over Blood. All 1,682 crash checks reached capture within budget in this run. The separate upstream deep recursion checks remain open.

The direct wire test now exercises failed and successful requests, restricted and released object handles, permission revocation, region and touch settings, and recovery from offline mode. The client integration uses the local WebSocket fixture to check text and binary traffic without another CDP command. It also covers clicks during self-posting message traffic and virtual clipboard isolation across Playwright contexts.

## Dev.135 native verification

Run the dev.133 verification commands above with version `0.3.0-dev.135`. The native WPT, client and timing executable has SHA-256 `b0c99a0198a9afaeeabef4c536e7f4ae5f0787f674eb05302bb625b60bc4ad8f`. It was compiled from 6942aa0 using the same Rust 1.99.0 toolchain and CPU-specific settings as dev.133.

The dev.134 directory results remain available for diagnostics. That candidate failed the upstream depth test during native parsing. It was excluded from release and full WPT history. Dev.135 also checks nested dynamic scripts and regular expressions. The native and musl Linux x64 executables both passed 45/49 upstream smoke checks. All five depth modes completed without a timeout or stack overflow. The screenshot succeeded. Four checks still reported TypeError during cross-frame calls in CLI evaluation, HTTP, WebDriver and CDP.

## Second timing trial

The [repeat](bench/dev/0.3.0-recheck.md) uses the same binaries, 26 CLI and HTTP jobs, 1,000 pairs per job and four warmups. Run `bench/compare.py` with these settings and write `bench/dev/0.3.0-recheck.json`. Repeat [the DevTools procedure](tests/wpt/README.md#three-way-cdp-timing) under a separate label for 300 rounds and 12 warmups. Copy the results to `bench/dev/0.3.0-cdp-recheck.json`. Generate the comparison with `python3 -B bench/dev/timing_recheck.py` and add `--check` to validate the saved report. Keep the original timing files for comparison.

### Unicode script inventory

The optional `python3 tests/font_scripts.py "$CROWSER" "$UCD" results-scripts --catalog "$HOST_FONTS" --catalog "$BUNDLED_FONTS"` check uses the same Unicode 17 files as the [CLDR language test](#installed-typefaces-and-language-coverage) plus Pillow and fontTools. Each directory must match a font directory available to the executable. Point `CROWSER_FONT_DIR` to the relevant installed font paths before starting the process. Include the bundled DejaVu files in the catalog. Direct mappings are the union of the available Unicode character maps. The test samples up to six mapped and six unmapped letters from every script category with assigned letters, including scripts outside CLDR’s primary repertoires. It compares the pixels to control shapes and repeats with page fonts blocked. The CSV keeps both successes and missing coverage.

For an exhaustive letter check run `python3 -B tests/font_all_letters.py "$CROWSER" "$UCD" results-letters --font-set "$FONT_SET_ID"`. Use a fresh output directory and a unique identifier for the actual collection of files and settings. The driver opens a local loopback fixture and one MCP browser. It checks each of the 145,672 assigned letters in order against a blank cell and the missing-glyph controls. The compressed JSON preserves normalized pixel hashes. A blank value means no distinguishable shape. Review `missing.csv` against [Unicode 17 properties](https://www.unicode.org/Public/17.0.0/ucd/DerivedCoreProperties.txt), including marks intended to be invisible. This is a single-letter coverage check. Contextual forms, combinations, diacritic placement and reading order need separate tests.

Create an empty `PAUSE` file in the output directory to stop at the next batch. Remove that marker before rerunning the same command. Earlier batches are reused only when the stored browser, driver, helper, input checksums and supplied font identifier match. Keep the supplied identifier tied to the same actual fonts on resume. Run with Python assertions enabled.
