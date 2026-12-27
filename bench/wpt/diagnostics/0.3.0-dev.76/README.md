# Crowser 0.3.0-dev.76 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/25584da9c0a49b86a7049e4cb827263d6ec6a1a0) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.65 report](../../0.3.0-dev.65/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.65 | 0.3.0-dev.76 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/cross-origin-opener-policy/](html-cross-origin-opener-policy-testharness/README.md) | 161 | 10 | 35 | 11 | 114 | 26 | 1 | 80 |
| [html/semantics/document-metadata/the-meta-element/](html-semantics-document-metadata-the-meta-element-testharness/README.md) | 38 | 6 | 24 | 18 | 36 | 18 | 0 | 12 |

Native executable SHA-256 is `270a53f28a5e93cf45f5833b7681faafa0e01a50c4a9e97a2b013a477be8662b`.
