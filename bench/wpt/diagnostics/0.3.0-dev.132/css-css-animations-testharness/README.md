# css/css-animations/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/19321bf76ab2a33f903072d80aea8d7b606b6eca) ran every testharness file under `css/css-animations/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.116 run](../../../0.3.0-dev.116/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.116 | 69 | 109 |
| Crowser 0.3.0-dev.132 | 69 | 109 |
| Blood 0.1.1 | 71 | 109 |
| Chromium 151 | 96 | 109 |

Crowser gained 0 files and lost 0 against its baseline. Chromium passed 29 files this build missed. Crowser passed 2 files Chromium missed. The engines shared 67 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `f713215608a29d85331c5b64ef068d6a4bce00e7e6b75ceb0240a67bb1146422`.
