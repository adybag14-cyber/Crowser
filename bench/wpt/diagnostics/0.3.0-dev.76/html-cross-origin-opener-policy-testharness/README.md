# html/cross-origin-opener-policy/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/25584da9c0a49b86a7049e4cb827263d6ec6a1a0) ran every testharness file under `html/cross-origin-opener-policy/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.65 run](../../../0.3.0-dev.65/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.65 | 10 | 161 |
| Crowser 0.3.0-dev.76 | 35 | 161 |
| Blood 0.1.1 | 11 | 161 |
| Chromium 151 | 114 | 161 |

Crowser gained 26 files and lost 1 against its baseline. Chromium passed 80 files this build missed. Crowser passed 1 file Chromium missed. The engines shared 34 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `270a53f28a5e93cf45f5833b7681faafa0e01a50c4a9e97a2b013a477be8662b`.
