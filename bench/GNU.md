# Crowser 0.2.1 and Blood Browser 0.1.1

Portable Linux glibc x64 release • Rust 1.99.1 with baseline CPU support. Both programs used the same Ubuntu 22.04.5 root filesystem with glibc 2.35, an isolated loopback network and the same Linux kernel. This is a different system environment than the original Ubuntu 20.04 trials.

All times below are median milliseconds per completed job. Smaller is faster. The ratio divides Blood time by Crowser time, so values above 1 favour Crowser.

## Fresh CLI processes

Crowser led on **10** workloads and Blood on **1**. **1** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 4.016 | 3.961 | 1.01× | 0.943–1.132 | Unclear |
| Markdown, 100 paragraphs | 5.127 | 4.273 | 1.20× | 1.094–1.332 | Crowser |
| Text with hidden elements | 5.688 | 4.698 | 1.21× | 1.106–1.330 | Crowser |
| Links, 150 URLs | 5.586 | 4.590 | 1.22× | 1.140–1.349 | Crowser |
| Extract 150 records | 7.400 | 5.250 | 1.41× | 1.303–1.556 | Crowser |
| CSV, 200 rows | 6.054 | 4.266 | 1.42× | 1.281–1.559 | Crowser |
| Metadata and JSON-LD | 3.977 | 3.482 | 1.14× | 1.077–1.241 | Crowser |
| JS, create and query 200 nodes | 9.363 | 11.312 | 0.83× | 0.793–0.884 | Blood |
| Type and click | 44.004 | 12.230 | 3.60× | 3.489–3.815 | Crowser |
| Render HTML, text and Markdown | 5.233 | 3.441 | 1.52× | 1.437–1.668 | Crowser |
| PNG, 640×480 colour blocks | 5.826 | 5.008 | 1.16× | 1.067–1.294 | Crowser |
| PDF, letter, one page | 5.364 | 8.376 | — | — | Different output |
| Fetch HTML over loopback | 5.577 | 4.672 | 1.19× | 1.068–1.275 | Crowser |

## Resident HTTP workers

Crowser led on **11** workloads and Blood on **1**. **0** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 1.544 | 1.380 | 1.12× | 1.043–1.209 | Crowser |
| Markdown, 100 paragraphs | 1.947 | 1.532 | 1.27× | 1.170–1.348 | Crowser |
| Text with hidden elements | 2.073 | 1.610 | 1.29× | 1.193–1.384 | Crowser |
| Links, 150 URLs | 2.425 | 1.922 | 1.26× | 1.139–1.366 | Crowser |
| Extract 150 records | 4.161 | 2.321 | 1.79× | 1.618–1.911 | Crowser |
| CSV, 200 rows | 2.304 | 1.550 | 1.49× | 1.401–1.617 | Crowser |
| Metadata and JSON-LD | 1.245 | 0.901 | 1.38× | 1.300–1.512 | Crowser |
| JS, create and query 200 nodes | 4.590 | 5.885 | 0.78× | 0.700–0.856 | Blood |
| Type and click | 40.270 | 8.148 | 4.94× | 4.675–5.316 | Crowser |
| Render HTML, text and Markdown | 1.538 | 0.914 | 1.68× | 1.573–1.818 | Crowser |
| PNG, 640×480 colour blocks | 2.347 | 1.952 | 1.20× | 1.117–1.266 | Crowser |
| PDF, letter, one page | 2.044 | 5.074 | — | — | Different output |
| Fetch HTML over loopback | 2.290 | 2.045 | 1.12× | 1.052–1.215 | Crowser |

## How to read this comparison

One machine ran both Linux x64 programs under WSL2. The comparison includes differences in DOM, JavaScript, layout, networking and packaging. It cannot isolate the effect of Rust, Blood or a single compiler option.

Each CLI observation includes starting the executable, processing one page and reading its output. HTTP observations use one resident worker per program, one request at a time and a persistent client connection. Both services run with warm workers. The network fixture uses an independent local HTTP server. All other inputs are literal HTML.

Each row has 4 warm-up pairs followed by 100 measured pairs. The first program alternates by pair. The interval is the 2.5th to 97.5th percentile of 2,000 paired bootstrap resamples of the ratio of medians. An interval spanning 1 is marked unclear. Intervals describe variability in this run only. No adjustment was made for testing multiple workloads.

Every pair is checked outside the timed region. Text, HTML, Markdown and CSV must match byte for byte. Structured results must match after JSON parsing. PNG checks compare all decoded RGB pixels for the same 640 × 480 colour blocks. This fixture exercises solid fills and encoding. It says little about photographic images or text shaping. PDF checks verify a nonempty page and its dimensions. The PDF backends produce different documents, so there is no PDF winner.

## Build and host

- Measured 2026-12-26T10:25:10.002225+00:00 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with 16 visible logical CPUs.
- Linux-6.18.33.2-microsoft-standard-WSL2-x86_64-with-glibc2.35, Python 3.12.13.
- Crowser source at [3785830](https://github.com/adybag14-cyber/Crowser/commit/3785830a95d19d1bd2a96d17263673b02374db8e). [38ffadf](https://github.com/adybag14-cyber/Crowser/commit/38ffadf50e2482b1cfd59c4de9be58a53d462fc3) contains the same browser source with the revised Android checks for packaging. All profiles use opt-level 3, fat LTO, one codegen unit and panic abort.
- Blood Browser from the [official v0.1.1 Linux x64 release](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.1). The archive was checked against the release SHA256SUMS. This is the published build, which may target a wider range of CPUs.

- blood-browser 0.1.1 • 26,864,592 bytes • SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- crowser 0.2.1 • 55,422,208 bytes • SHA-256 `bdb2ae83f9efb59a7faeeb1d7bb4616bff34cd2bd7d5be35bbd10887047b7f41`

## Reproduce

See [the test instructions](../TESTING.md) for setup. The [driver](compare.py) defines all inputs and checks. The [raw results](gnu.json) record both binary digests, output digests, medians, intervals and every measured pair in nanoseconds, Blood first in each array.
