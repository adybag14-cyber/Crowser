# css/css-values/tree-counting/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/7b5ebaebdfe4149dbbb9bf020a6a222595239e33) ran every testharness file under `css/css-values/tree-counting/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.116 run](../../../0.3.0-dev.116/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.116 | 7 | 22 |
| Crowser 0.3.0-dev.124 | 16 | 22 |
| Blood 0.1.1 | 6 | 22 |
| Chromium 151 | 16 | 22 |

Crowser gained 9 files and lost 0 against its baseline. Chromium passed 2 files this build missed. Crowser passed 2 files Chromium missed. The engines shared 14 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `93278a5f5ecc775cc3b2f98e782a7ca3dd283792db71ba1f92d16130167d3d24`.
