# html/semantics/popovers/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/a98914356b3bbbf1376f8435b7b85a28a322d013) ran every testharness file under `html/semantics/popovers/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a release build on Linux x64. The [full 0.3.0-dev.40 run](../../../0.3.0-dev.40/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.40 | 0 | 35 |
| Crowser 0.3.0-dev.46 | 26 | 35 |
| Blood 0.1.1 | 21 | 35 |
| Chromium 151 | 33 | 35 |

Crowser gained 26 files and lost 0 against its baseline. Chromium passed 7 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 26 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `5a3a230ea229cb3bffcbf04b20544edbbcbe18dca595a49ab6e816507b1374d7`.
