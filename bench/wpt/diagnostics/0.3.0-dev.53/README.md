# Crowser 0.3.0-dev.53 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/04bdc3a34ffc8637ba4aba4219d8332e024e8b0b) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.40 report](../../0.3.0-dev.40/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.40 | 0.3.0-dev.53 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/browsers/origin/](html-browsers-origin-testharness/README.md) | 147 | 18 | 87 | 101 | 93 | 69 | 0 | 42 |
| [html/browsers/windows/](html-browsers-windows-testharness/README.md) | 53 | 3 | 31 | 39 | 48 | 28 | 0 | 18 |

Native executable SHA-256 is `4fcb55eea94699a18a6fe67d76eb263a37f38e485484c4329847c1707fbd7606`.
