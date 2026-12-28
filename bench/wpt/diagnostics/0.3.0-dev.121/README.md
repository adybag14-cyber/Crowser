# Crowser 0.3.0-dev.121 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/70b25f385932451c34d314c0ba92ce09f0a47fbc) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.116 report](../../0.3.0-dev.116/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.116 | 0.3.0-dev.121 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-view-transitions/](css-css-view-transitions-testharness/README.md) | 161 | 44 | 49 | 10 | 133 | 6 | 1 | 93 |

## Visual

| Directory | Files | 0.3.0-dev.116 | 0.3.0-dev.121 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-view-transitions/](css-css-view-transitions-reftest/README.md) | 317 | 66 | 169 | 16 | 298 | 106 | 3 | 139 |

Native executable SHA-256 is `01f9a4fad4953e65bcd43496ec37eb2bf91f6620a7e5643aed8c3355dbcd06c4`.
