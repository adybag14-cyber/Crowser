# Crowser and Blood Browser

All times below are median milliseconds per completed job. Smaller is faster. The ratio divides Blood time by Crowser time, so values above 1 favour Crowser.

## Fresh CLI processes

Crowser led on **7** workloads and Blood on **2**. **3** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 4.916 | 4.044 | 1.22× | 1.04–1.39 | Crowser |
| Markdown, 100 paragraphs | 6.454 | 5.342 | 1.21× | 1.07–1.39 | Crowser |
| Text with hidden elements | 5.596 | 5.404 | 1.04× | 0.91–1.19 | Unclear |
| Links, 150 URLs | 6.097 | 5.176 | 1.18× | 1.01–1.34 | Crowser |
| Extract 150 records | 8.538 | 6.585 | 1.30× | 1.11–1.49 | Crowser |
| CSV, 200 rows | 6.348 | 5.202 | 1.22× | 1.10–1.53 | Crowser |
| Metadata and JSON-LD | 4.323 | 4.055 | 1.07× | 0.96–1.17 | Unclear |
| JS, create and query 200 nodes | 11.729 | 16.193 | 0.72× | 0.64–0.76 | Blood |
| Type and click | 45.753 | 16.371 | 2.79× | 2.58–2.96 | Crowser |
| Render HTML, text and Markdown | 4.485 | 3.475 | 1.29× | 1.11–1.48 | Crowser |
| PNG, 640×480 colour blocks | 7.992 | 7.347 | 1.09× | 0.97–1.30 | Unclear |
| PDF, letter, one page | 8.080 | 11.595 | — | — | Different output |
| Fetch HTML over loopback | 5.876 | 7.356 | 0.80× | 0.72–0.91 | Blood |

## Resident HTTP workers

Crowser led on **3** workloads and Blood on **3**. **6** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 1.505 | 1.639 | 0.92× | 0.85–1.05 | Unclear |
| Markdown, 100 paragraphs | 1.691 | 1.719 | 0.98× | 0.84–1.11 | Unclear |
| Text with hidden elements | 1.923 | 2.464 | 0.78× | 0.72–0.86 | Blood |
| Links, 150 URLs | 2.375 | 2.448 | 0.97× | 0.83–1.10 | Unclear |
| Extract 150 records | 3.441 | 2.748 | 1.25× | 1.02–1.42 | Crowser |
| CSV, 200 rows | 2.190 | 1.992 | 1.10× | 0.95–1.22 | Unclear |
| Metadata and JSON-LD | 1.203 | 1.189 | 1.01× | 0.83–1.14 | Unclear |
| JS, create and query 200 nodes | 4.798 | 13.163 | 0.36× | 0.33–0.41 | Blood |
| Type and click | 39.719 | 12.640 | 3.14× | 2.93–3.39 | Crowser |
| Render HTML, text and Markdown | 1.420 | 1.175 | 1.21× | 1.08–1.36 | Crowser |
| PNG, 640×480 colour blocks | 2.290 | 2.270 | 1.01× | 0.91–1.11 | Unclear |
| PDF, letter, one page | 2.016 | 4.509 | — | — | Different output |
| Fetch HTML over loopback | 2.279 | 3.270 | 0.70× | 0.61–0.76 | Blood |

## How to read this comparison

One machine ran both Linux x64 programs under WSL2. The comparison includes differences in DOM, JavaScript, layout, networking and packaging. It cannot isolate the effect of Rust, Blood or a single compiler option.

Each CLI observation includes starting the executable, processing one page and reading its output. HTTP observations use one resident worker per program, one request at a time and a persistent client connection. Both services run with warm workers. The network fixture uses an independent local HTTP server. All other inputs are literal HTML.

Each row has 4 warm-up pairs followed by 30 measured pairs. The first program alternates by pair. The interval is the 2.5th to 97.5th percentile of 2,000 paired bootstrap resamples of the ratio of medians. An interval spanning 1 is marked unclear. Intervals describe variability in this run only. No adjustment was made for testing multiple workloads.

Every pair is checked outside the timed region. Text, HTML, Markdown and CSV must match byte for byte. Structured results must match after JSON parsing. PNG checks compare all decoded RGB pixels for the same 640 × 480 colour blocks. This fixture exercises solid fills and encoding. It says little about photographic images or text shaping. PDF checks verify a nonempty page and its dimensions. The PDF backends produce different documents, so there is no PDF winner.

## Build and host

- Measured 2026-12-26T05:49:25.314095+00:00 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with 16 visible logical CPUs.
- Linux-6.18.33.2-microsoft-standard-WSL2-x86_64-with-glibc2.31, Python 3.12.13.
- Crowser source at [934c7ee](https://github.com/adybag14-cyber/Crowser/commit/934c7ee1a38129ffc10ed4304571d9f63a275ec9). Rust 1.99.0, opt-level 3, fat LTO, one codegen unit, panic abort and native CPU targeting.
- Blood Browser from the [official v0.1.1 Linux x64 release](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.1). The archive was checked against the release SHA256SUMS. This is the published build, which may target a wider range of CPUs.

- blood-browser 0.1.1 • 26,864,592 bytes • SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- crowser 0.1.0 • 59,136,840 bytes • SHA-256 `920833ce76662511d985316e5c63bae14ec50514ec7b19f9c511743077758e27`

## Reproduce

See [the test instructions](../TESTING.md) for setup. The [driver](compare.py) defines all inputs and checks. The [raw results](results.json) record both binary digests, output digests, medians, intervals and every measured pair in nanoseconds, Blood first in each array.
