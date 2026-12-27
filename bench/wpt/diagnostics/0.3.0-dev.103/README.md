# Crowser 0.3.0-dev.103 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/44528fa1d831a26e8dd726a116288c38ffcc0b2b) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.103 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-anchor-position/](css-css-anchor-position-testharness/README.md) | 270 | 78 | 100 | 35 | 251 | 27 | 5 | 156 |

## Visual

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.103 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-anchor-position/](css-css-anchor-position-reftest/README.md) | 242 | 77 | 83 | 19 | 212 | 10 | 4 | 141 |

Native executable SHA-256 is `be8c4a95ee1e8d7917b7c6f100d51e9f82f9bc6b7e512b25155ddabe6676e3e3`.
