# css/css-animations/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/6b1281a85c5d3d2d541ffe685e8461e2435a1b5b) ran every testharness file under `css/css-animations/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.65 run](../../../0.3.0-dev.65/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.65 | 62 | 109 |
| Crowser 0.3.0-dev.74 | 68 | 109 |
| Blood 0.1.1 | 71 | 109 |
| Chromium 151 | 96 | 109 |

Crowser gained 6 files and lost 0 against its baseline. Chromium passed 30 files this build missed. Crowser passed 2 files Chromium missed. The engines shared 66 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `330e6556b67cbf60ca41ca370f2b0e50699d626d9539c2cc4b532031542619db`.
