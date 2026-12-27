# css/css-color-adjust/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/3416f964c3dc49696a2827dfaa7f898f9344c1cc) ran every testharness file under `css/css-color-adjust/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.72 run](../../../0.3.0-dev.72/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.72 | 8 | 16 |
| Crowser 0.3.0-dev.84 | 10 | 16 |
| Blood 0.1.1 | 4 | 16 |
| Chromium 151 | 9 | 16 |

Crowser gained 2 files and lost 0 against its baseline. Chromium passed 0 files this build missed. Crowser passed 1 file Chromium missed. The engines shared 9 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `ab5f92659b4f908edbdfee8e316be0b99ffda6ed8b296ef197bbe684042c51d3`.
