# Crowser 0.3.0-dev.102 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/f8ba1a96b2f12e53173d854988596aaa52615960) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.102 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-anchor-position/](css-css-anchor-position-testharness/README.md) | 270 | 78 | 80 | 35 | 251 | 7 | 5 | 175 |
| [css/cssom/](css-cssom-testharness/README.md) | 270 | 162 | 171 | 200 | 232 | 9 | 0 | 70 |

Native executable SHA-256 is `67811b3443bea7075fd2a8e98abca9c50028e0073feb8043ae0a2208ddfbf2c5`.
