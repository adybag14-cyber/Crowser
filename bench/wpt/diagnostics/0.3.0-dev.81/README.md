# Crowser 0.3.0-dev.81 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/1960fdd57181137f69b7e23caa01464ac50cc385) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.72 report](../../0.3.0-dev.72/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.72 | 0.3.0-dev.81 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [storage/](storage-testharness/README.md) | 27 | 0 | 16 | 15 | 27 | 16 | 0 | 11 |
| [webstorage/](webstorage-testharness/README.md) | 57 | 36 | 40 | 49 | 52 | 4 | 0 | 14 |

Native executable SHA-256 is `b8a7e464fced11b6d8802dd149f93cbb04e72397d489436efbc610f6df77201a`.
