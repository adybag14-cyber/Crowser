# css/cssom-view/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/40be29c79e260a2dd0161b7c621a6014099fd82a) ran every testharness file under `css/cssom-view/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 95 | 233 |
| Crowser 0.3.0-dev.100 | 115 | 233 |
| Blood 0.1.1 | 150 | 233 |
| Chromium 151 | 191 | 233 |

Crowser gained 22 files and lost 2 against its baseline. Chromium passed 81 files this build missed. Crowser passed 5 files Chromium missed. The engines shared 110 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `062b93c952c2dbc0f0d2f2cea98532b14a1291a824c6fc9e1fe0084b684427fb`.
