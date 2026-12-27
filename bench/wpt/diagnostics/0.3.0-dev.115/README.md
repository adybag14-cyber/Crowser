# Crowser 0.3.0-dev.115 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/cfbbd7f45931d95bfa383201ed544513204161c6) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.106 report](../../0.3.0-dev.106/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.106 | 0.3.0-dev.115 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-text-decor/](css-css-text-decor-testharness/README.md) | 48 | 36 | 40 | 31 | 39 | 6 | 2 | 3 |
| [css/css-ruby/](css-css-ruby-testharness/README.md) | 23 | 10 | 11 | 11 | 15 | 1 | 0 | 4 |

## Visual

| Directory | Files | 0.3.0-dev.106 | 0.3.0-dev.115 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [css/css-text-decor/](css-css-text-decor-reftest/README.md) | 338 | 123 | 239 | 131 | 231 | 147 | 31 | 49 |
| [css/css-ruby/](css-css-ruby-reftest/README.md) | 143 | 42 | 36 | 33 | 65 | 4 | 10 | 34 |

Native executable SHA-256 is `f964a39cf73d7be88c602446a4726407574c92094cd7c4c250e945d548d48a6d`.
