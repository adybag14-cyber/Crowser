# Crowser 0.3.0-dev.85 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/1454fd5562b2f59db004a16153786537a30304c4) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.72 report](../../0.3.0-dev.72/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.72 | 0.3.0-dev.85 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [domparsing/](domparsing-testharness/README.md) | 98 | 24 | 30 | 34 | 41 | 6 | 0 | 11 |
| [html/browsers/history/the-location-interface/](html-browsers-history-the-location-interface-testharness/README.md) | 66 | 29 | 34 | 43 | 52 | 5 | 0 | 20 |

Native executable SHA-256 is `62b68be7292813f4bdc0a2c8b7446c7f15b82bf0769022082b28d6d4b720048c`.
