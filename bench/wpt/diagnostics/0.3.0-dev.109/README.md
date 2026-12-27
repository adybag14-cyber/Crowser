# Crowser 0.3.0-dev.109 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/8d11a3d28cf47994621777a05d54d56f49b9571e) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.109 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/cssom/](css-cssom-testharness/README.md) | 270 | 162 | 177 | 200 | 232 | 15 | 0 | 64 |
| [css/cssom-view/](css-cssom-view-testharness/README.md) | 233 | 95 | 115 | 150 | 191 | 22 | 2 | 81 |

Native executable SHA-256 is `e17c76a9e9db51ee5097de6f48b613d8d5f40f2141007954bbdb8455f0514e00`.
