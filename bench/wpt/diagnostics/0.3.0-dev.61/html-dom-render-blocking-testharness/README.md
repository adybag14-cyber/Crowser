# html/dom/render-blocking/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/703b669f3a3862c6ae58e3d62db520a705aa3fb8) ran every testharness file under `html/dom/render-blocking/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.56 run](../../../0.3.0-dev.56/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.56 | 18 | 81 |
| Crowser 0.3.0-dev.61 | 63 | 81 |
| Blood 0.1.1 | 29 | 81 |
| Chromium 151 | 71 | 81 |

Crowser gained 45 files and lost 0 against its baseline. Chromium passed 16 files this build missed. Crowser passed 8 files Chromium missed. The engines shared 55 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `2d51dffcedee50541519e2d9c21ef655a39ccecf4edad6d555aa893c2c8ba4f0`.
