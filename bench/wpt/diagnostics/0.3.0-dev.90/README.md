# Crowser 0.3.0-dev.90 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/bf03ed4ca5a38320800690fa96918a6d863a79cd) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.90 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/motion/](css-motion-testharness/README.md) | 47 | 39 | 29 | 13 | 44 | 1 | 11 | 15 |

## Visual

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.90 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/motion/](css-motion-reftest/README.md) | 107 | 7 | 79 | 7 | 103 | 72 | 0 | 25 |

Native executable SHA-256 is `1f87cf2fc2e09c920fab67e7671d9e316cf513ed3b062bdeb88f48c6f2422a86`.
