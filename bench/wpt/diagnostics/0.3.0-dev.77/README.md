# Crowser 0.3.0-dev.77 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/2c45b3c1e05a59094e8c37dd449fa57204ad3750) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.65 report](../../0.3.0-dev.65/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.65 | 0.3.0-dev.77 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-typed-om/](css-css-typed-om-testharness/README.md) | 340 | 214 | 243 | 245 | 211 | 29 | 0 | 21 |
| [html/semantics/document-metadata/the-meta-element/](html-semantics-document-metadata-the-meta-element-testharness/README.md) | 38 | 6 | 33 | 18 | 36 | 27 | 0 | 3 |

Native executable SHA-256 is `21546361ce14592aa454b007d3828df030910345ef1c4a3440e64b3b5aad9ef9`.
