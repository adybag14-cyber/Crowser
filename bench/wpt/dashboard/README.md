# Full WPT comparison inventory

[Crowser 0.3.3](../0.3.3/README.md) · [All named outcomes](../0.3.3/SUBTESTS.md) · [Reproducing the archive and viewer](../../../tests/wpt/README.md#all-named-results-for-a-release)

We use the [published Linux Chrome stable run 5112853464612864](https://wpt.fyi/api/runs?run_id=5112853464612864) as the reference. Chrome 159.0.8154.112 ran [revision 9aa0ce3053](https://github.com/web-platform-tests/wpt/tree/9aa0ce30538b3ceae3d8a9e85ed319fcfc159f7b) on Ubuntu 22.04. The [machine-readable reference](5112853464612864/reference.json) records the run, URLs, hashes and test category counts. Every URL from the published summary maps to one entry in the manifest at that revision. The [compressed inventory](5112853464612864/chrome.csv.gz) lists all 130,328 IDs including skipped tests.

| Test type | URLs | Reported subtests | Passing subtests |
| --- | ---: | ---: | ---: |
| JavaScript testharness | 41,914 | 2,220,602 | 2,157,780 |
| Test262 through WPT | 54,174 | 54,173 | 52,698 |
| Visual references | 30,460 | 0 | 0 |
| Crash tests | 2,285 | 0 | 0 |
| Print references | 467 | 0 | 0 |
| WebDriver protocol | 727 | 10,878 | 10,216 |
| Accessibility mappings | 301 | 385 | 333 |
| **Total** | **130,328** | **2,286,038** | **2,221,027** |

We checked every URL status and subtest count against the [raw Chrome report](https://storage.googleapis.com/wptd-results/9aa0ce30538b3ceae3d8a9e85ed319fcfc159f7b/chrome-159.0.8154.112-linux-22.04-f6ab78b622/report.json). The local index preserves three repeated names by occurrence. In the summary, 117,150 URLs report PASS or OK with no failing subtests. Two of those report OK with no named subtests. Requiring a nonempty result on harness and protocol pages leaves **117,148 complete URLs**. This is the project’s scoring rule.

A reference or crash test reports an outcome at URL level. It contributes no named subtests. A testharness page can report thousands. Totals differ when a browser cannot load a page, stops partway through or runs a different set of subtests. A subtest can contain multiple assertions.

The [older 50,743-URL selection](../../../tests/wpt/README.md) uses different versions of WPT, Blood and Chrome. Only this new inventory includes every ID in the published run. It covers the automated categories present in that run. Manual tests outside that run do not contribute.

## Reproduction

Use a disposable Linux x86-64 environment with Python 3.12, Node 24, bash, curl, tar, util-linux and iproute2. The commands below create a new lab containing the selected Crowser binary, Blood Browser 0.1.14 and a verified copy of the test tree. The private namespace limits navigation to the local WPT servers. Test processes run without root privileges.

```sh
sudo bash tests/wpt/dashboard_prepare.sh /srv/crowser-wpt /path/to/crowser
python3.12 -B tests/wpt/dashboard_inputs.py --lab /srv/crowser-wpt --check
cd /srv/crowser-wpt
sudo ./isolate.sh candidate test262 rust-test262 10 0 '' 10000
sudo ./isolate.sh blood-browser test262 blood-test262 10 0 '' 10000
```

The direct runner also accepts `testharness`, `reftest` and `crashtest`. It records each outcome in `results/NAME.jsonl`. Each example above processes up to 10,000 URLs. Repeat each command until the group is complete. The runner resumes with unrecorded IDs only. The runner checks the inventory, executable, reporter, runner and selection settings against `NAME.meta.json` before resuming. The last three optional arguments are a deterministic sample size, a path prefix and a limit on additional records for that invocation. Leave them at zero, an empty string and zero for the whole group. A partial run cannot establish a whole-suite score.

## Limits of local results

Local tests use a headless browser, direct navigation, the WPT server and an isolated Linux lab. The published Chrome run used upstream infrastructure. Environment and automation differences can affect results. Crowser and Blood receive identical local test inputs. Neither uses Chrome to produce its results.

The direct harness records each named test and its status. It uses the standard 10-second or 60-second harness timeout and three seconds for result collection. A complete harness pass requires at least one subtest and no failed subtests, along with an OK harness status. The CLI has a 1 GiB address-space limit and a parent deadline. A missing report does not receive credit. The runner retains HTTP/3 cases as unavailable. It has no testdriver action bridge. The reference inventory flags driver-dependent pages. Comparisons must account for these limitations even when a page returns an apparently successful report.

The full inventory includes print, WebDriver and accessibility cases regardless of executor support. They require separate executors. All local results remain separate from the [public dashboard](https://wpt.fyi/).

## Print and protocol runs

The preparation script installs a [wptrunner product plugin](../../../tests/wpt/product/crowser_product.py) with distinct names for each engine. The standard WebDriver and accessibility executors run the upstream Python tests inside the same kind of local namespace. Each server allows one session for this comparison. WPT decides the result of every test. The wrapper disables automatic restarts after ordinary assertion failures and captures the standard WPT report. A nonzero exit can mean unexpected results. Inspect the report for completeness before using it.

The Linux accessibility fixture also needs AT-SPI, a private D-Bus session, the AT-SPI and freedesktop typelibs and the Python bindings in `suite/tools/wptrunner/requirements_platform_accessibility.txt`. Install the platform packages before setting up that environment. A headless executable that exports no application to the accessibility bus can fail during setup. Preserve those errors.

The [print runner](../../../tests/wpt/dashboard_print.py) uses 5 × 3 inch paper, half-inch margins, backgrounds, the specified page ranges and 96 dpi rasterization for both engines. Both produce their own PDF pages. The local comparison uses PDFium. Upstream wptrunner uses PDF.js. A pass where the selected output is completely white is flagged independently.

```sh
cd /srv/crowser-wpt
sudo ./isolate.sh candidate print-reftest rust-print-reftest 4
sudo ./run_product.sh candidate wdspec rust-wdspec 3
sudo ./run_product.sh candidate aamtest rust-aamtest 1
```

For the complete inventory, run all seven groups with both binaries and a consistent prefix per binary, for example `rust-test262`, `rust-testharness` and `rust-reftest`. Use 10 workers for testharness, Test262, screen references and crash tests, 4 for print, 3 for WebDriver and 1 for accessibility. A single accessibility worker avoids ambiguous application names in the desktop registry. Set the optional final batch argument to zero to process every remaining URL in one invocation.

Node readline can split a test name on a Unicode line separator during a resume. If the runner stops on that parse error, run `python3 -B tests/wpt/escape_jsonl.py "$lab/results/NAME.jsonl"` from the checkout as the user that owns the inactive results file. It verifies every decoded value and keeps the original under its SHA-256 digest. Resume the same command with the same run identity. No passed or failed test is retried.

The [0.3.3 snapshot](../0.3.3/README.md) used Blood 0.1.12. To reproduce its control set `BLOOD_VERSION=0.1.12` for preparation and specify that version in both collection and comparison. The earlier Blood protocol run used 5 WebDriver and 4 accessibility workers.

The runner stores its raw files under `results/`. The release reports expose test identities, counts and status codes. They omit raw failure messages and server logs.

## Verification

From the Crowser checkout, the collector validates browser identities, execution scripts and the selection, rejects duplicate, missing and foreign IDs, and writes compressed local records. It does not consult Chrome outcomes when evaluating a local test. The comparison then joins these with the published Chrome names using the exact URL, name and occurrence number. The output reports both observed totals and scores against the common Chrome list. Rerun each command with `--check` to verify saved evidence. Use `--groups` to report explicitly selected complete groups during a long run.

```sh
lab=/srv/crowser-wpt
python3.12 -B tests/wpt/dashboard_collect.py --lab "$lab" --product blood --version 0.1.14 --binary "$lab/blood-browser" --label blood
version=$("$lab/candidate" version | awk '{print $2}')
python3.12 -B tests/wpt/dashboard_collect.py --lab "$lab" --product crowser --version "$version" --binary "$lab/candidate" --label rust
python3.12 -B tests/wpt/dashboard_compare.py --lab "$lab" --blood 0.1.14 --candidate "$version" --output dist/local-wpt
python3.12 -B tests/wpt/dashboard_compare.py --lab "$lab" --blood 0.1.14 --candidate "$version" --output dist/local-wpt --check --require-lead
```

The lead check requires all seven categories and a higher score than each control on both complete URLs and matching named subtests. The separate `--require-coverage` check fails if either control passed any URL that Crowser missed. A full report here is still a local comparison with a public reference.

## Compare two local Crowser builds

After checking the two complete reports, use the same lab containing the archived runs and Chrome index. Supply separate output directories for the earlier report, the later report and their differences.

```sh
python3.12 -B tests/wpt/dashboard_changes.py --lab "$lab" --earlier dist/wpt-before --later dist/wpt-after --output dist/wpt-changes
python3.12 -B tests/wpt/dashboard_changes.py --lab "$lab" --earlier dist/wpt-before --later dist/wpt-after --output dist/wpt-changes --check
```

The [comparison script](../../../tests/wpt/dashboard_changes.py) reads the verified archives for both builds and the fixed Blood control. It counts newly reported and lost names separately from gains and losses in passing outcomes. The four-way intersection keeps only the subtests reported by both Crowser builds, Blood and Chrome. This supports a check for changes in coverage that could affect the apparent improvement. The visual cross-check excludes a URL for both local browsers if either passed with a blank image. Its counts stay separate from the main score.

## Encoding sample

The release also reports a 240-URL sample of the encoding group. This is a separate check on how sensitive large pages are to concurrency. Use fresh result labels. The diagnostic leaves the original scores intact.

```sh
cd "$lab"
sudo ./isolate.sh blood-browser testharness encoding2-bb14 2 240 encoding/ 0
sudo ./isolate.sh candidate testharness encoding2-rust034 2 240 encoding/ 0
cd -
python3.12 -B tests/wpt/dashboard_encoding.py "$current" --lab "$lab"
python3.12 -B tests/wpt/dashboard_encoding.py "$current" --check
```

The commands assume the full reports use the same binary names as the sample. The checker matches the exact executable digests and rejects changes to any setting apart from the two workers, path prefix and sample count.
