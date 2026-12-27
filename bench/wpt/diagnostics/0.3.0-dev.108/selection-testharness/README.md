# selection/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/2612df2f2df132f042bfaa658f1598fd8061327f) ran every testharness file under `selection/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 72 | 104 |
| Crowser 0.3.0-dev.108 | 68 | 104 |
| Blood 0.1.1 | 83 | 104 |
| Chromium 151 | 99 | 104 |

Crowser gained 0 files and lost 4 against its baseline. Chromium passed 32 files this build missed. Crowser passed 1 file Chromium missed. The engines shared 67 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `2a5e5cd7419ee9c262295a50f07491f5c0bf7a3fbdbd8bfa08b87869bb7b40bd`.
