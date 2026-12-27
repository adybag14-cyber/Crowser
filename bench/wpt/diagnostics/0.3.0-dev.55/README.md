# Crowser 0.3.0-dev.55 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/5143a70caa81fdc8481dfd1e5656d16a6163d363) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.49 report](../../0.3.0-dev.49/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.49 | 0.3.0-dev.55 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/browsers/origin/origin-keyed-agent-clusters/](html-browsers-origin-origin-keyed-agent-clusters-testharness/README.md) | 75 | 0 | 61 | 67 | 34 | 61 | 0 | 11 |
| [html/semantics/embedded-content/the-iframe-element/](html-semantics-embedded-content-the-iframe-element-testharness/README.md) | 137 | 48 | 62 | 100 | 126 | 14 | 0 | 66 |
| [custom-elements/](custom-elements-testharness/README.md) | 217 | 88 | 87 | 123 | 180 | 0 | 1 | 100 |

Native executable SHA-256 is `993e5e03e89729fdae102b13c500cebfe4f9b35e388796ddccd6cb75317e0ec1`.
