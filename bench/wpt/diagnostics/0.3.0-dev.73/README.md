# Crowser 0.3.0-dev.73 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/2625981c556cdd5e9d0d373255fdd3e048f3fb77) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.65 report](../../0.3.0-dev.65/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.65 | 0.3.0-dev.73 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-conditional/container-queries/scroll-state/](css-css-conditional-container-queries-scroll-state-testharness/README.md) | 42 | 0 | 35 | 2 | 34 | 35 | 0 | 0 |
| [css/css-scroll-snap/](css-css-scroll-snap-testharness/README.md) | 138 | 82 | 82 | 75 | 112 | 0 | 0 | 32 |

Native executable SHA-256 is `85d4665cc48e436125317d5f8236f52de504f48d1575743526077884c60227c8`.
