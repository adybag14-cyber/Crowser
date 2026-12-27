# Crowser 0.3.0-dev.92 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/dbfa0fad86f5b2d8aa66ea8a251984fdb2fb4b8a) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Visual

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.92 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-break/](css-css-break-reftest/README.md) | 1098 | 373 | 503 | 139 | 926 | 148 | 18 | 430 |
| [css/css-multicol/](css-css-multicol-reftest/README.md) | 469 | 262 | 271 | 227 | 459 | 10 | 1 | 189 |

Native executable SHA-256 is `3a8c3a9d1021dc8ae29c2d3cb43bcdc0d3e3b7dfe4de79d8eadbbaa96e7053e8`.
