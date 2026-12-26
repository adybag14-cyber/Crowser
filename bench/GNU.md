# Crowser 0.2.2 and Blood Browser 0.1.1

Portable Linux glibc x64 release • Rust 1.99.1 with baseline CPU support. Both programs used the same Ubuntu 22.04.5 root filesystem with glibc 2.35, an isolated loopback network and the same Linux kernel. This is a different system environment than the original Ubuntu 20.04 trials.

All times below are median milliseconds per completed job. Smaller is faster. The ratio divides Blood time by Crowser time, so values above 1 favour Crowser.

## Fresh CLI processes

Crowser led on **6** workloads and Blood on **0**. **6** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 4.512 | 4.409 | 1.02× | 0.951–1.129 | Unclear |
| Markdown, 100 paragraphs | 5.656 | 5.297 | 1.07× | 0.996–1.152 | Unclear |
| Text with hidden elements | 5.372 | 4.802 | 1.12× | 1.039–1.217 | Crowser |
| Links, 150 URLs | 5.684 | 5.096 | 1.12× | 1.040–1.213 | Crowser |
| Extract 150 records | 7.549 | 5.629 | 1.34× | 1.235–1.450 | Crowser |
| CSV, 200 rows | 6.135 | 5.452 | 1.13× | 1.047–1.223 | Crowser |
| Metadata and JSON-LD | 4.239 | 3.992 | 1.06× | 0.985–1.147 | Unclear |
| JS, create and query 200 nodes | 9.108 | 8.972 | 1.02× | 0.953–1.084 | Unclear |
| Type and click | 44.185 | 11.099 | 3.98× | 3.838–4.232 | Crowser |
| Render HTML, text and Markdown | 5.290 | 4.108 | 1.29× | 1.181–1.406 | Crowser |
| PNG, 640×480 colour blocks | 5.878 | 5.724 | 1.03× | 0.959–1.113 | Unclear |
| PDF, letter, one page | 5.537 | 9.033 | — | — | Different output |
| Fetch HTML over loopback | 5.840 | 5.559 | 1.05× | 0.994–1.122 | Unclear |

## Resident HTTP workers

Crowser led on **10** workloads and Blood on **0**. **2** were inconclusive. PDF timings are shown separately from the win count.

| Browser job | Blood (ms) | Crowser (ms) | Ratio | 95% interval | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| HTML, 100 paragraphs | 1.411 | 1.212 | 1.16× | 1.094–1.224 | Crowser |
| Markdown, 100 paragraphs | 2.351 | 1.608 | 1.46× | 1.344–1.525 | Crowser |
| Text with hidden elements | 2.078 | 1.597 | 1.30× | 1.244–1.374 | Crowser |
| Links, 150 URLs | 2.340 | 1.762 | 1.33× | 1.224–1.430 | Crowser |
| Extract 150 records | 3.797 | 2.249 | 1.69× | 1.544–1.834 | Crowser |
| CSV, 200 rows | 2.649 | 1.612 | 1.64× | 1.503–1.784 | Crowser |
| Metadata and JSON-LD | 0.999 | 0.763 | 1.31× | 1.247–1.447 | Crowser |
| JS, create and query 200 nodes | 4.944 | 4.531 | 1.09× | 0.986–1.189 | Unclear |
| Type and click | 40.494 | 5.622 | 7.20× | 6.642–7.734 | Crowser |
| Render HTML, text and Markdown | 1.391 | 0.778 | 1.79× | 1.615–1.863 | Crowser |
| PNG, 640×480 colour blocks | 2.356 | 2.007 | 1.17× | 1.074–1.267 | Crowser |
| PDF, letter, one page | 1.975 | 4.471 | — | — | Different output |
| Fetch HTML over loopback | 2.065 | 1.965 | 1.05× | 0.996–1.105 | Unclear |

The [0.2.1 gnu samples](history/v0.2.1-gnu.json) cover the same jobs with the previous release.


## Changes from 0.2.1

The two releases ran in separate paired trials against the same Blood executable. Each ratio uses the corresponding Blood median. Changes in host load can affect the ratios.

