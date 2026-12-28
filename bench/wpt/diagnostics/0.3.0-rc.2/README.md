# Crowser 0.3.0-rc.2 directory comparisons

The [independent release build](https://github.com/adybag14-cyber/Crowser/commit/8bae5f377f19db613880aaf91eece97ef5fa3c5b) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.135 report](../../0.3.0-dev.135/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.135 | 0.3.0-rc.2 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [xhr/](xhr-testharness/README.md) | 444 | 351 | 404 | 357 | 412 | 53 | 0 | 26 |
| [fetch/api/basic/](fetch-api-basic-testharness/README.md) | 121 | 84 | 87 | 115 | 102 | 3 | 0 | 29 |
| [fetch/api/response/](fetch-api-response-testharness/README.md) | 100 | 84 | 88 | 94 | 85 | 4 | 0 | 6 |
| [fetch/api/request/](fetch-api-request-testharness/README.md) | 97 | 78 | 79 | 81 | 77 | 1 | 0 | 10 |

Native executable SHA-256 is `b60ea355337d2e84ba86cf3b5c9ddccf7ea389bcd66a845180985dd9e42e1a9f`.
