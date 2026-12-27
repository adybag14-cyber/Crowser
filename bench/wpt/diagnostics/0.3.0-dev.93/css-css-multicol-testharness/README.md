# css/css-multicol/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/0b5402da1dc0714d217ae1aa2674fd82223793b6) ran every testharness file under `css/css-multicol/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 57 | 96 |
| Crowser 0.3.0-dev.93 | 60 | 96 |
| Blood 0.1.1 | 49 | 96 |
| Chromium 151 | 89 | 96 |

Crowser gained 6 files and lost 3 against its baseline. Chromium passed 30 files this build missed. Crowser passed 1 file Chromium missed. The engines shared 59 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `04d875243618d2083cb8fd5b8d8ffae9e01731367303ecf0e7eef0530a300d7e`.
