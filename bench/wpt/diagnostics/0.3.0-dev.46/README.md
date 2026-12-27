# Crowser 0.3.0-dev.46 directory comparisons

The [independent release build](https://github.com/adybag14-cyber/Crowser/commit/a98914356b3bbbf1376f8435b7b85a28a322d013) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.40 report](../../0.3.0-dev.40/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.40 | 0.3.0-dev.46 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [html/syntax/](html-syntax-testharness/README.md) | 279 | 200 | 200 | 260 | 232 | 0 | 0 | 43 |
| [websockets/](websockets-testharness/README.md) | 712 | 531 | 669 | 536 | 665 | 139 | 1 | 22 |
| [css/css-transforms/](css-css-transforms-testharness/README.md) | 107 | 50 | 82 | 57 | 102 | 32 | 0 | 21 |
| [html/semantics/interactive-elements/the-dialog-element/](html-semantics-interactive-elements-the-dialog-element-testharness/README.md) | 41 | 2 | 31 | 26 | 35 | 29 | 0 | 8 |
| [html/semantics/popovers/](html-semantics-popovers-testharness/README.md) | 35 | 0 | 26 | 21 | 33 | 26 | 0 | 7 |
| [html/semantics/the-button-element/command-and-commandfor/](html-semantics-the-button-element-command-and-commandfor-testharness/README.md) | 16 | 0 | 11 | 5 | 14 | 11 | 0 | 3 |
| [custom-elements/](custom-elements-testharness/README.md) | 217 | 71 | 88 | 123 | 180 | 17 | 0 | 99 |
| [shadow-dom/](shadow-dom-testharness/README.md) | 148 | 83 | 86 | 119 | 135 | 3 | 0 | 58 |
| [css/css-shadow/](css-css-shadow-testharness/README.md) | 93 | 47 | 60 | 72 | 75 | 13 | 0 | 17 |

## Visual

| Directory | Files | 0.3.0-dev.40 | 0.3.0-dev.46 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-transforms/](css-css-transforms-reftest/README.md) | 796 | 532 | 578 | 655 | 790 | 46 | 0 | 214 |
| [html/semantics/interactive-elements/the-dialog-element/](html-semantics-interactive-elements-the-dialog-element-reftest/README.md) | 42 | 14 | 32 | 32 | 42 | 23 | 5 | 10 |
| [html/semantics/popovers/](html-semantics-popovers-reftest/README.md) | 17 | 4 | 15 | 15 | 17 | 12 | 1 | 2 |
| [css/css-shadow/](css-css-shadow-reftest/README.md) | 96 | 61 | 61 | 87 | 86 | 0 | 0 | 25 |

Native executable SHA-256 is `5a3a230ea229cb3bffcbf04b20544edbbcbe18dca595a49ab6e816507b1374d7`.
