# Crowser 0.3.0-dev.69 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/cb343c520430333b54a23dec5cbed9a329c5abd1) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.60 report](../../0.3.0-dev.60/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.60 | 0.3.0-dev.69 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/cssom/](css-cssom-testharness/README.md) | 270 | 144 | 154 | 200 | 232 | 10 | 0 | 85 |
| [html/dom/render-blocking/](html-dom-render-blocking-testharness/README.md) | 81 | 18 | 63 | 29 | 71 | 45 | 0 | 16 |

Native executable SHA-256 is `2e71303d946bc064be19f8277ba5f5f3bad20a59f05a79ab08c14db5d1534f75`.
