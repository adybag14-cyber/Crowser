# Crowser 0.3.0-dev.98 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/271616b3567493be330ff696061f1d0dfd363d48) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.98 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-highlight-api/](css-css-highlight-api-testharness/README.md) | 20 | 1 | 14 | 1 | 13 | 13 | 0 | 3 |

## Visual

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.98 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-highlight-api/](css-css-highlight-api-reftest/README.md) | 117 | 14 | 31 | 13 | 100 | 24 | 7 | 72 |
| [css/css-pseudo/](css-css-pseudo-reftest/README.md) | 277 | 103 | 115 | 157 | 245 | 23 | 11 | 137 |

Native executable SHA-256 is `e90d349a2856917f19e86dc3d69c5556f2ac715de3494a4cb48af2565bbc8738`.
