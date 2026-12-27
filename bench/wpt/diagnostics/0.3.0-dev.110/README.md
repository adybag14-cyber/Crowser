# Crowser 0.3.0-dev.110 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/87720d6adc912ff349a6a55d077bff68e68a0473) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.110 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [selection/](selection-testharness/README.md) | 104 | 72 | 80 | 83 | 99 | 13 | 5 | 21 |
| [html/semantics/forms/textfieldselection/](html-semantics-forms-textfieldselection-testharness/README.md) | 14 | 12 | 12 | 10 | 14 | 0 | 0 | 2 |

Native executable SHA-256 is `0e0644fe619453e295dd958c682675dffb1133f519b8ac1e07fddd90af6b5e3d`.
