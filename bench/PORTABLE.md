# Crowser 0.2.2 and Blood Browser 0.1.1

Portable Linux musl x64 release • Rust 1.99.1 with baseline CPU support.

All times below are median milliseconds per completed job. Smaller is faster. The ratio divides Blood time by Crowser time, so values above 1 favour Crowser.

## Fresh CLI processes

Crowser led on **12** workloads and Blood on **0**. **0** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 5.461 | 4.916 | 1.11× | 1.050–1.163 | Crowser |
| Markdown, 100 paragraphs | 5.656 | 4.811 | 1.18× | 1.085–1.252 | Crowser |
| Text with hidden elements | 5.848 | 4.934 | 1.19× | 1.117–1.275 | Crowser |
| Links, 150 URLs | 6.118 | 5.009 | 1.22× | 1.073–1.349 | Crowser |
| Extract 150 records | 7.554 | 5.600 | 1.35× | 1.269–1.436 | Crowser |
| CSV, 200 rows | 6.558 | 4.709 | 1.39× | 1.296–1.490 | Crowser |
| Metadata and JSON-LD | 4.872 | 3.311 | 1.47× | 1.390–1.590 | Crowser |
| JS, create and query 200 nodes | 11.466 | 8.971 | 1.28× | 1.222–1.334 | Crowser |
| Type and click | 45.808 | 10.015 | 4.57× | 4.349–4.734 | Crowser |
| Render HTML, text and Markdown | 5.202 | 3.165 | 1.64× | 1.497–1.753 | Crowser |
| PNG, 640×480 colour blocks | 7.485 | 4.749 | 1.58× | 1.491–1.701 | Crowser |
| PDF, letter, one page | 7.020 | 8.312 | — | — | Different output |
| Fetch HTML over loopback | 6.069 | 5.452 | 1.11× | 1.008–1.180 | Crowser |

## Resident HTTP workers

Crowser led on **8** workloads and Blood on **0**. **4** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 1.286 | 1.369 | 0.94× | 0.878–1.012 | Unclear |
| Markdown, 100 paragraphs | 1.773 | 1.579 | 1.12× | 1.031–1.201 | Crowser |
| Text with hidden elements | 2.174 | 1.873 | 1.16× | 1.022–1.264 | Crowser |
| Links, 150 URLs | 2.197 | 2.079 | 1.06× | 0.958–1.145 | Unclear |
| Extract 150 records | 4.015 | 2.573 | 1.56× | 1.405–1.673 | Crowser |
| CSV, 200 rows | 2.705 | 1.909 | 1.42× | 1.302–1.546 | Crowser |
| Metadata and JSON-LD | 1.196 | 0.839 | 1.43× | 1.343–1.499 | Crowser |
| JS, create and query 200 nodes | 4.685 | 4.604 | 1.02× | 0.931–1.180 | Unclear |
| Type and click | 39.669 | 5.882 | 6.74× | 6.109–7.147 | Crowser |
| Render HTML, text and Markdown | 1.317 | 0.831 | 1.59× | 1.516–1.701 | Crowser |
| PNG, 640×480 colour blocks | 2.367 | 1.773 | 1.34× | 1.262–1.446 | Crowser |
| PDF, letter, one page | 2.035 | 4.517 | — | — | Different output |
| Fetch HTML over loopback | 2.107 | 2.202 | 0.96× | 0.888–1.024 | Unclear |

The [0.2.1 musl samples](history/v0.2.1-musl.json) cover the same jobs with the previous release.


## Changes from 0.2.1

The two releases ran in separate paired trials against the same Blood executable. Each ratio uses the corresponding Blood median. Changes in host load can affect the ratios.

