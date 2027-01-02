# Encoding test sensitivity

The two runs below cover the same 240 URLs and 201,427 Chrome subtests. The main report uses all original results at ten workers. The two-worker diagnostic uses the same executables, runner and time limits. It does not replace any result in the main report.

| Browser | 10 workers, URLs | 2 workers, URLs | 10 workers, named passes | 2 workers, named passes |
| --- | ---: | ---: | ---: | ---: |
| Crowser 0.3.4 | 236 | 236 | 201,420 | 201,420 |
| Blood 0.1.14 | 175 | 206 | 140,235 | 171,235 |

Large encoding pages can run out of time before returning any names. The remaining host workload also varied. Treat the differences as sensitivity to the run conditions. Do not extrapolate the sample to the rest of WPT.

The [runner](../../../tests/wpt/run.cjs) selects the 240 smallest SHA-256 hashes of `testharness/<URL>` among all IDs under `encoding/`. It selects by URL before checking any outcomes. The choice of the encoding category followed the high number of missing reports in the full run.

[Two-worker outcomes](encoding-2.json.gz) · [Main table](urls.csv.gz) · [Recheck](../../../tests/wpt/dashboard_encoding.py)

## Contribution to the full comparison

This table divides all seven groups by URL path using the original worker counts. It includes every URL and every named Chrome check once. The first row includes the whole encoding directory, including pages outside the two-worker sample.

| Area | URLs | Crowser passes | Blood passes | Chrome passes |
| --- | ---: | ---: | ---: | ---: |
| encoding/ | 1,351 | 1,337 | 1,009 | 1,326 |
| All other URLs | 128,977 | 99,989 | 95,727 | 115,822 |

| Area | Named checks | Crowser passes | Blood passes | Chrome passes |
| --- | ---: | ---: | ---: | ---: |
| encoding/ | 1,152,490 | 1,152,457 | 830,194 | 1,152,194 |
| All other URLs | 1,133,548 | 1,009,802 | 845,195 | 1,068,833 |
