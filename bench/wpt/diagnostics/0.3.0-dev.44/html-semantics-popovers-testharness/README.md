# html/semantics/popovers/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/07830ee89f7d0f0752bf7f83bec701836f534952) ran every testharness file under `html/semantics/popovers/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.33 run](../../../0.3.0-dev.33/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.33 | 0 | 35 |
| Crowser 0.3.0-dev.44 | 26 | 35 |
| Blood 0.1.1 | 21 | 35 |
| Chromium 151 | 33 | 35 |

Crowser gained 26 files and lost 0 against its baseline. Chromium passed 7 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 26 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `20d479fe96000725f6e0ee54e8c734aa0fb1248eb4e40e0e817aa263d4d3e2ae`.
