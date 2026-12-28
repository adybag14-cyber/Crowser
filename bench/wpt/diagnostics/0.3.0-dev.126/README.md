# Crowser 0.3.0-dev.126 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/43633ac6753b4d134b0ff7ecffe47cf7d24b4d26) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.116 report](../../0.3.0-dev.116/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.116 | 0.3.0-dev.126 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/semantics/scripting-1/the-script-element/](html-semantics-scripting-1-the-script-element-testharness/README.md) | 517 | 340 | 358 | 360 | 456 | 18 | 0 | 120 |
| [fetch/metadata/](fetch-metadata-testharness/README.md) | 82 | 17 | 20 | 33 | 55 | 3 | 0 | 35 |

Native executable SHA-256 is `f48b43cf30aeee7dde5843275dbf202602aa2b2b310877d330da623a2e6c7caf`.
