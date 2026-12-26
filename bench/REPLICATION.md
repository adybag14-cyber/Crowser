# Crowser 0.2.2 and Blood Browser 0.1.1

Local Linux x64 release build • Rust 1.99.0 with native CPU targeting.

All times below are median milliseconds per completed job. Smaller is faster. The ratio divides Blood time by Crowser time, so values above 1 favour Crowser.

The [first native run](RESULTS.md) left four comparisons inconclusive. This separate repeat increased every job to 1,000 pairs, including the earlier winners, with the same executables, inputs, output validation and ordering. The trials are reported separately. The repeat was chosen after reviewing the first run.

## Fresh CLI processes

Crowser led on **11** workloads and Blood on **0**. **1** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 4.995 | 4.855 | 1.03× | 1.001–1.059 | Crowser |
| Markdown, 100 paragraphs | 5.580 | 4.999 | 1.12× | 1.084–1.144 | Crowser |
| Text with hidden elements | 6.187 | 5.874 | 1.05× | 1.024–1.086 | Crowser |
| Links, 150 URLs | 6.157 | 5.282 | 1.17× | 1.135–1.192 | Crowser |
| Extract 150 records | 7.849 | 5.861 | 1.34× | 1.306–1.377 | Crowser |
| CSV, 200 rows | 6.659 | 5.405 | 1.23× | 1.197–1.267 | Crowser |
| Metadata and JSON-LD | 4.670 | 4.368 | 1.07× | 1.046–1.101 | Crowser |
| JS, create and query 200 nodes | 11.545 | 8.853 | 1.30× | 1.280–1.326 | Crowser |
| Type and click | 45.987 | 9.976 | 4.61× | 4.528–4.691 | Crowser |
| Render HTML, text and Markdown | 5.321 | 4.204 | 1.27× | 1.232–1.306 | Crowser |
| PNG, 640×480 colour blocks | 8.050 | 5.935 | 1.36× | 1.325–1.390 | Crowser |
| PDF, letter, one page | 7.061 | 8.355 | — | — | Different output |
| Fetch HTML over loopback | 5.993 | 5.960 | 1.01× | 0.979–1.033 | Unclear |

## Resident HTTP workers

Crowser led on **12** workloads and Blood on **0**. **0** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 1.448 | 1.241 | 1.17× | 1.143–1.193 | Crowser |
| Markdown, 100 paragraphs | 2.030 | 1.454 | 1.40× | 1.371–1.427 | Crowser |
| Text with hidden elements | 2.428 | 1.814 | 1.34× | 1.309–1.367 | Crowser |
| Links, 150 URLs | 2.378 | 1.701 | 1.40× | 1.361–1.437 | Crowser |
| Extract 150 records | 4.147 | 2.323 | 1.79× | 1.734–1.829 | Crowser |
| CSV, 200 rows | 2.570 | 1.546 | 1.66× | 1.621–1.723 | Crowser |
| Metadata and JSON-LD | 1.034 | 0.764 | 1.35× | 1.327–1.378 | Crowser |
| JS, create and query 200 nodes | 4.758 | 3.941 | 1.21× | 1.170–1.255 | Crowser |
| Type and click | 39.845 | 5.198 | 7.67× | 7.488–7.857 | Crowser |
| Render HTML, text and Markdown | 1.464 | 0.809 | 1.81× | 1.776–1.835 | Crowser |
| PNG, 640×480 colour blocks | 2.393 | 1.744 | 1.37× | 1.342–1.397 | Crowser |
| PDF, letter, one page | 2.047 | 4.285 | — | — | Different output |
| Fetch HTML over loopback | 2.274 | 1.897 | 1.20× | 1.175–1.220 | Crowser |

## Results across the two native runs

| Mode | Job | First 100 pairs | Next 1,000 pairs | First ratio | Second ratio |
| --- | --- | --- | --- | ---: | ---: |
| CLI | HTML, 100 paragraphs | Unclear | Crowser | 0.988× | 1.029× |
| CLI | Markdown, 100 paragraphs | Crowser | Crowser | 1.075× | 1.116× |
| CLI | Text with hidden elements | Unclear | Crowser | 1.077× | 1.053× |
| CLI | Links, 150 URLs | Crowser | Crowser | 1.087× | 1.166× |
| CLI | Extract 150 records | Crowser | Crowser | 1.389× | 1.339× |
| CLI | CSV, 200 rows | Crowser | Crowser | 1.291× | 1.232× |
| CLI | Metadata and JSON-LD | Crowser | Crowser | 1.128× | 1.069× |
| CLI | JS, create and query 200 nodes | Crowser | Crowser | 1.330× | 1.304× |
| CLI | Type and click | Crowser | Crowser | 4.606× | 4.610× |
| CLI | Render HTML, text and Markdown | Crowser | Crowser | 1.273× | 1.266× |
| CLI | PNG, 640×480 colour blocks | Crowser | Crowser | 1.301× | 1.356× |
| CLI | Fetch HTML over loopback | Unclear | Unclear | 1.001× | 1.005× |
| HTTP | HTML, 100 paragraphs | Unclear | Crowser | 1.054× | 1.167× |
| HTTP | Markdown, 100 paragraphs | Crowser | Crowser | 1.324× | 1.396× |
| HTTP | Text with hidden elements | Crowser | Crowser | 1.277× | 1.338× |
| HTTP | Links, 150 URLs | Crowser | Crowser | 1.325× | 1.398× |
| HTTP | Extract 150 records | Crowser | Crowser | 1.926× | 1.786× |
| HTTP | CSV, 200 rows | Crowser | Crowser | 1.640× | 1.662× |
| HTTP | Metadata and JSON-LD | Crowser | Crowser | 1.426× | 1.352× |
| HTTP | JS, create and query 200 nodes | Crowser | Crowser | 1.154× | 1.207× |
| HTTP | Type and click | Crowser | Crowser | 7.295× | 7.665× |
| HTTP | Render HTML, text and Markdown | Crowser | Crowser | 1.785× | 1.809× |
| HTTP | PNG, 640×480 colour blocks | Crowser | Crowser | 1.415× | 1.372× |
| HTTP | Fetch HTML over loopback | Crowser | Crowser | 1.275× | 1.199× |


