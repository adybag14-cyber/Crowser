# Crowser 0.3.0-dev.106 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/20209862123f37356b87bae744eefd6bbd28452a) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.106 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-anchor-position/](css-css-anchor-position-testharness/README.md) | 270 | 78 | 123 | 35 | 251 | 49 | 4 | 134 |

## Visual

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.106 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-anchor-position/](css-css-anchor-position-reftest/README.md) | 242 | 77 | 117 | 19 | 212 | 43 | 3 | 108 |

Native executable SHA-256 is `9b93224ed11f0e90180566a0f5574430bb662b5876a864a5e3d31fd10a2d5dfc`.
