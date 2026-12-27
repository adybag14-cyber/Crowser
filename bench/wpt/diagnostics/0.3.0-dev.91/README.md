# Crowser 0.3.0-dev.91 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/c08dfb16f80b29d66c2518053f9df4c85f6f5cef) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.85 report](../../0.3.0-dev.85/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Visual

| Directory | Files | 0.3.0-dev.85 | 0.3.0-dev.91 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-break/](css-css-break-reftest/README.md) | 1098 | 373 | 437 | 139 | 926 | 75 | 11 | 493 |
| [css/css-multicol/](css-css-multicol-reftest/README.md) | 469 | 262 | 269 | 227 | 459 | 8 | 1 | 191 |

Native executable SHA-256 is `6a7dc40fa161958218e0a641238432e9f178548a4924e3ac93c0fe6a7563f189`.
