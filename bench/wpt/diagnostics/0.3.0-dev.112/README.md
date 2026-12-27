# Crowser 0.3.0-dev.112 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/466a5c87b7b92b27f5c90d317d6f76623166106c) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.112 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/cssom-view/](css-cssom-view-testharness/README.md) | 233 | 95 | 122 | 150 | 191 | 29 | 2 | 74 |
| [css/cssom/](css-cssom-testharness/README.md) | 270 | 162 | 177 | 200 | 232 | 15 | 0 | 64 |

Native executable SHA-256 is `2c723da2ad17035ad838fe485ba36b29310453d2348b3bfac7e3bd2f2b322618`.
