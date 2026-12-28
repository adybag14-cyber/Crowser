# html/canvas/offscreen/manual/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/213667b7d77f5c0dead5c8f138d1813527b5ffb1) ran every testharness file under `html/canvas/offscreen/manual/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.116 run](../../../0.3.0-dev.116/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.116 | 10 | 27 |
| Crowser 0.3.0-dev.122 | 13 | 27 |
| Blood 0.1.1 | 20 | 27 |
| Chromium 151 | 23 | 27 |

Crowser gained 5 files and lost 2 against its baseline. Chromium passed 10 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 13 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `4f88624717fc062d9c298dcfac3c32ba3326f69d3a3a3670fc94e0722f44f97c`.
