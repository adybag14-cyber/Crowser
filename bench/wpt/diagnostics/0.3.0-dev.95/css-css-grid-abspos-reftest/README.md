# css/css-grid/abspos/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/65de2bed8a83023478e33b957aea639f8a747782) ran every reftest file under `css/css-grid/abspos/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 95 | 150 |
| Crowser 0.3.0-dev.95 | 137 | 150 |
| Blood 0.1.1 | 129 | 150 |
| Chromium 151 | 148 | 150 |

Crowser gained 42 files and lost 0 against its baseline. Chromium passed 12 files this build missed. Crowser passed 1 file Chromium missed. The engines shared 136 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `18843b555b7fa190ddf1a1ae401c239d92bd245453ada0892287ceaa349f6858`.
