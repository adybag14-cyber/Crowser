# dom/nodes/moveBefore/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/6b1281a85c5d3d2d541ffe685e8461e2435a1b5b) ran every testharness file under `dom/nodes/moveBefore/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.65 run](../../../0.3.0-dev.65/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.65 | 43 | 73 |
| Crowser 0.3.0-dev.74 | 50 | 73 |
| Blood 0.1.1 | 59 | 73 |
| Chromium 151 | 67 | 73 |

Crowser gained 7 files and lost 0 against its baseline. Chromium passed 20 files this build missed. Crowser passed 3 files Chromium missed. The engines shared 47 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `330e6556b67cbf60ca41ca370f2b0e50699d626d9539c2cc4b532031542619db`.
