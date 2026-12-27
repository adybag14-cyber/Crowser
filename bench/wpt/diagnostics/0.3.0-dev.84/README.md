# Crowser 0.3.0-dev.84 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/3416f964c3dc49696a2827dfaa7f898f9344c1cc) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.72 report](../../0.3.0-dev.72/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.72 | 0.3.0-dev.84 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-color-adjust/](css-css-color-adjust-testharness/README.md) | 16 | 8 | 10 | 4 | 9 | 2 | 0 | 0 |
| [css/css-typed-om/](css-css-typed-om-testharness/README.md) | 340 | 214 | 248 | 245 | 211 | 34 | 0 | 17 |
| [css/css-text/parsing/](css-css-text-parsing-testharness/README.md) | 99 | 57 | 69 | 66 | 68 | 12 | 0 | 2 |

Native executable SHA-256 is `ab5f92659b4f908edbdfee8e316be0b99ffda6ed8b296ef197bbe684042c51d3`.
