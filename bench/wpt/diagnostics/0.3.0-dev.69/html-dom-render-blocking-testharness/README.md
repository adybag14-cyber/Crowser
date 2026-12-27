# html/dom/render-blocking/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/cb343c520430333b54a23dec5cbed9a329c5abd1) ran every testharness file under `html/dom/render-blocking/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.60 run](../../../0.3.0-dev.60/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.60 | 18 | 81 |
| Crowser 0.3.0-dev.69 | 63 | 81 |
| Blood 0.1.1 | 29 | 81 |
| Chromium 151 | 71 | 81 |

Crowser gained 45 files and lost 0 against its baseline. Chromium passed 16 files this build missed. Crowser passed 8 files Chromium missed. The engines shared 55 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `2e71303d946bc064be19f8277ba5f5f3bad20a59f05a79ab08c14db5d1534f75`.
