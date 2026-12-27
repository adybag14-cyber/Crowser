# Crowser 0.3.0-dev.83 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/43ed7e9d6516a4fa3b77b1ade8c63bde99adf5ee) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.72 report](../../0.3.0-dev.72/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.72 | 0.3.0-dev.83 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/infrastructure/urls/](html-infrastructure-urls-testharness/README.md) | 109 | 39 | 63 | 55 | 84 | 24 | 0 | 28 |
| [url/](url-testharness/README.md) | 79 | 49 | 47 | 76 | 49 | 0 | 2 | 8 |

Native executable SHA-256 is `4186f66611497a64133c8f31eaf412f97fb4ebd6323ad44a415595ba0909a799`.
