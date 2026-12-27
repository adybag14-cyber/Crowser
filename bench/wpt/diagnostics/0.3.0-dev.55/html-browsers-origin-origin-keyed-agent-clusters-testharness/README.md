# html/browsers/origin/origin-keyed-agent-clusters/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/5143a70caa81fdc8481dfd1e5656d16a6163d363) ran every testharness file under `html/browsers/origin/origin-keyed-agent-clusters/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.49 run](../../../0.3.0-dev.49/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.49 | 0 | 75 |
| Crowser 0.3.0-dev.55 | 61 | 75 |
| Blood 0.1.1 | 67 | 75 |
| Chromium 151 | 34 | 75 |

Crowser gained 61 files and lost 0 against its baseline. Chromium passed 11 files this build missed. Crowser passed 38 files Chromium missed. The engines shared 23 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `993e5e03e89729fdae102b13c500cebfe4f9b35e388796ddccd6cb75317e0ec1`.
