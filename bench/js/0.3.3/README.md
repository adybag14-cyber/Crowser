# Crowser 0.3.3 baseline

This [fresh run against Blood 0.1.14 and Chrome for Testing 151](current/README.md) uses the v0.3.3 source at [b69be15](https://github.com/adybag14-cyber/Crowser/commit/b69be150f01edd6109a448bef3813dc59c0e166d). The native Linux x64 build used Rust 1.99.0, optimization level 3, fat LTO, one codegen unit, abort on panic and the host CPU. These measurements are separate from those in the [original release](https://github.com/adybag14-cyber/Crowser/releases/tag/v0.3.3).

| Comparison with Blood | Measured | Lower Crowser median | Crowser faster | Blood faster | Inconclusive |
| --- | ---: | ---: | ---: | ---: | ---: |
| Framework operations | 20 | 4 | 2 | 12 | 6 |
| Heavy interactions | 9 | 6 | 2 | 2 | 5 |

A verdict requires the complete 95% paired bootstrap interval to favor one browser. The framework run used 12 rounds per operation and the interaction run used 48. [Application outcomes](current/crowser-apps.json) matched all 92 expectations in Crowser. [Blood](current/blood-apps.json) and [Chrome](current/chrome-apps.json) each missed the scene check. That fixture expects a WebGL fallback.

The [CLI and HTTP run](../../dev/0.3.3-cli-http.md) used 30 pairs per job. Of 24 comparable jobs, Crowser won 16 and eight were inconclusive. The two PDF jobs are listed separately.

## Connection lifetime and memory

The original memory run stopped twice when navigating away from Preact. The [idle navigation test](../idle-navigation.mjs) also failed with `net::ERR_EMPTY_RESPONSE` after a four-second server timeout. The server received the two immediate requests on one connection. It never received the third request after the idle interval.

For the [separate memory baseline](current/crowser-keepalive.json), the [comparison driver](../memory_pair.py) extends the server keep-alive period to 60 seconds. Three fresh browser processes per workload completed all operations, row checks, geometry checks and post-navigation samples. Only compare these measurements to runs with that same driver.

## Portable builds

The distributed [Windows x64](portable-windows-x64.json) and [Linux musl x64](portable-linux-musl-x64.json) programs were also checked with the [portable verifier](../portable_check.mjs). [All ten package records](../../dev/0.3.3-downloads.json) identify the archive, executable, commit and platform-specific flags.
