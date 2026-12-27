# html/browsers/the-window-object/open-close/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/691a2d41580f2b4da6a41a1a66f94d8e064748b6) ran every testharness file under `html/browsers/the-window-object/open-close/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.65 run](../../../0.3.0-dev.65/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.65 | 5 | 32 |
| Crowser 0.3.0-dev.78 | 5 | 32 |
| Blood 0.1.1 | 12 | 32 |
| Chromium 151 | 26 | 32 |

Crowser gained 0 files and lost 0 against its baseline. Chromium passed 23 files this build missed. Crowser passed 2 files Chromium missed. The engines shared 3 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `97dafe099ff0eab4fce384ca4609135e2bc423333da9816e3da9b69131f9eac5`.
