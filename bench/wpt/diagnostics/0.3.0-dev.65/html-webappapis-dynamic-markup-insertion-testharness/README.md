# html/webappapis/dynamic-markup-insertion/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/ac3fca49743af8376e0be9ac7ef45d022605dfb5) ran every testharness file under `html/webappapis/dynamic-markup-insertion/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.60 run](../../../0.3.0-dev.60/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.60 | 97 | 166 |
| Crowser 0.3.0-dev.65 | 102 | 166 |
| Blood 0.1.1 | 123 | 166 |
| Chromium 151 | 161 | 166 |

Crowser gained 5 files and lost 0 against its baseline. Chromium passed 60 files this build missed. Crowser passed 1 file Chromium missed. The engines shared 101 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `18e0a9e96ce0821bbd8a59675f7362e3813accda2eec5fa0f8523b1ff232022a`.
