# shadow-dom/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/ab5717a9e49b381f9efa62a3283c15024166ab77) ran every testharness file under `shadow-dom/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 86 | 148 |
| Crowser 0.3.0-dev.111 | 88 | 148 |
| Blood 0.1.1 | 119 | 148 |
| Chromium 151 | 135 | 148 |

Crowser gained 4 files and lost 2 against its baseline. Chromium passed 56 files this build missed. Crowser passed 9 files Chromium missed. The engines shared 79 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `1301a97358377c0d4fa60c8d995cb2546bc77ddbda83c6940308aa17a05bd5a2`.
