# Crowser 0.2.2 and Blood Browser 0.1.1

Local Linux x64 release build • Rust 1.99.0 with native CPU targeting.

All times below are median milliseconds per completed job. Smaller is faster. The ratio divides Blood time by Crowser time, so values above 1 favour Crowser.

See the [1,000-pair repeat](REPLICATION.md) for a second trial of every workload. The report below retains the first 100-pair result for each job.

## Fresh CLI processes

Crowser led on **9** workloads and Blood on **0**. **3** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 4.838 | 4.895 | 0.99× | 0.905–1.100 | Unclear |
| Markdown, 100 paragraphs | 6.169 | 5.736 | 1.08× | 1.019–1.139 | Crowser |
| Text with hidden elements | 6.152 | 5.712 | 1.08× | 0.985–1.204 | Unclear |
| Links, 150 URLs | 6.055 | 5.571 | 1.09× | 1.002–1.176 | Crowser |
| Extract 150 records | 8.257 | 5.944 | 1.39× | 1.304–1.505 | Crowser |
| CSV, 200 rows | 6.731 | 5.215 | 1.29× | 1.196–1.379 | Crowser |
| Metadata and JSON-LD | 4.619 | 4.096 | 1.13× | 1.054–1.212 | Crowser |
| JS, create and query 200 nodes | 11.414 | 8.580 | 1.33× | 1.266–1.440 | Crowser |
| Type and click | 45.643 | 9.910 | 4.61× | 4.465–4.896 | Crowser |
| Render HTML, text and Markdown | 5.740 | 4.508 | 1.27× | 1.148–1.355 | Crowser |
| PNG, 640×480 colour blocks | 7.594 | 5.836 | 1.30× | 1.187–1.410 | Crowser |
| PDF, letter, one page | 7.071 | 8.596 | — | — | Different output |
| Fetch HTML over loopback | 5.922 | 5.918 | 1.00× | 0.934–1.085 | Unclear |

## Resident HTTP workers

Crowser led on **11** workloads and Blood on **0**. **1** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 1.411 | 1.339 | 1.05× | 0.996–1.124 | Unclear |
| Markdown, 100 paragraphs | 1.735 | 1.310 | 1.32× | 1.269–1.397 | Crowser |
| Text with hidden elements | 2.323 | 1.819 | 1.28× | 1.170–1.473 | Crowser |
| Links, 150 URLs | 2.224 | 1.679 | 1.32× | 1.252–1.449 | Crowser |
| Extract 150 records | 4.344 | 2.255 | 1.93× | 1.700–2.090 | Crowser |
| CSV, 200 rows | 2.410 | 1.470 | 1.64× | 1.548–1.740 | Crowser |
| Metadata and JSON-LD | 1.240 | 0.870 | 1.43× | 1.358–1.510 | Crowser |
| JS, create and query 200 nodes | 4.877 | 4.227 | 1.15× | 1.035–1.274 | Crowser |
| Type and click | 39.715 | 5.444 | 7.29× | 6.883–7.763 | Crowser |
| Render HTML, text and Markdown | 1.538 | 0.861 | 1.79× | 1.674–1.873 | Crowser |
| PNG, 640×480 colour blocks | 2.383 | 1.685 | 1.41× | 1.288–1.496 | Crowser |
| PDF, letter, one page | 2.051 | 4.472 | — | — | Different output |
| Fetch HTML over loopback | 2.477 | 1.942 | 1.28× | 1.229–1.401 | Crowser |

## Previously slower or inconclusive jobs

The workload definitions and output checks match the [0.1.0 run](history/v0.1.0-native.json) and [0.2.1 native run](history/v0.2.1-native.json). The 0.1.0 run used 30 pairs. The 0.2 releases used 100 pairs. The [0.2.0 samples](history/v0.2.0-native.json) are also available. Each cell compares Crowser to Blood in that experiment. Absolute times vary between runs.

| Mode | Workload | 0.1.0 | 0.2.1 | 0.2.2 | Latest ratio |
| --- | --- | --- | --- | --- | ---: |
| CLI | Text with hidden elements | Unclear | Crowser | Unclear | 1.08× |
| CLI | Metadata and JSON-LD | Unclear | Crowser | Crowser | 1.13× |
| CLI | JS, create and query 200 nodes | Blood | Crowser | Crowser | 1.33× |
| CLI | PNG, 640×480 colour blocks | Unclear | Crowser | Crowser | 1.30× |
| CLI | Fetch HTML over loopback | Blood | Crowser | Unclear | 1.00× |
| HTTP | HTML, 100 paragraphs | Unclear | Crowser | Unclear | 1.05× |
| HTTP | Markdown, 100 paragraphs | Unclear | Crowser | Crowser | 1.32× |
| HTTP | Text with hidden elements | Blood | Crowser | Crowser | 1.28× |
| HTTP | Links, 150 URLs | Unclear | Crowser | Crowser | 1.32× |
| HTTP | CSV, 200 rows | Unclear | Crowser | Crowser | 1.64× |
| HTTP | Metadata and JSON-LD | Unclear | Crowser | Crowser | 1.43× |
| HTTP | JS, create and query 200 nodes | Blood | Blood | Crowser | 1.15× |
| HTTP | PNG, 640×480 colour blocks | Unclear | Crowser | Crowser | 1.41× |
| HTTP | Fetch HTML over loopback | Blood | Crowser | Crowser | 1.28× |

