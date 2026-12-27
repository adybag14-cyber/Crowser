# Crowser 0.3.0-dev.57 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/a165bf8dc993130723b06fcecc74db82ac624f33) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.49 report](../../0.3.0-dev.49/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.49 | 0.3.0-dev.57 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/browsers/browsing-the-web/navigating-across-documents/](html-browsers-browsing-the-web-navigating-across-documents-testharness/README.md) | 135 | 9 | 48 | 71 | 111 | 39 | 0 | 66 |
| [html/browsers/history/](html-browsers-history-testharness/README.md) | 144 | 48 | 61 | 107 | 117 | 13 | 0 | 56 |
| [html/browsers/browsing-the-web/history-traversal/](html-browsers-browsing-the-web-history-traversal-testharness/README.md) | 59 | 9 | 15 | 35 | 48 | 6 | 0 | 33 |
| [html/browsers/browsing-the-web/overlapping-navigations-and-traversals/](html-browsers-browsing-the-web-overlapping-navigations-and-traversals-testharness/README.md) | 25 | 1 | 2 | 11 | 18 | 1 | 0 | 16 |

Native executable SHA-256 is `0467b72cc60410c6d740245d26a1201a875cb8feb39c1c50291bb025e563c99b`.
