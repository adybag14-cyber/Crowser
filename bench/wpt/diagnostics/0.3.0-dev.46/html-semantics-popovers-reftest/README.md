# html/semantics/popovers/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/a98914356b3bbbf1376f8435b7b85a28a322d013) ran every reftest file under `html/semantics/popovers/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a release build on Linux x64. The [full 0.3.0-dev.40 run](../../../0.3.0-dev.40/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.40 | 4 | 17 |
| Crowser 0.3.0-dev.46 | 15 | 17 |
| Blood 0.1.1 | 15 | 17 |
| Chromium 151 | 17 | 17 |

Crowser gained 12 files and lost 1 against its baseline. Chromium passed 2 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 15 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `5a3a230ea229cb3bffcbf04b20544edbbcbe18dca595a49ab6e816507b1374d7`.
