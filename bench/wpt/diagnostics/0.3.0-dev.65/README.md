# Crowser 0.3.0-dev.65 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/ac3fca49743af8376e0be9ac7ef45d022605dfb5) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.60 report](../../0.3.0-dev.60/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.60 | 0.3.0-dev.65 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/webappapis/dynamic-markup-insertion/](html-webappapis-dynamic-markup-insertion-testharness/README.md) | 166 | 97 | 102 | 123 | 161 | 5 | 0 | 60 |
| [html/semantics/embedded-content/the-iframe-element/](html-semantics-embedded-content-the-iframe-element-testharness/README.md) | 137 | 84 | 87 | 100 | 126 | 3 | 0 | 44 |

Native executable SHA-256 is `18e0a9e96ce0821bbd8a59675f7362e3813accda2eec5fa0f8523b1ff232022a`.
