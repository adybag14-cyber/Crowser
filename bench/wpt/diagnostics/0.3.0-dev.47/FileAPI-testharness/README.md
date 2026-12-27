# FileAPI/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/b0524d5f226a4fa5224a6036cc595054b361a685) ran every testharness file under `FileAPI/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.40 run](../../../0.3.0-dev.40/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.40 | 49 | 114 |
| Crowser 0.3.0-dev.47 | 87 | 114 |
| Blood 0.1.1 | 95 | 114 |
| Chromium 151 | 102 | 114 |

Crowser gained 38 files and lost 0 against its baseline. Chromium passed 21 files this build missed. Crowser passed 6 files Chromium missed. The engines shared 81 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `389449c4dfaab57d323026b2e4927841dc2f86150ff1ceb05fb87a2098c4edd5`.
