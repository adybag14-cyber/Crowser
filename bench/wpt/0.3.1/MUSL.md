# Crowser 0.3.1 Linux musl x64 release checks

The [portable package](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.1/crowser-0.3.1-linux-musl-x64.tar.gz) ran all 50,743 selected WPT files. The [repeated controls](../0.3.1-dev.16/RECHECK.md) supply Blood and Chrome results for the same IDs. All Crowser numbers in this table come from the packaged executable.

| Group | Files | Crowser package | Blood 0.1.1 | Chrome 151 | Missed vs Blood | Missed vs Chrome |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 16,633 | 14,866 | 18,723 | 1,524 | 3,122 |
| Visual references | 27,375 | 19,384 | 17,768 | 23,530 | 2,454 | 5,069 |
| Crash checks | 1,682 | 1,681 | 1,682 | 1,639 | 1 | 1 |

| Group | White passes | Timeouts | Errors |
| --- | ---: | ---: | ---: |
| Functional files | 0 | 723 | 8 |
| Visual references | 301 | 62 | 1 |
| Crash checks | 0 | 0 | 1 |

A miss means that the reference passed a file and the package did not. Visual matches include all-white images. Crash checks require a capture within the original limits. The isolated Linux x64 lab uses an 800 × 600 viewport. File errors and timeouts stay in the denominators. The native CPU build is measured separately.

## Verified input

- Source `bd005ab2f24b6c761b5279341513ce72752b49a9`
- Archive SHA-256 `5b09188b9bed1c22b80fffad64622a70a8e6d01b901613e3c836f033ddb66652`
- Executable SHA-256 `49807c4035e0b334c1bcf39e33503fef63bfb2a57674558a2f9714b2dfb6548a`

[Per-file results](musl.csv.gz) · [Package records](../../dev/0.3.1-downloads.json) · [Reproduction](../../../tests/wpt/README.md#linux-musl-download)
