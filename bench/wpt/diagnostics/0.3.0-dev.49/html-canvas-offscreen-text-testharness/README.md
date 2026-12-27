# html/canvas/offscreen/text/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/b96558126bfaf7e64f4006589054b2c615036b88) ran every testharness file under `html/canvas/offscreen/text/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.40 run](../../../0.3.0-dev.40/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.40 | 144 | 175 |
| Crowser 0.3.0-dev.49 | 160 | 175 |
| Blood 0.1.1 | 129 | 175 |
| Chromium 151 | 160 | 175 |

Crowser gained 18 files and lost 2 against its baseline. Chromium passed 14 files this build missed. Crowser passed 14 files Chromium missed. The engines shared 146 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `3a33dea4807d7ba1da3fb7da156a7d6d2181edad97c9981d3cc9c2a4b7f82c7c`.
