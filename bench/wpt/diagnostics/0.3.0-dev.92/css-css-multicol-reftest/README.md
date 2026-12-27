# css/css-multicol/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/dbfa0fad86f5b2d8aa66ea8a251984fdb2fb4b8a) ran every reftest file under `css/css-multicol/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 262 | 469 |
| Crowser 0.3.0-dev.92 | 271 | 469 |
| Blood 0.1.1 | 227 | 469 |
| Chromium 151 | 459 | 469 |

Crowser gained 10 files and lost 1 against its baseline. Chromium passed 189 files this build missed. Crowser passed 1 file Chromium missed. The engines shared 270 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `3a8c3a9d1021dc8ae29c2d3cb43bcdc0d3e3b7dfe4de79d8eadbbaa96e7053e8`.
