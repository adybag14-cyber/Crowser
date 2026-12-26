# Crowser 0.2.1 and Blood Browser 0.1.1

Portable Linux musl x64 release • Rust 1.99.1 with baseline CPU support.

All times below are median milliseconds per completed job. Smaller is faster. The ratio divides Blood time by Crowser time, so values above 1 favour Crowser.

## Fresh CLI processes

Crowser led on **8** workloads and Blood on **1**. **3** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 5.016 | 4.094 | 1.22× | 1.104–1.318 | Crowser |
| Markdown, 100 paragraphs | 5.688 | 4.394 | 1.29× | 1.155–1.411 | Crowser |
| Text with hidden elements | 6.166 | 5.601 | 1.10× | 0.993–1.195 | Unclear |
| Links, 150 URLs | 6.384 | 5.949 | 1.07× | 0.974–1.187 | Unclear |
| Extract 150 records | 8.116 | 7.302 | 1.11× | 1.033–1.203 | Crowser |
| CSV, 200 rows | 6.753 | 4.953 | 1.36× | 1.267–1.517 | Crowser |
| Metadata and JSON-LD | 5.252 | 3.233 | 1.62× | 1.498–1.731 | Crowser |
| JS, create and query 200 nodes | 12.475 | 15.301 | 0.82× | 0.787–0.848 | Blood |
| Type and click | 46.487 | 16.619 | 2.80× | 2.674–2.866 | Crowser |
| Render HTML, text and Markdown | 5.914 | 3.514 | 1.68× | 1.590–1.830 | Crowser |
| PNG, 640×480 colour blocks | 8.179 | 5.518 | 1.48× | 1.349–1.589 | Crowser |
| PDF, letter, one page | 7.491 | 9.183 | — | — | Different output |
| Fetch HTML over loopback | 6.490 | 6.060 | 1.07× | 0.992–1.149 | Unclear |

## Resident HTTP workers

Crowser led on **3** workloads and Blood on **6**. **3** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 1.755 | 2.479 | 0.71× | 0.654–0.771 | Blood |
| Markdown, 100 paragraphs | 1.938 | 2.487 | 0.78× | 0.734–0.847 | Blood |
| Text with hidden elements | 2.363 | 3.054 | 0.77× | 0.706–0.825 | Blood |
| Links, 150 URLs | 2.403 | 3.883 | 0.62× | 0.566–0.679 | Blood |
| Extract 150 records | 3.763 | 4.302 | 0.87× | 0.736–1.048 | Unclear |
| CSV, 200 rows | 2.710 | 3.092 | 0.88× | 0.818–1.007 | Unclear |
| Metadata and JSON-LD | 1.053 | 0.864 | 1.22× | 1.116–1.290 | Crowser |
| JS, create and query 200 nodes | 4.701 | 9.919 | 0.47× | 0.427–0.524 | Blood |
| Type and click | 40.045 | 10.468 | 3.83× | 3.635–4.053 | Crowser |
| Render HTML, text and Markdown | 1.489 | 0.909 | 1.64× | 1.516–1.755 | Crowser |
| PNG, 640×480 colour blocks | 2.431 | 2.731 | 0.89× | 0.817–1.001 | Unclear |
| PDF, letter, one page | 2.188 | 6.572 | — | — | Different output |
| Fetch HTML over loopback | 2.514 | 2.665 | 0.94× | 0.870–0.999 | Blood |

## How to read this comparison

One machine ran both Linux x64 programs under WSL2. The comparison includes differences in DOM, JavaScript, layout, networking and packaging. It cannot isolate the effect of Rust, Blood or a single compiler option.

Each CLI observation includes starting the executable, processing one page and reading its output. HTTP observations use one resident worker per program, one request at a time and a persistent client connection. Both services run with warm workers. The network fixture uses an independent local HTTP server. All other inputs are literal HTML.

Each row has 4 warm-up pairs followed by 100 measured pairs. The first program alternates by pair. The interval is the 2.5th to 97.5th percentile of 2,000 paired bootstrap resamples of the ratio of medians. An interval spanning 1 is marked unclear. Intervals describe variability in this run only. No adjustment was made for testing multiple workloads.

Every pair is checked outside the timed region. Text, HTML, Markdown and CSV must match byte for byte. Structured results must match after JSON parsing. PNG checks compare all decoded RGB pixels for the same 640 × 480 colour blocks. This fixture exercises solid fills and encoding. It says little about photographic images or text shaping. PDF checks verify a nonempty page and its dimensions. The PDF backends produce different documents, so there is no PDF winner.

## Build and host

- Measured 2026-12-26T10:22:49.648364+00:00 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with 16 visible logical CPUs.
- Linux-6.18.33.2-microsoft-standard-WSL2-x86_64-with-glibc2.31, Python 3.12.13.
- Crowser source at [3785830](https://github.com/adybag14-cyber/Crowser/commit/3785830a95d19d1bd2a96d17263673b02374db8e). [38ffadf](https://github.com/adybag14-cyber/Crowser/commit/38ffadf50e2482b1cfd59c4de9be58a53d462fc3) contains the same browser source with the revised Android checks for packaging. All profiles use opt-level 3, fat LTO, one codegen unit and panic abort.
- Blood Browser from the [official v0.1.1 Linux x64 release](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.1). The archive was checked against the release SHA256SUMS. This is the published build, which may target a wider range of CPUs.

- blood-browser 0.1.1 • 26,864,592 bytes • SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- crowser 0.2.1 • 55,573,536 bytes • SHA-256 `e9155b9e938fecfcebbfa58a88fa2ffa8772e90f8c17956b92c6c2acba18b44f`

## Reproduce

See [the test instructions](../TESTING.md) for setup. The [driver](compare.py) defines all inputs and checks. The [raw results](portable.json) record both binary digests, output digests, medians, intervals and every measured pair in nanoseconds, Blood first in each array.
