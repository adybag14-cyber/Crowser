# Crowser 0.3.0-dev.99 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/49b5d452ccaf67b0b9b5a9e9eabeeb53ffe0c727) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.99 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-overflow/](css-css-overflow-testharness/README.md) | 151 | 51 | 67 | 86 | 120 | 16 | 0 | 56 |
| [css/cssom-view/](css-cssom-view-testharness/README.md) | 233 | 95 | 109 | 150 | 191 | 14 | 0 | 86 |

Native executable SHA-256 is `5558699f2ab80bc58aeea161c7e97c6457b59b309d5e5ff2094cdd83fd894b7e`.
