# css/css-writing-modes/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/e144a69e28ca27dc4fca4cce087f3cf74676a5ef) ran every testharness file under `css/css-writing-modes/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.106 run](../../../0.3.0-dev.106/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.106 | 66 | 86 |
| Crowser 0.3.0-dev.113 | 69 | 86 |
| Blood 0.1.1 | 61 | 86 |
| Chromium 151 | 82 | 86 |

Crowser gained 3 files and lost 0 against its baseline. Chromium passed 14 files this build missed. Crowser passed 1 file Chromium missed. The engines shared 68 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `81a993a7ec298fed021132230f676b25982796819978380f59d15950192e55d6`.
