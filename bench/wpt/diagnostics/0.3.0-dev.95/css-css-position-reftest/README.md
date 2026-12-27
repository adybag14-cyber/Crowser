# css/css-position/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/65de2bed8a83023478e33b957aea639f8a747782) ran every reftest file under `css/css-position/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 113 | 246 |
| Crowser 0.3.0-dev.95 | 114 | 246 |
| Blood 0.1.1 | 190 | 246 |
| Chromium 151 | 241 | 246 |

Crowser gained 3 files and lost 2 against its baseline. Chromium passed 131 files this build missed. Crowser passed 4 files Chromium missed. The engines shared 110 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `18843b555b7fa190ddf1a1ae401c239d92bd245453ada0892287ceaa349f6858`.
