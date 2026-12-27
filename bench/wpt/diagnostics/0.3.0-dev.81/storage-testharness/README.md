# storage/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/1960fdd57181137f69b7e23caa01464ac50cc385) ran every testharness file under `storage/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.72 run](../../../0.3.0-dev.72/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.72 | 0 | 27 |
| Crowser 0.3.0-dev.81 | 16 | 27 |
| Blood 0.1.1 | 15 | 27 |
| Chromium 151 | 27 | 27 |

Crowser gained 16 files and lost 0 against its baseline. Chromium passed 11 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 16 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `b8a7e464fced11b6d8802dd149f93cbb04e72397d489436efbc610f6df77201a`.
