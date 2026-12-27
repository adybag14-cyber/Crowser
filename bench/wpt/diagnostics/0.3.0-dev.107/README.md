# Crowser 0.3.0-dev.107 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/08eb1c7f88e56a9d45270f179967b6a19c57e465) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.107 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [dom/nodes/](dom-nodes-testharness/README.md) | 433 | 322 | 322 | 362 | 390 | 2 | 2 | 77 |
| [shadow-dom/](shadow-dom-testharness/README.md) | 148 | 86 | 86 | 119 | 135 | 2 | 2 | 58 |

Native executable SHA-256 is `044bc36105782604658c565a483d80e75e01664b039601dfe01526671a59c069`.
