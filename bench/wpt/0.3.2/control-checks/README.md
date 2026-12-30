# Control checks for WebDriver and accessibility

The primary [comparison](../README.md) retains the original Blood 0.1.12 measurements for the same executable, WPT revision and URLs. We repeated these two groups with the worker counts used for Crowser. Each repeat used a new isolated browser session. All outcomes, including failures, stayed in their respective runs.

| Group | URLs | Workers in original | Workers in repeat | Original passes | Repeat passes | Different URL records |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Accessibility](aamtest.json) | 301 | 4 | 1 | 0 | 0 | 0 |
| [WebDriver](wdspec.json) | 727 | 5 | 3 | 522 | 521 | 2 |

The single-worker accessibility run reproduced the normalized archive byte for byte. All 385 subtests failed during fixture setup because `goog:processID` was unavailable. These results do not measure the individual role or property mappings. The Crowser run uses one worker so the desktop accessibility client can distinguish applications that share a name.

Both WebDriver runs reported 10,902 subtests and seven URL timeouts. The repeat passed 10,109 checks, down from 10,110. One iframe navigation check changed from fail to pass. Two checks for shared window and frame references changed from pass to fail. One fewer page passed in the repeat. The JSON files include the original and repeated receipts and every changed outcome.

The files were normalized and validated with the [same collector](../../../../tests/wpt/dashboard_collect.py) in a separate output directory. This diagnostic does not replace the control observations.
