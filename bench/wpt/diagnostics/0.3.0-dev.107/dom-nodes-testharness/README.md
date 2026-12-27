# dom/nodes/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/08eb1c7f88e56a9d45270f179967b6a19c57e465) ran every testharness file under `dom/nodes/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 322 | 433 |
| Crowser 0.3.0-dev.107 | 322 | 433 |
| Blood 0.1.1 | 362 | 433 |
| Chromium 151 | 390 | 433 |

Crowser gained 2 files and lost 2 against its baseline. Chromium passed 77 files this build missed. Crowser passed 9 files Chromium missed. The engines shared 313 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `044bc36105782604658c565a483d80e75e01664b039601dfe01526671a59c069`.
