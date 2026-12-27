# css/css-transforms/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/b546d90bd67a2b337a9758cff9f7360c518cff2d) ran every testharness file under `css/css-transforms/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.33 run](../../../0.3.0-dev.33/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.33 | 51 | 107 |
| Crowser 0.3.0-dev.42 | 68 | 107 |
| Blood 0.1.1 | 57 | 107 |
| Chromium 151 | 102 | 107 |

Crowser gained 23 files and lost 6 against its baseline. Chromium passed 34 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 68 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `963ec1881b0297b2bc060d8f76e74d43e3ca40bb843a2d17badcc546f7981ef4`.
