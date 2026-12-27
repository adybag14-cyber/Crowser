# Crowser 0.3.0-dev.101 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/9b9c9c6b199e90645140ccfb5c25b0519638bc86) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.101 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-values/](css-css-values-testharness/README.md) | 279 | 133 | 140 | 150 | 212 | 7 | 0 | 81 |
| [dom/nodes/](dom-nodes-testharness/README.md) | 433 | 322 | 322 | 362 | 390 | 2 | 2 | 77 |

Native executable SHA-256 is `321301a7f3a2dafe8b33654fed2f3e7d18b669ca2fac5f63e5cb297eb333bcce`.
