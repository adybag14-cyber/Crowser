# Crowser 0.3.0-dev.49 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/b96558126bfaf7e64f4006589054b2c615036b88) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.40 report](../../0.3.0-dev.40/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.40 | 0.3.0-dev.49 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/canvas/element/text/](html-canvas-element-text-testharness/README.md) | 94 | 73 | 80 | 86 | 85 | 11 | 4 | 13 |
| [html/canvas/offscreen/text/](html-canvas-offscreen-text-testharness/README.md) | 175 | 144 | 160 | 129 | 160 | 18 | 2 | 14 |

Native executable SHA-256 is `3a33dea4807d7ba1da3fb7da156a7d6d2181edad97c9981d3cc9c2a4b7f82c7c`.
