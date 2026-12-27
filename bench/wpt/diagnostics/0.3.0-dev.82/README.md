# Crowser 0.3.0-dev.82 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/43071f1d823f43d8a3ac42ea48e7c6527bb87af4) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.72 report](../../0.3.0-dev.72/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.72 | 0.3.0-dev.82 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-grid/alignment/](css-css-grid-alignment-testharness/README.md) | 285 | 183 | 192 | 122 | 285 | 9 | 0 | 93 |
| [css/css-flexbox/alignment/](css-css-flexbox-alignment-testharness/README.md) | 28 | 1 | 8 | 1 | 28 | 7 | 0 | 20 |

Native executable SHA-256 is `c9efc170bcc3239ad0ebf205ad64ca785b7cd59829b2704bacb78a3fc6d2a06b`.
