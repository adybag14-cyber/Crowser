# html/syntax/parsing/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/99d1992571c1c32c6c57a716f6a8b377a26e9191) ran every testharness file under `html/syntax/parsing/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.72 run](../../../0.3.0-dev.72/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.72 | 186 | 237 |
| Crowser 0.3.0-dev.79 | 186 | 237 |
| Blood 0.1.1 | 226 | 237 |
| Chromium 151 | 199 | 237 |

Crowser gained 4 files and lost 4 against its baseline. Chromium passed 26 files this build missed. Crowser passed 13 files Chromium missed. The engines shared 173 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `ac14259ee130e4be4502390956b47288587ceb2f360218c9b6e352bf7d05c4e4`.
