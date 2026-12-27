# css/css-overflow/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/49b5d452ccaf67b0b9b5a9e9eabeeb53ffe0c727) ran every testharness file under `css/css-overflow/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 51 | 151 |
| Crowser 0.3.0-dev.99 | 67 | 151 |
| Blood 0.1.1 | 86 | 151 |
| Chromium 151 | 120 | 151 |

Crowser gained 16 files and lost 0 against its baseline. Chromium passed 56 files this build missed. Crowser passed 3 files Chromium missed. The engines shared 64 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `5558699f2ab80bc58aeea161c7e97c6457b59b309d5e5ff2094cdd83fd894b7e`.
