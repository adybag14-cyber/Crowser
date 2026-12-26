# Crowser 0.2.1 and Blood Browser 0.1.1

Local Linux x64 release build • Rust 1.99.0 with native CPU targeting.

All times below are median milliseconds per completed job. Smaller is faster. The ratio divides Blood time by Crowser time, so values above 1 favour Crowser.

## Fresh CLI processes

Crowser led on **12** workloads and Blood on **0**. **0** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 5.158 | 4.560 | 1.13× | 1.034–1.222 | Crowser |
| Markdown, 100 paragraphs | 6.331 | 4.966 | 1.27× | 1.148–1.380 | Crowser |
| Text with hidden elements | 6.948 | 5.607 | 1.24× | 1.134–1.327 | Crowser |
| Links, 150 URLs | 6.339 | 5.018 | 1.26× | 1.162–1.415 | Crowser |
| Extract 150 records | 8.193 | 6.219 | 1.32× | 1.200–1.456 | Crowser |
| CSV, 200 rows | 6.583 | 5.001 | 1.32× | 1.240–1.447 | Crowser |
| Metadata and JSON-LD | 4.847 | 3.694 | 1.31× | 1.210–1.407 | Crowser |
| JS, create and query 200 nodes | 11.446 | 10.875 | 1.05× | 1.016–1.098 | Crowser |
| Type and click | 46.347 | 12.695 | 3.65× | 3.539–3.801 | Crowser |
| Render HTML, text and Markdown | 5.277 | 3.426 | 1.54× | 1.365–1.619 | Crowser |
| PNG, 640×480 colour blocks | 7.794 | 5.669 | 1.37× | 1.267–1.488 | Crowser |
| PDF, letter, one page | 7.313 | 9.189 | — | — | Different output |
| Fetch HTML over loopback | 6.172 | 5.399 | 1.14× | 1.055–1.233 | Crowser |

## Resident HTTP workers

Crowser led on **11** workloads and Blood on **1**. **0** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 1.529 | 1.346 | 1.14× | 1.042–1.197 | Crowser |
| Markdown, 100 paragraphs | 2.073 | 1.634 | 1.27× | 1.185–1.366 | Crowser |
| Text with hidden elements | 2.159 | 1.684 | 1.28× | 1.203–1.375 | Crowser |
| Links, 150 URLs | 2.241 | 1.856 | 1.21× | 1.127–1.324 | Crowser |
| Extract 150 records | 4.068 | 2.497 | 1.63× | 1.501–1.761 | Crowser |
| CSV, 200 rows | 3.039 | 1.860 | 1.63× | 1.459–1.720 | Crowser |
| Metadata and JSON-LD | 1.307 | 0.978 | 1.34× | 1.270–1.450 | Crowser |
| JS, create and query 200 nodes | 4.612 | 5.743 | 0.80× | 0.723–0.909 | Blood |
| Type and click | 40.152 | 7.521 | 5.34× | 4.855–5.750 | Crowser |
| Render HTML, text and Markdown | 1.405 | 0.866 | 1.62× | 1.534–1.749 | Crowser |
| PNG, 640×480 colour blocks | 2.492 | 1.971 | 1.26× | 1.172–1.371 | Crowser |
| PDF, letter, one page | 1.883 | 4.211 | — | — | Different output |
| Fetch HTML over loopback | 2.404 | 2.214 | 1.09× | 1.001–1.175 | Crowser |

## Previously slower or inconclusive jobs

The workload definitions and output checks match the [0.1.0 run](history/v0.1.0-native.json) and [0.2.0 native run](history/v0.2.0-native.json). The 0.1.0 run used 30 pairs. Both 0.2 releases used 100 pairs. Each cell compares Crowser to Blood in that experiment. Absolute times vary between runs.

| Mode | Workload | 0.1.0 | 0.2.0 | 0.2.1 | Latest ratio |
| --- | --- | --- | --- | --- | ---: |
| CLI | Text with hidden elements | Unclear | Crowser | Crowser | 1.24× |
| CLI | Metadata and JSON-LD | Unclear | Crowser | Crowser | 1.31× |
| CLI | JS, create and query 200 nodes | Blood | Blood | Crowser | 1.05× |
| CLI | PNG, 640×480 colour blocks | Unclear | Crowser | Crowser | 1.37× |
| CLI | Fetch HTML over loopback | Blood | Crowser | Crowser | 1.14× |
| HTTP | HTML, 100 paragraphs | Unclear | Unclear | Crowser | 1.14× |
| HTTP | Markdown, 100 paragraphs | Unclear | Crowser | Crowser | 1.27× |
| HTTP | Text with hidden elements | Blood | Crowser | Crowser | 1.28× |
| HTTP | Links, 150 URLs | Unclear | Crowser | Crowser | 1.21× |
| HTTP | CSV, 200 rows | Unclear | Crowser | Crowser | 1.63× |
| HTTP | Metadata and JSON-LD | Unclear | Crowser | Crowser | 1.34× |
| HTTP | JS, create and query 200 nodes | Blood | Blood | Blood | 0.80× |
| HTTP | PNG, 640×480 colour blocks | Unclear | Crowser | Crowser | 1.26× |
| HTTP | Fetch HTML over loopback | Blood | Unclear | Crowser | 1.09× |

## Changes between the 0.2 releases

The two releases ran in separate paired trials against the same Blood executable. Each ratio uses the corresponding Blood median. Changes in host load can affect the ratios.

