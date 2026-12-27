# Crowser 0.3.0-dev.70 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/df8d3f9dd5c7334784d8ac5c03ed83f4d4454447) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.60 report](../../0.3.0-dev.60/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.60 | 0.3.0-dev.70 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/cssom/](css-cssom-testharness/README.md) | 270 | 144 | 162 | 200 | 232 | 18 | 0 | 78 |
| [css/css-properties-values-api/](css-css-properties-values-api-testharness/README.md) | 107 | 8 | 31 | 23 | 63 | 23 | 0 | 33 |

Native executable SHA-256 is `5647b125f526e5898e5a54e37bbf04874ddc752817b92e39071a2015183568fa`.
