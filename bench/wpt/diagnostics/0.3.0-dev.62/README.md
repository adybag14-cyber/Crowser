# Crowser 0.3.0-dev.62 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/083c76b6fbfc015c6ad94359066d463a3d096403) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.56 report](../../0.3.0-dev.56/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.56 | 0.3.0-dev.62 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/semantics/embedded-content/the-canvas-element/](html-semantics-embedded-content-the-canvas-element-testharness/README.md) | 68 | 40 | 64 | 57 | 65 | 24 | 0 | 3 |
| [html/semantics/embedded-content/the-img-element/](html-semantics-embedded-content-the-img-element-testharness/README.md) | 127 | 46 | 66 | 84 | 108 | 20 | 0 | 46 |

Native executable SHA-256 is `c87212f73cfd3a2759a0e81ff61fa4edfb04ed60a99f2bd96e6e66f9eb588956`.