| Mode | Job | 0.2.1 (ms) | 0.2.2 (ms) | Blood / 0.2.1 | Blood / 0.2.2 |
| --- | --- | ---: | ---: | ---: | ---: |
| CLI | HTML, 100 paragraphs | 3.961 | 4.409 | 1.01× | 1.02× |
| CLI | Markdown, 100 paragraphs | 4.273 | 5.297 | 1.20× | 1.07× |
| CLI | Text with hidden elements | 4.698 | 4.802 | 1.21× | 1.12× |
| CLI | Links, 150 URLs | 4.590 | 5.096 | 1.22× | 1.12× |
| CLI | Extract 150 records | 5.250 | 5.629 | 1.41× | 1.34× |
| CLI | CSV, 200 rows | 4.266 | 5.452 | 1.42× | 1.13× |
| CLI | Metadata and JSON-LD | 3.482 | 3.992 | 1.14× | 1.06× |
| CLI | JS, create and query 200 nodes | 11.312 | 8.972 | 0.83× | 1.02× |
| CLI | Type and click | 12.230 | 11.099 | 3.60× | 3.98× |
| CLI | Render HTML, text and Markdown | 3.441 | 4.108 | 1.52× | 1.29× |
| CLI | PNG, 640×480 colour blocks | 5.008 | 5.724 | 1.16× | 1.03× |
| CLI | Fetch HTML over loopback | 4.672 | 5.559 | 1.19× | 1.05× |
| HTTP | HTML, 100 paragraphs | 1.380 | 1.212 | 1.12× | 1.16× |
| HTTP | Markdown, 100 paragraphs | 1.532 | 1.608 | 1.27× | 1.46× |
| HTTP | Text with hidden elements | 1.610 | 1.597 | 1.29× | 1.30× |
| HTTP | Links, 150 URLs | 1.922 | 1.762 | 1.26× | 1.33× |
| HTTP | Extract 150 records | 2.321 | 2.249 | 1.79× | 1.69× |
| HTTP | CSV, 200 rows | 1.550 | 1.612 | 1.49× | 1.64× |
| HTTP | Metadata and JSON-LD | 0.901 | 0.763 | 1.38× | 1.31× |
| HTTP | JS, create and query 200 nodes | 5.885 | 4.531 | 0.78× | 1.09× |
| HTTP | Type and click | 8.148 | 5.622 | 4.94× | 7.20× |
| HTTP | Render HTML, text and Markdown | 0.914 | 0.778 | 1.68× | 1.79× |
| HTTP | PNG, 640×480 colour blocks | 1.952 | 2.007 | 1.20× | 1.17× |
| HTTP | Fetch HTML over loopback | 2.045 | 1.965 | 1.12× | 1.05× |

## How to read this comparison

One machine ran both Linux x64 programs under WSL2. The comparison includes differences in DOM, JavaScript, layout, networking and packaging. It cannot isolate the effect of Rust, Blood or a single compiler option.

Each CLI observation includes starting the executable, processing one page and reading its output. HTTP observations use one resident worker per program, one request at a time and a persistent client connection. Both services run with warm workers. The network fixture uses an independent local HTTP server. All other inputs are literal HTML.

Each row has 4 warm-up pairs followed by 100 measured pairs. The first program alternates by pair. The interval is the 2.5th to 97.5th percentile of 2,000 paired bootstrap resamples of the ratio of medians. An interval spanning 1 is marked unclear. Intervals describe variability in this run only. No adjustment was made for testing multiple workloads.

Every pair is checked outside the timed region. Text, HTML, Markdown and CSV must match byte for byte. Structured results must match after JSON parsing. PNG checks compare all decoded RGB pixels for the same 640 × 480 colour blocks. This fixture exercises solid fills and encoding. It says little about photographic images or text shaping. PDF checks verify a nonempty page and its dimensions. The PDF backends produce different documents, so there is no PDF winner.

## Build and host

- Measured 2026-12-26T10:59:45.428603+00:00 on Intel(R) Core(TM) i9-10980HK CPU @ 2.40GHz with 16 visible logical CPUs.
- Linux-6.18.33.2-microsoft-standard-WSL2-x86_64-with-glibc2.35, Python 3.12.13.
- Crowser source at [fea22f6](https://github.com/adybag14-cyber/Crowser/commit/fea22f6f1a186e6a2c2cc820e580769ad28c3801). All profiles use opt-level 3, fat LTO, one codegen unit and panic abort.
- Blood Browser from the [official v0.1.1 Linux x64 release](https://github.com/context-dot-dev/blood-browser/releases/tag/v0.1.1). The archive was checked against the release SHA256SUMS. This is the published build, which may target a wider range of CPUs.

- blood-browser 0.1.1 • 26,864,592 bytes • SHA-256 `6cd83be6e387386ed6bb9106ce8cf79604e10cb27baed76771a5b1b610de897b`
- crowser 0.2.2 • 56,233,216 bytes • SHA-256 `e096c066b34aa6661d1e0070ecec4f7c0fbf862372acda0333ff1305386b24d7`

## Reproduce

See [the test instructions](../TESTING.md) for setup. The [driver](compare.py) defines all inputs and checks. The [raw results](gnu.json) record both binary digests, output digests, medians, intervals and every measured pair in nanoseconds, Blood first in each array.