## Changes from 0.2.1

The two releases ran in separate paired trials against the same Blood executable. Each ratio uses the corresponding Blood median. Changes in host load can affect the ratios.

| Mode | Job | 0.2.1 (ms) | 0.2.2 (ms) | Blood / 0.2.1 | Blood / 0.2.2 |
| --- | --- | ---: | ---: | ---: | ---: |
| CLI | HTML, 100 paragraphs | 4.560 | 4.855 | 1.13× | 1.03× |
| CLI | Markdown, 100 paragraphs | 4.966 | 4.999 | 1.27× | 1.12× |
| CLI | Text with hidden elements | 5.607 | 5.874 | 1.24× | 1.05× |
| CLI | Links, 150 URLs | 5.018 | 5.282 | 1.26× | 1.17× |
| CLI | Extract 150 records | 6.219 | 5.861 | 1.32× | 1.34× |
| CLI | CSV, 200 rows | 5.001 | 5.405 | 1.32× | 1.23× |
| CLI | Metadata and JSON-LD | 3.694 | 4.368 | 1.31× | 1.07× |
| CLI | JS, create and query 200 nodes | 10.875 | 8.853 | 1.05× | 1.30× |
| CLI | Type and click | 12.695 | 9.976 | 3.65× | 4.61× |
| CLI | Render HTML, text and Markdown | 3.426 | 4.204 | 1.54× | 1.27× |
| CLI | PNG, 640×480 colour blocks | 5.669 | 5.935 | 1.37× | 1.36× |
| CLI | Fetch HTML over loopback | 5.399 | 5.960 | 1.14× | 1.01× |
| HTTP | HTML, 100 paragraphs | 1.346 | 1.241 | 1.14× | 1.17× |
| HTTP | Markdown, 100 paragraphs | 1.634 | 1.454 | 1.27× | 1.40× |
| HTTP | Text with hidden elements | 1.684 | 1.814 | 1.28× | 1.34× |
| HTTP | Links, 150 URLs | 1.856 | 1.701 | 1.21× | 1.40× |
| HTTP | Extract 150 records | 2.497 | 2.323 | 1.63× | 1.79× |
| HTTP | CSV, 200 rows | 1.860 | 1.546 | 1.63× | 1.66× |
| HTTP | Metadata and JSON-LD | 0.978 | 0.764 | 1.34× | 1.35× |
| HTTP | JS, create and query 200 nodes | 5.743 | 3.941 | 0.80× | 1.21× |
| HTTP | Type and click | 7.521 | 5.198 | 5.34× | 7.67× |
| HTTP | Render HTML, text and Markdown | 0.866 | 0.809 | 1.62× | 1.81× |
| HTTP | PNG, 640×480 colour blocks | 1.971 | 1.744 | 1.26× | 1.37× |
| HTTP | Fetch HTML over loopback | 2.214 | 1.897 | 1.09× | 1.20× |

The [standard Linux glibc report](GNU.md) and [static Linux musl report](PORTABLE.md) cover the distributed binaries.

## How to read this comparison

One machine ran both Linux x64 programs under WSL2. The comparison includes differences in DOM, JavaScript, layout, networking and packaging. It cannot isolate the effect of Rust, Blood or a single compiler option.

Each CLI observation includes starting the executable, processing one page and reading its output. HTTP observations use one resident worker per program, one request at a time and a persistent client connection. Both services run with warm workers. The network fixture uses an independent local HTTP server. All other inputs are literal HTML.

Each row has 4 warm-up pairs followed by 1000 measured pairs. The first program alternates by pair. The interval is the 2.5th to 97.5th percentile of 2,000 paired bootstrap resamples of the ratio of medians. An interval spanning 1 is marked unclear. Intervals describe variability in this run only. No adjustment was made for testing multiple workloads.

Every pair is checked outside the timed region. Text, HTML, Markdown and CSV must match byte for byte. Structured results must match after JSON parsing. PNG checks compare all decoded RGB pixels for the same 640 × 480 colour blocks. This fixture exercises solid fills and encoding. It says little about photographic images or text shaping. PDF checks verify a nonempty page and its dimensions. The PDF backends produce different documents, so there is no PDF winner.

## Build and host

- Measured 2026-12-26T11:00:37.644617+00:00 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with 16 visible logical CPUs.
- Linux-6.18.33.2-microsoft-standard-WSL2-x86_64-with-glibc2.31, Python 3.12.13.
- Crowser source at [fea22f6](https://github.com/adybag14-cyber/Crowser/commit/fea22f6f1a186e6a2c2cc820e580769ad28c3801). All profiles use opt-level 3, fat LTO, one codegen unit and panic abort.
- Blood Browser from the [official v0.1.1 Linux x64 release](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.1). The archive was checked against the release SHA256SUMS. This is the published build, which may target a wider range of CPUs.

- blood-browser 0.1.1 • 26,864,592 bytes • SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- crowser 0.2.2 • 60,312,656 bytes • SHA-256 `77a0ab97970905e884dfab26a8c37f1261aff971d08dc93355dd9e67dbbc41b1`

## Reproduce

See [the test instructions](../TESTING.md) for setup. The [driver](compare.py) defines all inputs and checks. The [raw results](replication.json) record both binary digests, output digests, medians, intervals and every measured pair in nanoseconds, Blood first in each array.
