# Crowser 0.3.0-dev.125 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/f42a10930ae213abca00cc572eaad316186b9458) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.116 report](../../0.3.0-dev.116/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.116 | 0.3.0-dev.125 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-grid/alignment/](css-css-grid-alignment-testharness/README.md) | 285 | 203 | 214 | 122 | 285 | 11 | 0 | 71 |
| [css/css-grid/grid-items/](css-css-grid-grid-items-testharness/README.md) | 53 | 25 | 25 | 23 | 50 | 0 | 0 | 25 |

## Visual

| Directory | Files | 0.3.0-dev.116 | 0.3.0-dev.125 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-grid/alignment/](css-css-grid-alignment-reftest/README.md) | 163 | 103 | 108 | 104 | 161 | 5 | 0 | 53 |
| [css/css-grid/grid-items/](css-css-grid-grid-items-reftest/README.md) | 201 | 159 | 161 | 169 | 201 | 2 | 0 | 40 |

Native executable SHA-256 is `cccef2d85dfd477bf96181aeafcdad912de6532b3b3fe64f9d3e163275f9966a`.
