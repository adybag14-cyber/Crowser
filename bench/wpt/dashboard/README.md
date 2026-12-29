# Full WPT comparison inventory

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

Use a disposable Linux x86-64 environment with Python 3.12, Node 24, bash, curl, tar, util-linux and iproute2. The commands below create a new lab containing the selected Crowser binary, Blood Browser 0.1.12 and a verified copy of the test tree. The private namespace limits navigation to the local WPT servers. Test processes run without root privileges.

```sh
sudo bash tests/wpt/dashboard_prepare.sh /srv/crowser-wpt /path/to/crowser
python3.12 -B tests/wpt/dashboard_inputs.py --lab /srv/crowser-wpt --check
cd /srv/crowser-wpt
sudo ./isolate.sh candidate test262 crowser-test262 8
sudo ./isolate.sh blood-browser test262 blood-test262 8
```

The direct runner also accepts `testharness`, `reftest` and `crashtest`. It records each outcome in `results/NAME.jsonl`. Repeating a command continues with unrecorded IDs only. The runner checks the inventory, executable, reporter, runner and selection settings against `NAME.meta.json` before resuming. The last three optional arguments are a deterministic sample size, a path prefix and a limit on additional records for that invocation. Leave them at zero, an empty string and zero for the whole group. A partial run cannot establish a whole-suite score.

## Limits of local results

Local tests use a headless browser, direct navigation, the WPT server and an isolated Linux lab. The published Chrome run used upstream infrastructure. Environment and automation differences can affect results. Crowser and Blood receive identical local test inputs. Neither uses Chrome to produce its results.

The direct harness records each named test and its status. It uses the standard 10-second or 60-second harness timeout and three seconds for result collection. A complete harness pass requires at least one subtest and no failed subtests, along with an OK harness status. The CLI has a 1 GiB address-space limit and a parent deadline. A missing report does not receive credit. The runner retains HTTP/3 cases as unavailable. It has no testdriver action bridge. The reference inventory flags driver-dependent pages. Comparisons must account for these limitations even when a page returns an apparently successful report.

The full inventory includes print, WebDriver and accessibility cases regardless of executor support. They require separate executors. All local results remain separate from the [public dashboard](https://wpt.fyi/).
