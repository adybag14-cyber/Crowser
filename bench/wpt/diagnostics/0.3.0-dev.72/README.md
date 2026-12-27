# Crowser 0.3.0-dev.72 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/b0162853fca7ae47b377f24bb1d014d8a2e50474) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.65 report](../../0.3.0-dev.65/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.65 | 0.3.0-dev.72 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/semantics/embedded-content/the-audio-element/](html-semantics-embedded-content-the-audio-element-testharness/README.md) | 14 | 3 | 14 | 8 | 14 | 11 | 0 | 0 |
| [html/semantics/embedded-content/the-video-element/](html-semantics-embedded-content-the-video-element-testharness/README.md) | 25 | 10 | 14 | 10 | 23 | 4 | 0 | 9 |

Native executable SHA-256 is `0ef795351a6109fc94c2202bc80306a08f236e23c987091cd202277de57ddb2e`.
