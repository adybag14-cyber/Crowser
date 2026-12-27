# html/browsers/the-window-object/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/23b52d2545ffa6ee571d2c24cdb82384d339d8bb) ran every testharness file under `html/browsers/the-window-object/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.40 run](../../../0.3.0-dev.40/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.40 | 19 | 95 |
| Crowser 0.3.0-dev.51 | 27 | 95 |
| Blood 0.1.1 | 44 | 95 |
| Chromium 151 | 79 | 95 |

Crowser gained 8 files and lost 0 against its baseline. Chromium passed 54 files this build missed. Crowser passed 2 files Chromium missed. The engines shared 25 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `3580557a5077c6a61df68880adcf0e839c8235e0879519e30ce411f1c87f9cba`.
