# css/css-anchor-position/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/926c7e17c98cd16bfc440f0c2775b1e2023423ec) ran every testharness file under `css/css-anchor-position/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 78 | 270 |
| Crowser 0.3.0-dev.104 | 116 | 270 |
| Blood 0.1.1 | 35 | 270 |
| Chromium 151 | 251 | 270 |

Crowser gained 43 files and lost 5 against its baseline. Chromium passed 140 files this build missed. Crowser passed 5 files Chromium missed. The engines shared 111 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `246f4ac5888b2665d4cd4545eb3bff32207bcc0205f90e40242095c515400653`.
