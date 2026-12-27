# Crowser 0.3.0-dev.95 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/65de2bed8a83023478e33b957aea639f8a747782) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Visual

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.95 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-grid/abspos/](css-css-grid-abspos-reftest/README.md) | 150 | 95 | 137 | 129 | 148 | 42 | 0 | 12 |
| [css/css-position/](css-css-position-reftest/README.md) | 246 | 113 | 114 | 190 | 241 | 3 | 2 | 131 |
| [css/css-flexbox/abspos/](css-css-flexbox-abspos-reftest/README.md) | 29 | 25 | 28 | 27 | 29 | 3 | 0 | 1 |

Native executable SHA-256 is `18843b555b7fa190ddf1a1ae401c239d92bd245453ada0892287ceaa349f6858`.
