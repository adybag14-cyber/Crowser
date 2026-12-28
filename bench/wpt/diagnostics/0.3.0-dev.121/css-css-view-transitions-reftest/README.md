# css/css-view-transitions/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/70b25f385932451c34d314c0ba92ce09f0a47fbc) ran every reftest file under `css/css-view-transitions/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.116 run](../../../0.3.0-dev.116/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.116 | 66 | 317 |
| Crowser 0.3.0-dev.121 | 169 | 317 |
| Blood 0.1.1 | 16 | 317 |
| Chromium 151 | 298 | 317 |

Crowser gained 106 files and lost 3 against its baseline. Chromium passed 139 files this build missed. Crowser passed 10 files Chromium missed. The engines shared 159 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `01f9a4fad4953e65bcd43496ec37eb2bf91f6620a7e5643aed8c3355dbcd06c4`.
