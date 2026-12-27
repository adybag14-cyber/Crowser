# html/browsers/sandboxing/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/48c6d55075bd425e79eb4c63f5b5fce017d380ce) ran every testharness file under `html/browsers/sandboxing/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.56 run](../../../0.3.0-dev.56/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.56 | 5 | 19 |
| Crowser 0.3.0-dev.60 | 6 | 19 |
| Blood 0.1.1 | 13 | 19 |
| Chromium 151 | 17 | 19 |

Crowser gained 1 file and lost 0 against its baseline. Chromium passed 11 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 6 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `9ff6a4b9c676fe3ef3cd4a758d830b04b1857da2602e0ad59d3ca78d4f762981`.
