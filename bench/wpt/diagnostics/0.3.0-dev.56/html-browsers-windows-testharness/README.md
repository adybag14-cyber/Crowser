# html/browsers/windows/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/b2757cf4571f4fc762ce70de7c2277cfc5024413) ran every testharness file under `html/browsers/windows/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.49 run](../../../0.3.0-dev.49/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.49 | 3 | 53 |
| Crowser 0.3.0-dev.56 | 31 | 53 |
| Blood 0.1.1 | 39 | 53 |
| Chromium 151 | 48 | 53 |

Crowser gained 28 files and lost 0 against its baseline. Chromium passed 18 files this build missed. Crowser passed 1 file Chromium missed. The engines shared 30 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `7c5e2a5f6254c8a63108a107956f83732aad59bf14b392abb8fd65f7f00cdafb`.
