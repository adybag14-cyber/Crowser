# css/css-scroll-snap/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/40be29c79e260a2dd0161b7c621a6014099fd82a) ran every testharness file under `css/css-scroll-snap/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 82 | 138 |
| Crowser 0.3.0-dev.100 | 84 | 138 |
| Blood 0.1.1 | 75 | 138 |
| Chromium 151 | 112 | 138 |

Crowser gained 2 files and lost 0 against its baseline. Chromium passed 30 files this build missed. Crowser passed 2 files Chromium missed. The engines shared 82 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `062b93c952c2dbc0f0d2f2cea98532b14a1291a824c6fc9e1fe0084b684427fb`.
