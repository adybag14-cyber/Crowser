# Crowser 0.3.0-dev.100 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/40be29c79e260a2dd0161b7c621a6014099fd82a) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.100 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/cssom-view/](css-cssom-view-testharness/README.md) | 233 | 95 | 115 | 150 | 191 | 22 | 2 | 81 |
| [css/css-scroll-snap/](css-css-scroll-snap-testharness/README.md) | 138 | 82 | 84 | 75 | 112 | 2 | 0 | 30 |

Native executable SHA-256 is `062b93c952c2dbc0f0d2f2cea98532b14a1291a824c6fc9e1fe0084b684427fb`.
