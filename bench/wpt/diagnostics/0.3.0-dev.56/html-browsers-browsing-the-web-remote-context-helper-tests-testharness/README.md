# html/browsers/browsing-the-web/remote-context-helper-tests/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/b2757cf4571f4fc762ce70de7c2277cfc5024413) ran every testharness file under `html/browsers/browsing-the-web/remote-context-helper-tests/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.49 run](../../../0.3.0-dev.49/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.49 | 3 | 34 |
| Crowser 0.3.0-dev.56 | 28 | 34 |
| Blood 0.1.1 | 29 | 34 |
| Chromium 151 | 33 | 34 |

Crowser gained 25 files and lost 0 against its baseline. Chromium passed 5 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 28 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `7c5e2a5f6254c8a63108a107956f83732aad59bf14b392abb8fd65f7f00cdafb`.
