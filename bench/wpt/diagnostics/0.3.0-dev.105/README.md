# Crowser 0.3.0-dev.105 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/8c2cf024eb1b7463b748d81df4899b2d436bd944) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Visual

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.105 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-writing-modes/forms/](css-css-writing-modes-forms-reftest/README.md) | 70 | 4 | 45 | 27 | 70 | 41 | 0 | 25 |
| [css/css-ui/](css-css-ui-reftest/README.md) | 957 | 874 | 873 | 902 | 921 | 0 | 1 | 58 |

Native executable SHA-256 is `f8c1d00b55999ef9e3f11d0d92584b41f6bd11594bf73dc087f5b0b377b95332`.
