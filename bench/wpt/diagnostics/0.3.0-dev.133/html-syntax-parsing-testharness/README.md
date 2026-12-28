# html/syntax/parsing/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/6a9031c665643c378cfff9d2bda211fd287bdaa8) ran every testharness file under `html/syntax/parsing/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.116 run](../../../0.3.0-dev.116/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.116 | 192 | 237 |
| Crowser 0.3.0-dev.133 | 188 | 237 |
| Blood 0.1.1 | 226 | 237 |
| Chromium 151 | 199 | 237 |

Crowser gained 0 files and lost 4 against its baseline. Chromium passed 26 files this build missed. Crowser passed 15 files Chromium missed. The engines shared 173 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `d97d7a4a8bf57e3a83f66793d1856006113467668eb625c6d7a56f050bfcfdce`.
