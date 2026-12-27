# Crowser 0.3.0-dev.56 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/b2757cf4571f4fc762ce70de7c2277cfc5024413) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.49 report](../../0.3.0-dev.49/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.49 | 0.3.0-dev.56 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/canvas/element/drawing-rectangles-to-the-canvas/](html-canvas-element-drawing-rectangles-to-the-canvas-testharness/README.md) | 32 | 30 | 32 | 32 | 32 | 2 | 0 | 0 |
| [html/canvas/offscreen/drawing-rectangles-to-the-canvas/](html-canvas-offscreen-drawing-rectangles-to-the-canvas-testharness/README.md) | 64 | 60 | 64 | 64 | 64 | 4 | 0 | 0 |
| [html/semantics/embedded-content/the-iframe-element/](html-semantics-embedded-content-the-iframe-element-testharness/README.md) | 137 | 48 | 86 | 100 | 126 | 38 | 0 | 45 |
| [html/browsers/windows/](html-browsers-windows-testharness/README.md) | 53 | 3 | 31 | 39 | 48 | 28 | 0 | 18 |
| [html/browsers/browsing-the-web/navigating-across-documents/replace-before-load/](html-browsers-browsing-the-web-navigating-across-documents-replace-before-load-testharness/README.md) | 35 | 0 | 0 | 22 | 32 | 0 | 0 | 32 |
| [html/browsers/browsing-the-web/remote-context-helper-tests/](html-browsers-browsing-the-web-remote-context-helper-tests-testharness/README.md) | 34 | 3 | 28 | 29 | 33 | 25 | 0 | 5 |

Native executable SHA-256 is `7c5e2a5f6254c8a63108a107956f83732aad59bf14b392abb8fd65f7f00cdafb`.
