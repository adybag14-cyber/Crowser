# Crowser 0.3.0-dev.124 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/7b5ebaebdfe4149dbbb9bf020a6a222595239e33) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.116 report](../../0.3.0-dev.116/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.116 | 0.3.0-dev.124 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-values/tree-counting/](css-css-values-tree-counting-testharness/README.md) | 22 | 7 | 16 | 6 | 16 | 9 | 0 | 2 |
| [css/css-animations/](css-css-animations-testharness/README.md) | 109 | 69 | 69 | 71 | 96 | 0 | 0 | 29 |

Native executable SHA-256 is `93278a5f5ecc775cc3b2f98e782a7ca3dd283792db71ba1f92d16130167d3d24`.
