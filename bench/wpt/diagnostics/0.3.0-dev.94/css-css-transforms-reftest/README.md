# css/css-transforms/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/43c3ccacacc0f23d389fd0472fe8bfb93ab036bf) ran every reftest file under `css/css-transforms/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 578 | 796 |
| Crowser 0.3.0-dev.94 | 657 | 796 |
| Blood 0.1.1 | 655 | 796 |
| Chromium 151 | 790 | 796 |

Crowser gained 86 files and lost 7 against its baseline. Chromium passed 135 files this build missed. Crowser passed 2 files Chromium missed. The engines shared 655 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `b5c2450598271a0752f992ed8e0c0b748ad048b627bb34dead9701b84b999351`.
