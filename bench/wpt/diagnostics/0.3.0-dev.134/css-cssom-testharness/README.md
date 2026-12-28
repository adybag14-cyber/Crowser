# css/cssom/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/84b694654d86a56240486fc9feb931739ac5b945) ran every testharness file under `css/cssom/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.133 run](../../../0.3.0-dev.133/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.133 | 176 | 270 |
| Crowser 0.3.0-dev.134 | 177 | 270 |
| Blood 0.1.1 | 200 | 270 |
| Chromium 151 | 232 | 270 |

Crowser gained 1 file and lost 0 against its baseline. Chromium passed 64 files this build missed. Crowser passed 9 files Chromium missed. The engines shared 168 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `75e436a7254e63f25f2f8d420e583c3b5c3ecc9e3673cfdfacb83a2b7361b476`.
