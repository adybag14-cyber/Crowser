# shadow-dom/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/a02ee52e9310f7f7b91a0d9155b712be7f68099b) ran every testharness file under `shadow-dom/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.40 run](../../../0.3.0-dev.40/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.40 | 83 | 148 |
| Crowser 0.3.0-dev.45 | 84 | 148 |
| Blood 0.1.1 | 119 | 148 |
| Chromium 151 | 135 | 148 |

Crowser gained 3 files and lost 2 against its baseline. Chromium passed 60 files this build missed. Crowser passed 9 files Chromium missed. The engines shared 75 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `bb7b0e273e62228b9bc8c666f4c56c051d8fc96458be194847ddafb34b1222a7`.
