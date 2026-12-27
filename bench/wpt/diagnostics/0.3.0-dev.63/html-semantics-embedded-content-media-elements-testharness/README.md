# html/semantics/embedded-content/media-elements/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/6a2f64a41e20d4865796536a5fbf502d07af3969) ran every testharness file under `html/semantics/embedded-content/media-elements/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.56 run](../../../0.3.0-dev.56/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.56 | 154 | 310 |
| Crowser 0.3.0-dev.63 | 237 | 310 |
| Blood 0.1.1 | 63 | 310 |
| Chromium 151 | 246 | 310 |

Crowser gained 83 files and lost 0 against its baseline. Chromium passed 41 files this build missed. Crowser passed 32 files Chromium missed. The engines shared 205 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `8508cc4bccd4b8e914a2b48bdb747104740e52a1fa6dac615517c1a17fef9b76`.
