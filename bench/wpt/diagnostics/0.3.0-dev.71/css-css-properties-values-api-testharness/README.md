# css/css-properties-values-api/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/54c20184da71ec79fcf25c4009bac19dc1d0c064) ran every testharness file under `css/css-properties-values-api/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.60 run](../../../0.3.0-dev.60/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.60 | 8 | 107 |
| Crowser 0.3.0-dev.71 | 57 | 107 |
| Blood 0.1.1 | 23 | 107 |
| Chromium 151 | 63 | 107 |

Crowser gained 49 files and lost 0 against its baseline. Chromium passed 33 files this build missed. Crowser passed 27 files Chromium missed. The engines shared 30 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `49623279dd160c9a9a843c3a6e7459c143615c298d40d5a230875bd6ccd42d23`.
