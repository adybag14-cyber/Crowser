# css/css-scroll-snap/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/2625981c556cdd5e9d0d373255fdd3e048f3fb77) ran every testharness file under `css/css-scroll-snap/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.65 run](../../../0.3.0-dev.65/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.65 | 82 | 138 |
| Crowser 0.3.0-dev.73 | 82 | 138 |
| Blood 0.1.1 | 75 | 138 |
| Chromium 151 | 112 | 138 |

Crowser gained 0 files and lost 0 against its baseline. Chromium passed 32 files this build missed. Crowser passed 2 files Chromium missed. The engines shared 80 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `85d4665cc48e436125317d5f8236f52de504f48d1575743526077884c60227c8`.
