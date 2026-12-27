# fetch/range/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/66ed1a6bdfbbacfec21efd896c29a7d2dac37f0e) ran every testharness file under `fetch/range/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.49 run](../../../0.3.0-dev.49/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.49 | 3 | 15 |
| Crowser 0.3.0-dev.58 | 3 | 15 |
| Blood 0.1.1 | 10 | 15 |
| Chromium 151 | 10 | 15 |

Crowser gained 1 file and lost 1 against its baseline. Chromium passed 8 files this build missed. Crowser passed 1 file Chromium missed. The engines shared 2 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `4cecd524c859c5848a8c9e123f3a50d81120c2161a537a087944ab7f2cfb4356`.
