# css/css-transitions/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/6b1281a85c5d3d2d541ffe685e8461e2435a1b5b) ran every testharness file under `css/css-transitions/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.65 run](../../../0.3.0-dev.65/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.65 | 53 | 111 |
| Crowser 0.3.0-dev.74 | 69 | 111 |
| Blood 0.1.1 | 72 | 111 |
| Chromium 151 | 94 | 111 |

Crowser gained 18 files and lost 2 against its baseline. Chromium passed 27 files this build missed. Crowser passed 2 files Chromium missed. The engines shared 67 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `330e6556b67cbf60ca41ca370f2b0e50699d626d9539c2cc4b532031542619db`.
