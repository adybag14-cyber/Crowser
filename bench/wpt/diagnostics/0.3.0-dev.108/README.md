# Crowser 0.3.0-dev.108 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/2612df2f2df132f042bfaa658f1598fd8061327f) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.108 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/semantics/forms/textfieldselection/](html-semantics-forms-textfieldselection-testharness/README.md) | 14 | 12 | 12 | 10 | 14 | 0 | 0 | 2 |
| [selection/](selection-testharness/README.md) | 104 | 72 | 68 | 83 | 99 | 0 | 4 | 32 |

Native executable SHA-256 is `2a5e5cd7419ee9c262295a50f07491f5c0bf7a3fbdbd8bfa08b87869bb7b40bd`.
