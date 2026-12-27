# css/css-pseudo/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/271616b3567493be330ff696061f1d0dfd363d48) ran every reftest file under `css/css-pseudo/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 103 | 277 |
| Crowser 0.3.0-dev.98 | 115 | 277 |
| Blood 0.1.1 | 157 | 277 |
| Chromium 151 | 245 | 277 |

Crowser gained 23 files and lost 11 against its baseline. Chromium passed 137 files this build missed. Crowser passed 7 files Chromium missed. The engines shared 108 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `e90d349a2856917f19e86dc3d69c5556f2ac715de3494a4cb48af2565bbc8738`.
