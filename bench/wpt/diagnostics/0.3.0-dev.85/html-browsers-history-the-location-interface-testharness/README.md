# html/browsers/history/the-location-interface/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/1454fd5562b2f59db004a16153786537a30304c4) ran every testharness file under `html/browsers/history/the-location-interface/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.72 run](../../../0.3.0-dev.72/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.72 | 29 | 66 |
| Crowser 0.3.0-dev.85 | 34 | 66 |
| Blood 0.1.1 | 43 | 66 |
| Chromium 151 | 52 | 66 |

Crowser gained 5 files and lost 0 against its baseline. Chromium passed 20 files this build missed. Crowser passed 2 files Chromium missed. The engines shared 32 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `62b68be7292813f4bdc0a2c8b7446c7f15b82bf0769022082b28d6d4b720048c`.
