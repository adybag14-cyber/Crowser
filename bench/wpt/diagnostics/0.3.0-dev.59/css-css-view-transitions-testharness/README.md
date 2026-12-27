# css/css-view-transitions/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/7045960b274bae4dc493e9defbf6de577f08bcd7) ran every testharness file under `css/css-view-transitions/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.49 run](../../../0.3.0-dev.49/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.49 | 11 | 161 |
| Crowser 0.3.0-dev.59 | 40 | 161 |
| Blood 0.1.1 | 10 | 161 |
| Chromium 151 | 133 | 161 |

Crowser gained 30 files and lost 1 against its baseline. Chromium passed 101 files this build missed. Crowser passed 8 files Chromium missed. The engines shared 32 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `b1b716d1f97ea67b4716fda1c3e42ec46b7f45331ad75e7035020a26a42c5263`.
