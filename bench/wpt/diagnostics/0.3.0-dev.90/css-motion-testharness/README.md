# css/motion/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/bf03ed4ca5a38320800690fa96918a6d863a79cd) ran every testharness file under `css/motion/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 39 | 47 |
| Crowser 0.3.0-dev.90 | 29 | 47 |
| Blood 0.1.1 | 13 | 47 |
| Chromium 151 | 44 | 47 |

Crowser gained 1 file and lost 11 against its baseline. Chromium passed 15 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 29 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `1f87cf2fc2e09c920fab67e7671d9e316cf513ed3b062bdeb88f48c6f2422a86`.
