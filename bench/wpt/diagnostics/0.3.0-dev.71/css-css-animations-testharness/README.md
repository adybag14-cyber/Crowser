# css/css-animations/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/54c20184da71ec79fcf25c4009bac19dc1d0c064) ran every testharness file under `css/css-animations/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.60 run](../../../0.3.0-dev.60/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.60 | 62 | 109 |
| Crowser 0.3.0-dev.71 | 63 | 109 |
| Blood 0.1.1 | 71 | 109 |
| Chromium 151 | 96 | 109 |

Crowser gained 1 file and lost 0 against its baseline. Chromium passed 34 files this build missed. Crowser passed 1 file Chromium missed. The engines shared 62 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `49623279dd160c9a9a843c3a6e7459c143615c298d40d5a230875bd6ccd42d23`.
