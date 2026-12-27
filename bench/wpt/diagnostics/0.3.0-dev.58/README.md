# Crowser 0.3.0-dev.58 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/66ed1a6bdfbbacfec21efd896c29a7d2dac37f0e) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.49 report](../../0.3.0-dev.49/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.49 | 0.3.0-dev.58 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [xhr/](xhr-testharness/README.md) | 444 | 326 | 351 | 357 | 412 | 27 | 2 | 73 |
| [fetch/api/basic/](fetch-api-basic-testharness/README.md) | 121 | 86 | 76 | 115 | 102 | 0 | 10 | 37 |
| [fetch/range/](fetch-range-testharness/README.md) | 15 | 3 | 3 | 10 | 10 | 1 | 1 | 8 |

Native executable SHA-256 is `4cecd524c859c5848a8c9e123f3a50d81120c2161a537a087944ab7f2cfb4356`.
