# Crowser 0.3.0-dev.93 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/0b5402da1dc0714d217ae1aa2674fd82223793b6) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.93 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-multicol/](css-css-multicol-testharness/README.md) | 96 | 57 | 60 | 49 | 89 | 6 | 3 | 30 |

## Visual

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.93 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-break/](css-css-break-reftest/README.md) | 1098 | 373 | 509 | 139 | 926 | 148 | 12 | 424 |
| [css/css-multicol/](css-css-multicol-reftest/README.md) | 469 | 262 | 289 | 227 | 459 | 27 | 0 | 171 |
| [css/css-text/](css-css-text-reftest/README.md) | 1651 | 986 | 1057 | 1055 | 1349 | 77 | 6 | 326 |

Native executable SHA-256 is `04d875243618d2083cb8fd5b8d8ffae9e01731367303ecf0e7eef0530a300d7e`.
