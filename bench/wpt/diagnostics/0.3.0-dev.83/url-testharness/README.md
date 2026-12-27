# url/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/43ed7e9d6516a4fa3b77b1ade8c63bde99adf5ee) ran every testharness file under `url/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.72 run](../../../0.3.0-dev.72/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.72 | 49 | 79 |
| Crowser 0.3.0-dev.83 | 47 | 79 |
| Blood 0.1.1 | 76 | 79 |
| Chromium 151 | 49 | 79 |

Crowser gained 0 files and lost 2 against its baseline. Chromium passed 8 files this build missed. Crowser passed 6 files Chromium missed. The engines shared 41 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `4186f66611497a64133c8f31eaf412f97fb4ebd6323ad44a415595ba0909a799`.