## Changes from 0.2.1

The two releases ran in separate paired trials against the same Blood executable. Each ratio uses the corresponding Blood median. Changes in host load can affect the ratios.

| Mode | Job | 0.2.1 (ms) | 0.2.2 (ms) | Blood / 0.2.1 | Blood / 0.2.2 |
| --- | --- | ---: | ---: | ---: | ---: |
| CLI | HTML, 100 paragraphs | 4.560 | 4.895 | 1.13× | 0.99× |
| CLI | Markdown, 100 paragraphs | 4.966 | 5.736 | 1.27× | 1.08× |
| CLI | Text with hidden elements | 5.607 | 5.712 | 1.24× | 1.08× |
| CLI | Links, 150 URLs | 5.018 | 5.571 | 1.26× | 1.09× |
| CLI | Extract 150 records | 6.219 | 5.944 | 1.32× | 1.39× |
| CLI | CSV, 200 rows | 5.001 | 5.215 | 1.32× | 1.29× |
| CLI | Metadata and JSON-LD | 3.694 | 4.096 | 1.31× | 1.13× |
| CLI | JS, create and query 200 nodes | 10.875 | 8.580 | 1.05× | 1.33× |
| CLI | Type and click | 12.695 | 9.910 | 3.65× | 4.61× |
| CLI | Render HTML, text and Markdown | 3.426 | 4.508 | 1.54× | 1.27× |
| CLI | PNG, 640×480 colour blocks | 5.669 | 5.836 | 1.37× | 1.30× |
| CLI | Fetch HTML over loopback | 5.399 | 5.918 | 1.14× | 1.00× |
| HTTP | HTML, 100 paragraphs | 1.346 | 1.339 | 1.14× | 1.05× |
| HTTP | Markdown, 100 paragraphs | 1.634 | 1.310 | 1.27× | 1.32× |
| HTTP | Text with hidden elements | 1.684 | 1.819 | 1.28× | 1.28× |
| HTTP | Links, 150 URLs | 1.856 | 1.679 | 1.21× | 1.32× |
| HTTP | Extract 150 records | 2.497 | 2.255 | 1.63× | 1.93× |
| HTTP | CSV, 200 rows | 1.860 | 1.470 | 1.63× | 1.64× |
| HTTP | Metadata and JSON-LD | 0.978 | 0.870 | 1.34× | 1.43× |
| HTTP | JS, create and query 200 nodes | 5.743 | 4.227 | 0.80× | 1.15× |
| HTTP | Type and click | 7.521 | 5.444 | 5.34× | 7.29× |
| HTTP | Render HTML, text and Markdown | 0.866 | 0.861 | 1.62× | 1.79× |
| HTTP | PNG, 640×480 colour blocks | 1.971 | 1.685 | 1.26× | 1.41× |
| HTTP | Fetch HTML over loopback | 2.214 | 1.942 | 1.09× | 1.28× |

The [standard Linux glibc report](GNU.md) and [static Linux musl report](PORTABLE.md) cover the distributed binaries.

## How to read this comparison

One machine ran both Linux x64 programs under WSL2. The comparison includes differences in DOM, JavaScript, layout, networking and packaging. It cannot isolate the effect of Rust, Blood or a single compiler option.

Each CLI observation includes starting the executable, processing one page and reading its output. HTTP observations use one resident worker per program, one request at a time and a persistent client connection. Both services run with warm workers. The network fixture uses an independent local HTTP server. All other inputs are literal HTML.

Each row has 4 warm-up pairs followed by 100 measured pairs. The first program alternates by pair. The interval is the 2.5th to 97.5th percentile of 2,000 paired bootstrap resamples of the ratio of medians. An interval spanning 1 is marked unclear. Intervals describe variability in this run only. No adjustment was made for testing multiple workloads.

Every pair is checked outside the timed region. Text, HTML, Markdown and CSV must match byte for byte. Structured results must match after JSON parsing. PNG checks compare all decoded RGB pixels for the same 640 × 480 colour blocks. This fixture exercises solid fills and encoding. It says little about photographic images or text shaping. PDF checks verify a nonempty page and its dimensions. The PDF backends produce different documents, so there is no PDF winner.

## Build and host

- Measured 2026-12-26T10:58:09.844446+00:00 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with 16 visible logical CPUs.
- Linux-6.18.33.2-microsoft-standard-WSL2-x86_64-with-glibc2.31, Python 3.12.13.
- Crowser source at [fea22f6](https://github.com/adybag14-cyber/Crowser/commit/fea22f6f1a186e6a2c2cc820e580769ad28c3801). All profiles use opt-level 3, fat LTO, one codegen unit and panic abort.
- Blood Browser from the [official v0.1.1 Linux x64 release](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.1). The archive was checked against the release SHA256SUMS. This is the published build, which may target a wider range of CPUs.

- blood-browser 0.1.1 • 26,864,592 bytes • SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- crowser 0.2.2 • 60,312,656 bytes • SHA-256 `77a0ab97970905e884dfab26a8c37f1261aff971d08dc93355dd9e67dbbc41b1`

## Reproduce

See [the test instructions](../TESTING.md) for setup. The [driver](compare.py) defines all inputs and checks. The [raw results](results.json) record both binary digests, output digests, medians, intervals and every measured pair in nanoseconds, Blood first in each array.
