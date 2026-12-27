# css/css-writing-modes/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/9024695df8528a326b2e998ffe254702a00df515) ran every reftest file under `css/css-writing-modes/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 511 | 1174 |
| Crowser 0.3.0-dev.87 | 615 | 1174 |
| Blood 0.1.1 | 652 | 1174 |
| Chromium 151 | 1124 | 1174 |

Crowser gained 105 files and lost 1 against its baseline. Chromium passed 518 files this build missed. Crowser passed 9 files Chromium missed. The engines shared 606 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `43e3e3eb2c23ba6353a7d07fb15986de97fc2b262281e81db311c328b58fe409`.
