# Crowser 0.3.0-dev.97 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/aeea2773802098cd49568a7e369d26ace12b934a) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.97 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-highlight-api/](css-css-highlight-api-testharness/README.md) | 20 | 1 | 12 | 1 | 13 | 11 | 0 | 5 |
| [css/cssom-view/](css-cssom-view-testharness/README.md) | 233 | 95 | 100 | 150 | 191 | 5 | 0 | 95 |

Native executable SHA-256 is `aee3b3ffd2da3090e384e5a565b176119cc68f25eadece4d8fc106de4f5e56f0`.
