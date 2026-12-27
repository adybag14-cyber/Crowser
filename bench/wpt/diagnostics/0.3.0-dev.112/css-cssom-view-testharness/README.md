# css/cssom-view/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/466a5c87b7b92b27f5c90d317d6f76623166106c) ran every testharness file under `css/cssom-view/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 95 | 233 |
| Crowser 0.3.0-dev.112 | 122 | 233 |
| Blood 0.1.1 | 150 | 233 |
| Chromium 151 | 191 | 233 |

Crowser gained 29 files and lost 2 against its baseline. Chromium passed 74 files this build missed. Crowser passed 5 files Chromium missed. The engines shared 117 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `2c723da2ad17035ad838fe485ba36b29310453d2348b3bfac7e3bd2f2b322618`.
