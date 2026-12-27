# css/css-anchor-position/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/926c7e17c98cd16bfc440f0c2775b1e2023423ec) ran every reftest file under `css/css-anchor-position/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 77 | 242 |
| Crowser 0.3.0-dev.104 | 115 | 242 |
| Blood 0.1.1 | 19 | 242 |
| Chromium 151 | 212 | 242 |

Crowser gained 42 files and lost 4 against its baseline. Chromium passed 110 files this build missed. Crowser passed 13 files Chromium missed. The engines shared 102 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `246f4ac5888b2665d4cd4545eb3bff32207bcc0205f90e40242095c515400653`.
