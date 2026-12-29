# WPT on the Crowser 0.3.0 Linux musl x64 download

The [static Linux release](https://github.com/adybag14-cyber/Crowser/releases/download/v0.3.0/crowser-0.3.0-linux-musl-x64.tar.gz) ran all 50,743 selected files separately from the [CPU-native executable](README.md). Each row uses the same [fresh Blood and Chrome controls](RECHECK.md) as the main release comparison. No outcome from this run replaces one from the native run.

| Group | Files | Native CPU | musl download | Blood 0.1.1 | Chrome 151 | Chrome passes missed by musl |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Functional files | 21,686 | 16,390 | 16,388 | 14,866 | 18,723 | 3,350 |
| Visual references | 27,375 | 19,160 | 19,159 | 17,768 | 23,530 | 5,280 |
| Crash checks | 1,682 | 1,682 | 1,681 | 1,682 | 1,639 | 1 |

## Changes on matching files

| Group | Native only | musl only | musl timeouts | musl errors | musl white matches |
| --- | ---: | ---: | ---: | ---: | ---: |
| Functional files | 9 | 7 | 739 | 18 | 0 |
| Visual references | 1 | 0 | 63 | 1 | 420 |
| Crash checks | 1 | 0 | 0 | 1 | 0 |

Both executables ran on Linux x64 with the same 800 × 600 viewport, manifest, test servers, worker counts and time limits. The runs differ in compiler patch version, CPU target, C library and scheduling. Those differences cannot be disentangled from this comparison. White matches count toward the visual total. Crash checks measure completion within the time limit.

## Follow-up on the SVG filter case

The package missed [fecomponenttransfer-tablevalues-crash.html](https://github.com/web-platform-tests/wpt/blob/38815ba225aac5315b7a87d3f9e300f48053e2e7/css/filter-effects/crashtests/fecomponenttransfer-tablevalues-crash.html) both in the full run and on a one-worker repeat. The runner reported command errors at 9.009 s and 9.026 s. With the original HTML supplied directly, the same 1 GiB address-space limit and a longer external deadline, the native CPU executable returned a PNG. The musl executable aborted with an allocation failure. A separate direct musl run with a 2 GiB address-space limit completed. This change in conditions does not count toward the package score. The address-space limit includes reserved mappings and differs from RSS.

## Verified input

- Source `4865f40ccf38f4ac743affdcefbc20fcd239fff4`
- Archive SHA-256 `42a061e1dfbfa334367ed3aaa266596853da69175b66ebcb39badc677f655b79`
- Executable SHA-256 `53e88b59ddeda2c874a86304cac3da35d5a04bb39bd5744a7f8e5fded01112d8`

[Per-file results](musl.csv.gz) · [Package records](../../dev/0.3.0-downloads.json) · [Timings](../../dev/0.3.0-portable.md) · [Reproduction](../../../tests/wpt/README.md#linux-musl-download)
