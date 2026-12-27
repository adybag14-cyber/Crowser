# Crowser 0.3.0-dev.116 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/a4e483af2fa46c23bf52056adf5a6089447031e4) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.106 report](../../0.3.0-dev.106/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.106 | 0.3.0-dev.116 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-masking/hit-test/](css-css-masking-hit-test-testharness/README.md) | 8 | 1 | 8 | 0 | 6 | 7 | 0 | 0 |
| [css/cssom-view/](css-cssom-view-testharness/README.md) | 233 | 116 | 122 | 150 | 191 | 7 | 1 | 74 |

Native executable SHA-256 is `13ed1977065b5705a393cfc92c839996b22378ccbeebe842c16e318944c7e821`.
