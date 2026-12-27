# css/cssom-view/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/ab5717a9e49b381f9efa62a3283c15024166ab77) ran every testharness file under `css/cssom-view/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 95 | 233 |
| Crowser 0.3.0-dev.111 | 116 | 233 |
| Blood 0.1.1 | 150 | 233 |
| Chromium 151 | 191 | 233 |

Crowser gained 23 files and lost 2 against its baseline. Chromium passed 80 files this build missed. Crowser passed 5 files Chromium missed. The engines shared 111 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `1301a97358377c0d4fa60c8d995cb2546bc77ddbda83c6940308aa17a05bd5a2`.
