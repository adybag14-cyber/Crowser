# Crowser 0.3.0-dev.123 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/e1ff2e895cf2a30260ed471e301259b75194eb6e) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.116 report](../../0.3.0-dev.116/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.116 | 0.3.0-dev.123 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/canvas/element/fill-and-stroke-styles/](html-canvas-element-fill-and-stroke-styles-testharness/README.md) | 268 | 252 | 265 | 256 | 255 | 15 | 2 | 3 |
| [html/canvas/offscreen/fill-and-stroke-styles/](html-canvas-offscreen-fill-and-stroke-styles-testharness/README.md) | 503 | 478 | 503 | 501 | 487 | 25 | 0 | 0 |

Native executable SHA-256 is `7b1bd1957c0a13e36c79385c0837cdab86bc766afadb45ae8a6fc7abb9d1e43a`.
