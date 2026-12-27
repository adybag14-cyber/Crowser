# css/css-cascade/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/99541a2b7c45f867b577a5fe83b784b3fe6d000c) ran every testharness file under `css/css-cascade/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.40 run](../../../0.3.0-dev.40/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.40 | 56 | 110 |
| Crowser 0.3.0-dev.54 | 76 | 110 |
| Blood 0.1.1 | 93 | 110 |
| Chromium 151 | 94 | 110 |

Crowser gained 21 files and lost 1 against its baseline. Chromium passed 22 files this build missed. Crowser passed 4 files Chromium missed. The engines shared 72 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `d9eb562d2512594dbb311b1670b2bda4defc4f55debc42d3fd0da3417320fd6b`.
