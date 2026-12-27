# Crowser 0.3.0-dev.113 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/e144a69e28ca27dc4fca4cce087f3cf74676a5ef) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.106 report](../../0.3.0-dev.106/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.106 | 0.3.0-dev.113 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-writing-modes/](css-css-writing-modes-testharness/README.md) | 86 | 66 | 69 | 61 | 82 | 3 | 0 | 14 |

## Visual

| Directory | Files | 0.3.0-dev.106 | 0.3.0-dev.113 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-writing-modes/](css-css-writing-modes-reftest/README.md) | 1174 | 690 | 836 | 652 | 1124 | 146 | 0 | 300 |
| [css/css-text/white-space/](css-css-text-white-space-reftest/README.md) | 453 | 299 | 300 | 299 | 391 | 1 | 0 | 95 |

Native executable SHA-256 is `81a993a7ec298fed021132230f676b25982796819978380f59d15950192e55d6`.
