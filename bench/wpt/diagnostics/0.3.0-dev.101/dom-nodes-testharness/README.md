# dom/nodes/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/9b9c9c6b199e90645140ccfb5c25b0519638bc86) ran every testharness file under `dom/nodes/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 322 | 433 |
| Crowser 0.3.0-dev.101 | 322 | 433 |
| Blood 0.1.1 | 362 | 433 |
| Chromium 151 | 390 | 433 |

Crowser gained 2 files and lost 2 against its baseline. Chromium passed 77 files this build missed. Crowser passed 9 files Chromium missed. The engines shared 313 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `321301a7f3a2dafe8b33654fed2f3e7d18b669ca2fac5f63e5cb297eb333bcce`.
