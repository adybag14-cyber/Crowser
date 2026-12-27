# Crowser 0.3.0-dev.104 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/926c7e17c98cd16bfc440f0c2775b1e2023423ec) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.104 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-anchor-position/](css-css-anchor-position-testharness/README.md) | 270 | 78 | 116 | 35 | 251 | 43 | 5 | 140 |

## Visual

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.104 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-anchor-position/](css-css-anchor-position-reftest/README.md) | 242 | 77 | 115 | 19 | 212 | 42 | 4 | 110 |

Native executable SHA-256 is `246f4ac5888b2665d4cd4545eb3bff32207bcc0205f90e40242095c515400653`.
