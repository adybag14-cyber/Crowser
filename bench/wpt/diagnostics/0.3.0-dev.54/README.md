# Crowser 0.3.0-dev.54 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/99541a2b7c45f867b577a5fe83b784b3fe6d000c) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.40 report](../../0.3.0-dev.40/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.40 | 0.3.0-dev.54 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-cascade/](css-css-cascade-testharness/README.md) | 110 | 56 | 76 | 93 | 94 | 21 | 1 | 22 |
| [css/css-conditional/](css-css-conditional-testharness/README.md) | 226 | 82 | 114 | 110 | 194 | 32 | 0 | 87 |
| [css/css-transitions/](css-css-transitions-testharness/README.md) | 111 | 49 | 52 | 72 | 94 | 4 | 1 | 43 |

Native executable SHA-256 is `d9eb562d2512594dbb311b1670b2bda4defc4f55debc42d3fd0da3417320fd6b`.
