# css/css-view-transitions/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/70b25f385932451c34d314c0ba92ce09f0a47fbc) ran every testharness file under `css/css-view-transitions/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.116 run](../../../0.3.0-dev.116/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.116 | 44 | 161 |
| Crowser 0.3.0-dev.121 | 49 | 161 |
| Blood 0.1.1 | 10 | 161 |
| Chromium 151 | 133 | 161 |

Crowser gained 6 files and lost 1 against its baseline. Chromium passed 93 files this build missed. Crowser passed 9 files Chromium missed. The engines shared 40 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `01f9a4fad4953e65bcd43496ec37eb2bf91f6620a7e5643aed8c3355dbcd06c4`.
