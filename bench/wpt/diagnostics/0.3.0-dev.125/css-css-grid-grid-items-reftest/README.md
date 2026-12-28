# css/css-grid/grid-items/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/f42a10930ae213abca00cc572eaad316186b9458) ran every reftest file under `css/css-grid/grid-items/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.116 run](../../../0.3.0-dev.116/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.116 | 159 | 201 |
| Crowser 0.3.0-dev.125 | 161 | 201 |
| Blood 0.1.1 | 169 | 201 |
| Chromium 151 | 201 | 201 |

Crowser gained 2 files and lost 0 against its baseline. Chromium passed 40 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 161 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `cccef2d85dfd477bf96181aeafcdad912de6532b3b3fe64f9d3e163275f9966a`.
