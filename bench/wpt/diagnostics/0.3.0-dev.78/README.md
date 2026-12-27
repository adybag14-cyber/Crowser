# Crowser 0.3.0-dev.78 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/691a2d41580f2b4da6a41a1a66f94d8e064748b6) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.65 report](../../0.3.0-dev.65/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.65 | 0.3.0-dev.78 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/cross-origin-opener-policy/](html-cross-origin-opener-policy-testharness/README.md) | 161 | 10 | 46 | 11 | 114 | 36 | 0 | 69 |
| [html/browsers/the-window-object/open-close/](html-browsers-the-window-object-open-close-testharness/README.md) | 32 | 5 | 5 | 12 | 26 | 0 | 0 | 23 |

Native executable SHA-256 is `97dafe099ff0eab4fce384ca4609135e2bc423333da9816e3da9b69131f9eac5`.
