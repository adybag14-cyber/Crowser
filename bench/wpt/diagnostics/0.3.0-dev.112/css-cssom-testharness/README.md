# css/cssom/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/466a5c87b7b92b27f5c90d317d6f76623166106c) ran every testharness file under `css/cssom/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 162 | 270 |
| Crowser 0.3.0-dev.112 | 177 | 270 |
| Blood 0.1.1 | 200 | 270 |
| Chromium 151 | 232 | 270 |

Crowser gained 15 files and lost 0 against its baseline. Chromium passed 64 files this build missed. Crowser passed 9 files Chromium missed. The engines shared 168 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `2c723da2ad17035ad838fe485ba36b29310453d2348b3bfac7e3bd2f2b322618`.
