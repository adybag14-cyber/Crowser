# Crowser 0.3.0-dev.132 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/19321bf76ab2a33f903072d80aea8d7b606b6eca) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.116 report](../../0.3.0-dev.116/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.116 | 0.3.0-dev.132 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-transitions/](css-css-transitions-testharness/README.md) | 111 | 76 | 76 | 72 | 94 | 1 | 1 | 21 |
| [css/css-animations/](css-css-animations-testharness/README.md) | 109 | 69 | 69 | 71 | 96 | 0 | 0 | 29 |

Native executable SHA-256 is `f713215608a29d85331c5b64ef068d6a4bce00e7e6b75ceb0240a67bb1146422`.
