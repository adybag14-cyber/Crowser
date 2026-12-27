# css/css-grid/grid-items/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/7a1b861d26bdd80dd86e1d1c441fb0a46d38aa25) ran every reftest file under `css/css-grid/grid-items/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 152 | 201 |
| Crowser 0.3.0-dev.88 | 156 | 201 |
| Blood 0.1.1 | 169 | 201 |
| Chromium 151 | 201 | 201 |

Crowser gained 4 files and lost 0 against its baseline. Chromium passed 45 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 156 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `e33351c564cebf82958feea896733af58868b3aa97f6d6bc66f01d4e69ad64de`.