| Mode | Job | 0.2.0 (ms) | 0.2.1 (ms) | Blood / 0.2.0 | Blood / 0.2.1 |
| --- | --- | ---: | ---: | ---: | ---: |
| CLI | HTML, 100 paragraphs | 4.364 | 4.560 | 1.25× | 1.13× |
| CLI | Markdown, 100 paragraphs | 4.734 | 4.966 | 1.21× | 1.27× |
| CLI | Text with hidden elements | 5.014 | 5.607 | 1.26× | 1.24× |
| CLI | Links, 150 URLs | 4.794 | 5.018 | 1.31× | 1.26× |
| CLI | Extract 150 records | 6.086 | 6.219 | 1.34× | 1.32× |
| CLI | CSV, 200 rows | 4.543 | 5.001 | 1.51× | 1.32× |
| CLI | Metadata and JSON-LD | 3.814 | 3.694 | 1.13× | 1.31× |
| CLI | JS, create and query 200 nodes | 14.724 | 10.875 | 0.82× | 1.05× |
| CLI | Type and click | 13.958 | 12.695 | 3.33× | 3.65× |
| CLI | Render HTML, text and Markdown | 3.847 | 3.426 | 1.43× | 1.54× |
| CLI | PNG, 640×480 colour blocks | 5.699 | 5.669 | 1.40× | 1.37× |
| CLI | Fetch HTML over loopback | 5.430 | 5.399 | 1.16× | 1.14× |
| HTTP | HTML, 100 paragraphs | 1.415 | 1.346 | 1.04× | 1.14× |
| HTTP | Markdown, 100 paragraphs | 1.492 | 1.634 | 1.30× | 1.27× |
| HTTP | Text with hidden elements | 1.649 | 1.684 | 1.30× | 1.28× |
| HTTP | Links, 150 URLs | 1.971 | 1.856 | 1.24× | 1.21× |
| HTTP | Extract 150 records | 2.471 | 2.497 | 1.66× | 1.63× |
| HTTP | CSV, 200 rows | 1.971 | 1.860 | 1.59× | 1.63× |
| HTTP | Metadata and JSON-LD | 0.807 | 0.978 | 1.32× | 1.34× |
| HTTP | JS, create and query 200 nodes | 9.860 | 5.743 | 0.54× | 0.80× |
| HTTP | Type and click | 9.235 | 7.521 | 4.32× | 5.34× |
| HTTP | Render HTML, text and Markdown | 0.690 | 0.866 | 1.81× | 1.62× |
| HTTP | PNG, 640×480 colour blocks | 2.190 | 1.971 | 1.18× | 1.26× |
| HTTP | Fetch HTML over loopback | 1.976 | 2.214 | 1.01× | 1.09× |

The [standard Linux glibc report](GNU.md) and [static Linux musl report](PORTABLE.md) cover the distributed binaries.

## How to read this comparison

One machine ran both Linux x64 programs under WSL2. The comparison includes differences in DOM, JavaScript, layout, networking and packaging. It cannot isolate the effect of Rust, Blood or a single compiler option.

Each CLI observation includes starting the executable, processing one page and reading its output. HTTP observations use one resident worker per program, one request at a time and a persistent client connection. Both services run with warm workers. The network fixture uses an independent local HTTP server. All other inputs are literal HTML.

Each row has 4 warm-up pairs followed by 100 measured pairs. The first program alternates by pair. The interval is the 2.5th to 97.5th percentile of 2,000 paired bootstrap resamples of the ratio of medians. An interval spanning 1 is marked unclear. Intervals describe variability in this run only. No adjustment was made for testing multiple workloads.

Every pair is checked outside the timed region. Text, HTML, Markdown and CSV must match byte for byte. Structured results must match after JSON parsing. PNG checks compare all decoded RGB pixels for the same 640 × 480 colour blocks. This fixture exercises solid fills and encoding. It says little about photographic images or text shaping. PDF checks verify a nonempty page and its dimensions. The PDF backends produce different documents, so there is no PDF winner.

## Build and host

- Measured 2026-12-26T10:21:59.681173+00:00 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with 16 visible logical CPUs.
- Linux-6.18.33.2-microsoft-standard-WSL2-x86_64-with-glibc2.31, Python 3.12.13.
- Crowser source at [3785830](https://github.com/adybag14-cyber/Crowser/commit/3785830a95d19d1bd2a96d17263673b02374db8e). [38ffadf](https://github.com/adybag14-cyber/Crowser/commit/38ffadf50e2482b1cfd59c4de9be58a53d462fc3) contains the same browser source with the revised Android checks for packaging. All profiles use opt-level 3, fat LTO, one codegen unit and panic abort.
- Blood Browser from the [official v0.1.1 Linux x64 release](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.1). The archive was checked against the release SHA256SUMS. This is the published build, which may target a wider range of CPUs.

- blood-browser 0.1.1 • 26,864,592 bytes • SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- crowser 0.2.1 • 59,457,784 bytes • SHA-256 `4c940b88f29d81924e24b3fc3ce2604971a393661a30e8d0ecb0b47efa1b5044`

## Reproduce

See [the test instructions](../TESTING.md) for setup. The [driver](compare.py) defines all inputs and checks. The [raw results](results.json) record both binary digests, output digests, medians, intervals and every measured pair in nanoseconds, Blood first in each array.
