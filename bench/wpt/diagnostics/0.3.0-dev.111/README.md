# Crowser 0.3.0-dev.111 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/ab5717a9e49b381f9efa62a3283c15024166ab77) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.111 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/cssom-view/](css-cssom-view-testharness/README.md) | 233 | 95 | 116 | 150 | 191 | 23 | 2 | 80 |
| [shadow-dom/](shadow-dom-testharness/README.md) | 148 | 86 | 88 | 119 | 135 | 4 | 2 | 56 |

Native executable SHA-256 is `1301a97358377c0d4fa60c8d995cb2546bc77ddbda83c6940308aa17a05bd5a2`.
