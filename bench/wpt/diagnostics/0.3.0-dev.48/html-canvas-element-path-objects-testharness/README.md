# html/canvas/element/path-objects/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/d6f8ec672f886b477019fef3a796a0f488944a50) ran every testharness file under `html/canvas/element/path-objects/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.40 run](../../../0.3.0-dev.40/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.40 | 200 | 213 |
| Crowser 0.3.0-dev.48 | 202 | 213 |
| Blood 0.1.1 | 206 | 213 |
| Chromium 151 | 201 | 213 |

Crowser gained 3 files and lost 1 against its baseline. Chromium passed 6 files this build missed. Crowser passed 7 files Chromium missed. The engines shared 195 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `9a81d80d78af9f96f07763b521a6f2f230f7b47762c921cd8892fd21662290b8`.
