# workers/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/53705012baac169c4582d52a1c35fcdaa2215239) ran every testharness file under `workers/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.60 run](../../../0.3.0-dev.60/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.60 | 213 | 345 |
| Crowser 0.3.0-dev.66 | 241 | 345 |
| Blood 0.1.1 | 278 | 345 |
| Chromium 151 | 306 | 345 |

Crowser gained 28 files and lost 0 against its baseline. Chromium passed 76 files this build missed. Crowser passed 11 files Chromium missed. The engines shared 230 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `04076c61b25e9ab4f3af7aabc807aba525c01a1e156cecbcca750f9322b99e5a`.
