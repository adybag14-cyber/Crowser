# css/css-transitions/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/19321bf76ab2a33f903072d80aea8d7b606b6eca) ran every testharness file under `css/css-transitions/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.116 run](../../../0.3.0-dev.116/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.116 | 76 | 111 |
| Crowser 0.3.0-dev.132 | 76 | 111 |
| Blood 0.1.1 | 72 | 111 |
| Chromium 151 | 94 | 111 |

Crowser gained 1 file and lost 1 against its baseline. Chromium passed 21 files this build missed. Crowser passed 3 files Chromium missed. The engines shared 73 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `f713215608a29d85331c5b64ef068d6a4bce00e7e6b75ceb0240a67bb1146422`.
