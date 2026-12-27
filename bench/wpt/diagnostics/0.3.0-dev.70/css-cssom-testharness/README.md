# css/cssom/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/df8d3f9dd5c7334784d8ac5c03ed83f4d4454447) ran every testharness file under `css/cssom/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.60 run](../../../0.3.0-dev.60/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.60 | 144 | 270 |
| Crowser 0.3.0-dev.70 | 162 | 270 |
| Blood 0.1.1 | 200 | 270 |
| Chromium 151 | 232 | 270 |

Crowser gained 18 files and lost 0 against its baseline. Chromium passed 78 files this build missed. Crowser passed 8 files Chromium missed. The engines shared 154 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `5647b125f526e5898e5a54e37bbf04874ddc752817b92e39071a2015183568fa`.
