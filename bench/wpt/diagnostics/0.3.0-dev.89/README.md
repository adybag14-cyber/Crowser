# Crowser 0.3.0-dev.89 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/bd894e9b8c6cd7fce43b4d4b37d51e0bdb370c5c) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.89 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/semantics/embedded-content/the-object-element/](html-semantics-embedded-content-the-object-element-testharness/README.md) | 17 | 6 | 10 | 6 | 16 | 4 | 0 | 6 |
| [html/browsers/browsing-the-web/navigating-across-documents/initial-empty-document/](html-browsers-browsing-the-web-navigating-across-documents-initial-empty-document-testharness/README.md) | 17 | 1 | 2 | 3 | 13 | 1 | 0 | 11 |

## Visual

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.89 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-writing-modes/](css-css-writing-modes-reftest/README.md) | 1174 | 511 | 649 | 652 | 1124 | 138 | 0 | 485 |
| [html/rendering/replaced-elements/](html-rendering-replaced-elements-reftest/README.md) | 65 | 41 | 42 | 46 | 61 | 1 | 0 | 21 |

Native executable SHA-256 is `8b6d96ffe040de62ee283cfe8b8aa68ab8a7d226823563fb4e3575316577bf33`.
