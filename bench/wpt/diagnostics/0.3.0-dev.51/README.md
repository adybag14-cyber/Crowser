# Crowser 0.3.0-dev.51 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/23b52d2545ffa6ee571d2c24cdb82384d339d8bb) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.40 report](../../0.3.0-dev.40/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.40 | 0.3.0-dev.51 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/browsers/windows/](html-browsers-windows-testharness/README.md) | 53 | 3 | 30 | 39 | 48 | 27 | 0 | 19 |
| [html/browsers/the-window-object/](html-browsers-the-window-object-testharness/README.md) | 95 | 19 | 27 | 44 | 79 | 8 | 0 | 54 |
| [html/browsers/history/the-location-interface/](html-browsers-history-the-location-interface-testharness/README.md) | 66 | 16 | 23 | 43 | 52 | 7 | 0 | 29 |
| [html/browsers/origin/cross-origin-objects/](html-browsers-origin-cross-origin-objects-testharness/README.md) | 19 | 0 | 12 | 13 | 17 | 12 | 0 | 5 |
| [html/browsers/history/the-history-interface/](html-browsers-history-the-history-interface-testharness/README.md) | 74 | 31 | 33 | 60 | 61 | 2 | 0 | 28 |

Native executable SHA-256 is `3580557a5077c6a61df68880adcf0e839c8235e0879519e30ce411f1c87f9cba`.
