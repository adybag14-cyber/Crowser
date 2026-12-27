# css/css-writing-modes/forms/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/8c2cf024eb1b7463b748d81df4899b2d436bd944) ran every reftest file under `css/css-writing-modes/forms/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 4 | 70 |
| Crowser 0.3.0-dev.105 | 45 | 70 |
| Blood 0.1.1 | 27 | 70 |
| Chromium 151 | 70 | 70 |

Crowser gained 41 files and lost 0 against its baseline. Chromium passed 25 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 45 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `f8c1d00b55999ef9e3f11d0d92584b41f6bd11594bf73dc087f5b0b377b95332`.
