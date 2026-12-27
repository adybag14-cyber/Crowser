# css/css-flexbox/alignment/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/43071f1d823f43d8a3ac42ea48e7c6527bb87af4) ran every testharness file under `css/css-flexbox/alignment/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.72 run](../../../0.3.0-dev.72/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.72 | 1 | 28 |
| Crowser 0.3.0-dev.82 | 8 | 28 |
| Blood 0.1.1 | 1 | 28 |
| Chromium 151 | 28 | 28 |

Crowser gained 7 files and lost 0 against its baseline. Chromium passed 20 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 8 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `c9efc170bcc3239ad0ebf205ad64ca785b7cd59829b2704bacb78a3fc6d2a06b`.