| Mode | Job | 0.2.1 (ms) | 0.2.2 (ms) | Blood / 0.2.1 | Blood / 0.2.2 |
| --- | --- | ---: | ---: | ---: | ---: |
| CLI | HTML, 100 paragraphs | 4.094 | 4.916 | 1.22× | 1.11× |
| CLI | Markdown, 100 paragraphs | 4.394 | 4.811 | 1.29× | 1.18× |
| CLI | Text with hidden elements | 5.601 | 4.934 | 1.10× | 1.19× |
| CLI | Links, 150 URLs | 5.949 | 5.009 | 1.07× | 1.22× |
| CLI | Extract 150 records | 7.302 | 5.600 | 1.11× | 1.35× |
| CLI | CSV, 200 rows | 4.953 | 4.709 | 1.36× | 1.39× |
| CLI | Metadata and JSON-LD | 3.233 | 3.311 | 1.62× | 1.47× |
| CLI | JS, create and query 200 nodes | 15.301 | 8.971 | 0.82× | 1.28× |
| CLI | Type and click | 16.619 | 10.015 | 2.80× | 4.57× |
| CLI | Render HTML, text and Markdown | 3.514 | 3.165 | 1.68× | 1.64× |
| CLI | PNG, 640×480 colour blocks | 5.518 | 4.749 | 1.48× | 1.58× |
| CLI | Fetch HTML over loopback | 6.060 | 5.452 | 1.07× | 1.11× |
| HTTP | HTML, 100 paragraphs | 2.479 | 1.369 | 0.71× | 0.94× |
| HTTP | Markdown, 100 paragraphs | 2.487 | 1.579 | 0.78× | 1.12× |
| HTTP | Text with hidden elements | 3.054 | 1.873 | 0.77× | 1.16× |
| HTTP | Links, 150 URLs | 3.883 | 2.079 | 0.62× | 1.06× |
| HTTP | Extract 150 records | 4.302 | 2.573 | 0.87× | 1.56× |
| HTTP | CSV, 200 rows | 3.092 | 1.909 | 0.88× | 1.42× |
| HTTP | Metadata and JSON-LD | 0.864 | 0.839 | 1.22× | 1.43× |
| HTTP | JS, create and query 200 nodes | 9.919 | 4.604 | 0.47× | 1.02× |
| HTTP | Type and click | 10.468 | 5.882 | 3.83× | 6.74× |
| HTTP | Render HTML, text and Markdown | 0.909 | 0.831 | 1.64× | 1.59× |
| HTTP | PNG, 640×480 colour blocks | 2.731 | 1.773 | 0.89× | 1.34× |
| HTTP | Fetch HTML over loopback | 2.665 | 2.202 | 0.94× | 0.96× |

## How to read this comparison

One machine ran both Linux x64 programs under WSL2. The comparison includes differences in DOM, JavaScript, layout, networking and packaging. It cannot isolate the effect of Rust, Blood or a single compiler option.

Each CLI observation includes starting the executable, processing one page and reading its output. HTTP observations use one resident worker per program, one request at a time and a persistent client connection. Both services run with warm workers. The network fixture uses an independent local HTTP server. All other inputs are literal HTML.

Each row has 4 warm-up pairs followed by 100 measured pairs. The first program alternates by pair. The interval is the 2.5th to 97.5th percentile of 2,000 paired bootstrap resamples of the ratio of medians. An interval spanning 1 is marked unclear. Intervals describe variability in this run only. No adjustment was made for testing multiple workloads.

Every pair is checked outside the timed region. Text, HTML, Markdown and CSV must match byte for byte. Structured results must match after JSON parsing. PNG checks compare all decoded RGB pixels for the same 640 × 480 colour blocks. This fixture exercises solid fills and encoding. It says little about photographic images or text shaping. PDF checks verify a nonempty page and its dimensions. The PDF backends produce different documents, so there is no PDF winner.

## Build and host

- Measured 2026-12-26T10:59:01.506461+00:00 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with 16 visible logical CPUs.
- Linux-6.18.33.2-microsoft-standard-WSL2-x86_64-with-glibc2.31, Python 3.12.13.
- Crowser source at [fea22f6](https://github.com/adybag14-cyber/Crowser/commit/fea22f6f1a186e6a2c2cc820e580769ad28c3801). All profiles use opt-level 3, fat LTO, one codegen unit and panic abort.
- Blood Browser from the [official v0.1.1 Linux x64 release](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.1). The archive was checked against the release SHA256SUMS. This is the published build, which may target a wider range of CPUs.

- blood-browser 0.1.1 • 26,864,592 bytes • SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- crowser 0.2.2 • 56,368,856 bytes • SHA-256 `6875634f9d0a8f5f052880d608fc8690381ce5e5c0c93b61ebbabcc6cace9702`

## Reproduce

See [the test instructions](../TESTING.md) for setup. The [driver](compare.py) defines all inputs and checks. The [raw results](portable.json) record both binary digests, output digests, medians, intervals and every measured pair in nanoseconds, Blood first in each array.
