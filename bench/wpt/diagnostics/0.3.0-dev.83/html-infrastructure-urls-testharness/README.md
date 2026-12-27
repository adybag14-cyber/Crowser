# html/infrastructure/urls/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/43ed7e9d6516a4fa3b77b1ade8c63bde99adf5ee) ran every testharness file under `html/infrastructure/urls/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.72 run](../../../0.3.0-dev.72/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.72 | 39 | 109 |
| Crowser 0.3.0-dev.83 | 63 | 109 |
| Blood 0.1.1 | 55 | 109 |
| Chromium 151 | 84 | 109 |

Crowser gained 24 files and lost 0 against its baseline. Chromium passed 28 files this build missed. Crowser passed 7 files Chromium missed. The engines shared 56 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `4186f66611497a64133c8f31eaf412f97fb4ebd6323ad44a415595ba0909a799`.
