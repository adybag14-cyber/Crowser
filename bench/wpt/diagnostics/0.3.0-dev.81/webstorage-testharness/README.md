# webstorage/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/1960fdd57181137f69b7e23caa01464ac50cc385) ran every testharness file under `webstorage/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.72 run](../../../0.3.0-dev.72/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.72 | 36 | 57 |
| Crowser 0.3.0-dev.81 | 40 | 57 |
| Blood 0.1.1 | 49 | 57 |
| Chromium 151 | 52 | 57 |

Crowser gained 4 files and lost 0 against its baseline. Chromium passed 14 files this build missed. Crowser passed 2 files Chromium missed. The engines shared 38 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `b8a7e464fced11b6d8802dd149f93cbb04e72397d489436efbc610f6df77201a`.
