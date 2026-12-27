# css/css-anchor-position/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/20209862123f37356b87bae744eefd6bbd28452a) ran every testharness file under `css/css-anchor-position/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 78 | 270 |
| Crowser 0.3.0-dev.106 | 123 | 270 |
| Blood 0.1.1 | 35 | 270 |
| Chromium 151 | 251 | 270 |

Crowser gained 49 files and lost 4 against its baseline. Chromium passed 134 files this build missed. Crowser passed 6 files Chromium missed. The engines shared 117 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `9b93224ed11f0e90180566a0f5574430bb662b5876a864a5e3d31fd10a2d5dfc`.
