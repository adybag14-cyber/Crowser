# Crowser 0.3.0-dev.122 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/213667b7d77f5c0dead5c8f138d1813527b5ffb1) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.116 report](../../0.3.0-dev.116/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.116 | 0.3.0-dev.122 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/canvas/offscreen/manual/](html-canvas-offscreen-manual-testharness/README.md) | 27 | 10 | 13 | 20 | 23 | 5 | 2 | 10 |
| [html/canvas/element/manual/imagebitmap/](html-canvas-element-manual-imagebitmap-testharness/README.md) | 23 | 7 | 9 | 9 | 15 | 2 | 0 | 8 |

Native executable SHA-256 is `4f88624717fc062d9c298dcfac3c32ba3326f69d3a3a3670fc94e0722f44f97c`.
