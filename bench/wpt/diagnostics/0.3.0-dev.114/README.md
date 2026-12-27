# Crowser 0.3.0-dev.114 directory comparisons

The [independent debug build](https://github.com/adybag14-cyber/Crowser/commit/91bbbd27dd29cce4edc1a0753c74bf70e3833fdf) ran the complete directories below on Linux x64. They cover recent engine changes. The selection is not representative of the entire suite. There is no extrapolation to an overall score.

The [full 0.3.0-dev.106 report](../../0.3.0-dev.106/README.md) supplies the baseline, Blood and Chromium controls. Gained and lost files are relative to that Rust baseline. The last column counts files Chromium passed that this build missed. Click a directory for per-file outcomes, including deadlines.

## Functional

| Directory | Files | 0.3.0-dev.106 | 0.3.0-dev.114 | Blood 0.1.1 | Chromium 151 | Gained | Lost | Missing Chromium passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [fetch/api/body/](fetch-api-body-testharness/README.md) | 8 | 4 | 8 | 8 | 4 | 4 | 0 | 0 |
| [fetch/api/headers/](fetch-api-headers-testharness/README.md) | 52 | 40 | 41 | 52 | 52 | 4 | 3 | 11 |
| [fetch/api/response/](fetch-api-response-testharness/README.md) | 100 | 80 | 82 | 94 | 85 | 4 | 2 | 12 |
| [fetch/api/request/](fetch-api-request-testharness/README.md) | 97 | 78 | 78 | 81 | 77 | 0 | 0 | 11 |

Native executable SHA-256 is `51736f0472bfe5b8971365a4911f5f3a4f48976ace2e4f0a0f8faa67a2c07ad6`.
