# Crowser 0.3.0-dev.79 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/99d1992571c1c32c6c57a716f6a8b377a26e9191) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.72 report](../../0.3.0-dev.72/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.72 | 0.3.0-dev.79 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/semantics/scripting-1/the-template-element/](html-semantics-scripting-1-the-template-element-testharness/README.md) | 92 | 21 | 51 | 23 | 61 | 30 | 0 | 14 |
| [html/syntax/parsing/](html-syntax-parsing-testharness/README.md) | 237 | 186 | 186 | 226 | 199 | 4 | 4 | 26 |

Native executable SHA-256 is `ac14259ee130e4be4502390956b47288587ceb2f360218c9b6e352bf7d05c4e4`.
