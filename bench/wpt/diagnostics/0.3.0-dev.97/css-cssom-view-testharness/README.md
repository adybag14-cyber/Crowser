# css/cssom-view/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/aeea2773802098cd49568a7e369d26ace12b934a) ran every testharness file under `css/cssom-view/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 95 | 233 |
| Crowser 0.3.0-dev.97 | 100 | 233 |
| Blood 0.1.1 | 150 | 233 |
| Chromium 151 | 191 | 233 |

Crowser gained 5 files and lost 0 against its baseline. Chromium passed 95 files this build missed. Crowser passed 4 files Chromium missed. The engines shared 96 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `aee3b3ffd2da3090e384e5a565b176119cc68f25eadece4d8fc106de4f5e56f0`.
