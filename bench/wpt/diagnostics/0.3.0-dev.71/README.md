# Crowser 0.3.0-dev.71 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/54c20184da71ec79fcf25c4009bac19dc1d0c064) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.60 report](../../0.3.0-dev.60/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.60 | 0.3.0-dev.71 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-properties-values-api/](css-css-properties-values-api-testharness/README.md) | 107 | 8 | 57 | 23 | 63 | 49 | 0 | 33 |
| [css/css-animations/](css-css-animations-testharness/README.md) | 109 | 62 | 63 | 71 | 96 | 1 | 0 | 34 |

Native executable SHA-256 is `49623279dd160c9a9a843c3a6e7459c143615c298d40d5a230875bd6ccd42d23`.
