# Crowser 0.3.0-dev.67 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/a980d47d9fa5bf53677e02db774a283d241b077d) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.60 report](../../0.3.0-dev.60/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.60 | 0.3.0-dev.67 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/webappapis/dynamic-markup-insertion/](html-webappapis-dynamic-markup-insertion-testharness/README.md) | 166 | 97 | 111 | 123 | 161 | 14 | 0 | 51 |
| [html/syntax/parsing/](html-syntax-parsing-testharness/README.md) | 237 | 185 | 181 | 226 | 199 | 1 | 5 | 26 |
| [html/browsers/history/](html-browsers-history-testharness/README.md) | 144 | 61 | 67 | 107 | 117 | 6 | 0 | 51 |

Native executable SHA-256 is `9e6fa65beed4c5deaab2f7b08477d102f3ba5b7957c2377b6695a1f6daa58ce9`.
