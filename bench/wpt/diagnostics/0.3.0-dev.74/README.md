# Crowser 0.3.0-dev.74 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/6b1281a85c5d3d2d541ffe685e8461e2435a1b5b) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.65 report](../../0.3.0-dev.65/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.65 | 0.3.0-dev.74 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-animations/](css-css-animations-testharness/README.md) | 109 | 62 | 68 | 71 | 96 | 6 | 0 | 30 |
| [css/css-transitions/](css-css-transitions-testharness/README.md) | 111 | 53 | 69 | 72 | 94 | 18 | 2 | 27 |
| [dom/nodes/moveBefore/](dom-nodes-moveBefore-testharness/README.md) | 73 | 43 | 50 | 59 | 67 | 7 | 0 | 20 |

Native executable SHA-256 is `330e6556b67cbf60ca41ca370f2b0e50699d626d9539c2cc4b532031542619db`.
