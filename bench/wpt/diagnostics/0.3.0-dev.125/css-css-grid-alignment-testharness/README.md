# css/css-grid/alignment/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/f42a10930ae213abca00cc572eaad316186b9458) ran every testharness file under `css/css-grid/alignment/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.116 run](../../../0.3.0-dev.116/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.116 | 203 | 285 |
| Crowser 0.3.0-dev.125 | 214 | 285 |
| Blood 0.1.1 | 122 | 285 |
| Chromium 151 | 285 | 285 |

Crowser gained 11 files and lost 0 against its baseline. Chromium passed 71 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 214 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `cccef2d85dfd477bf96181aeafcdad912de6532b3b3fe64f9d3e163275f9966a`.
