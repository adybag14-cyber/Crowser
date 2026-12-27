# Crowser 0.3.0-dev.88 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/7a1b861d26bdd80dd86e1d1c441fb0a46d38aa25) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Visual

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.88 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-sizing/](css-css-sizing-reftest/README.md) | 583 | 322 | 349 | 424 | 507 | 27 | 0 | 173 |
| [css/css-grid/grid-items/](css-css-grid-grid-items-reftest/README.md) | 201 | 152 | 156 | 169 | 201 | 4 | 0 | 45 |

Native executable SHA-256 is `e33351c564cebf82958feea896733af58868b3aa97f6d6bc66f01d4e69ad64de`.
