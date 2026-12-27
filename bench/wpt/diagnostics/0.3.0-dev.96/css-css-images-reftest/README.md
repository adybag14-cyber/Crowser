# css/css-images/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/d24ac8c4b234105f236419c37f4b73ad459bf068) ran every reftest file under `css/css-images/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 305 | 501 |
| Crowser 0.3.0-dev.96 | 394 | 501 |
| Blood 0.1.1 | 195 | 501 |
| Chromium 151 | 391 | 501 |

Crowser gained 93 files and lost 4 against its baseline. Chromium passed 73 files this build missed. Crowser passed 76 files Chromium missed. The engines shared 318 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `cbd031fe4c26f0da68a400339a173e1ec137b81885739fd5cfaa7cf0c7a3fc66`.
