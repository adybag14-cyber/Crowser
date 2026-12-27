# css/css-anchor-position/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/f8ba1a96b2f12e53173d854988596aaa52615960) ran every testharness file under `css/css-anchor-position/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 78 | 270 |
| Crowser 0.3.0-dev.102 | 80 | 270 |
| Blood 0.1.1 | 35 | 270 |
| Chromium 151 | 251 | 270 |

Crowser gained 7 files and lost 5 against its baseline. Chromium passed 175 files this build missed. Crowser passed 4 files Chromium missed. The engines shared 76 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `67811b3443bea7075fd2a8e98abca9c50028e0073feb8043ae0a2208ddfbf2c5`.
