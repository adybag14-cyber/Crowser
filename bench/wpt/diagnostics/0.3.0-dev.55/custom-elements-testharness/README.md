# custom-elements/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/5143a70caa81fdc8481dfd1e5656d16a6163d363) ran every testharness file under `custom-elements/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.49 run](../../../0.3.0-dev.49/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.49 | 88 | 217 |
| Crowser 0.3.0-dev.55 | 87 | 217 |
| Blood 0.1.1 | 123 | 217 |
| Chromium 151 | 180 | 217 |

Crowser gained 0 files and lost 1 against its baseline. Chromium passed 100 files this build missed. Crowser passed 7 files Chromium missed. The engines shared 80 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `993e5e03e89729fdae102b13c500cebfe4f9b35e388796ddccd6cb75317e0ec1`.
