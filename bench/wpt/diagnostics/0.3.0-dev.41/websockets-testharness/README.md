# websockets/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/cc6e123b9adf875744a91614464044d7a4473548) ran every testharness file under `websockets/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.33 run](../../../0.3.0-dev.33/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.33 | 531 | 712 |
| Crowser 0.3.0-dev.41 | 670 | 712 |
| Blood 0.1.1 | 536 | 712 |
| Chromium 151 | 665 | 712 |

Crowser gained 139 files and lost 0 against its baseline. Chromium passed 21 files this build missed. Crowser passed 26 files Chromium missed. The engines shared 644 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `a2ba88eb9457fe8c88f9f64fb9ca2721dc9c768b207ab09e82a1740562b2c2f6`.
