# css/css-masking/hit-test/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/a4e483af2fa46c23bf52056adf5a6089447031e4) ran every testharness file under `css/css-masking/hit-test/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.106 run](../../../0.3.0-dev.106/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.106 | 1 | 8 |
| Crowser 0.3.0-dev.116 | 8 | 8 |
| Blood 0.1.1 | 0 | 8 |
| Chromium 151 | 6 | 8 |

Crowser gained 7 files and lost 0 against its baseline. Chromium passed 0 files this build missed. Crowser passed 2 files Chromium missed. The engines shared 6 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `13ed1977065b5705a393cfc92c839996b22378ccbeebe842c16e318944c7e821`.
