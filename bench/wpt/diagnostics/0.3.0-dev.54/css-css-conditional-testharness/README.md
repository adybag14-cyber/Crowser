# css/css-conditional/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/99541a2b7c45f867b577a5fe83b784b3fe6d000c) ran every testharness file under `css/css-conditional/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.40 run](../../../0.3.0-dev.40/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.40 | 82 | 226 |
| Crowser 0.3.0-dev.54 | 114 | 226 |
| Blood 0.1.1 | 110 | 226 |
| Chromium 151 | 194 | 226 |

Crowser gained 32 files and lost 0 against its baseline. Chromium passed 87 files this build missed. Crowser passed 7 files Chromium missed. The engines shared 107 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `d9eb562d2512594dbb311b1670b2bda4defc4f55debc42d3fd0da3417320fd6b`.
