# Crowser 0.3.0-dev.134 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/84b694654d86a56240486fc9feb931739ac5b945) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.133 report](../../0.3.0-dev.133/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.133 | 0.3.0-dev.134 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/cssom/](css-cssom-testharness/README.md) | 270 | 176 | 177 | 200 | 232 | 1 | 0 | 64 |
| [html/semantics/links/following-hyperlinks/](html-semantics-links-following-hyperlinks-testharness/README.md) | 2 | 0 | 2 | 1 | 2 | 2 | 0 | 0 |

Native executable SHA-256 is `75e436a7254e63f25f2f8d420e583c3b5c3ecc9e3673cfdfacb83a2b7361b476`.
