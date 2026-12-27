# css/cssom/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/f8ba1a96b2f12e53173d854988596aaa52615960) ran every testharness file under `css/cssom/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 162 | 270 |
| Crowser 0.3.0-dev.102 | 171 | 270 |
| Blood 0.1.1 | 200 | 270 |
| Chromium 151 | 232 | 270 |

Crowser gained 9 files and lost 0 against its baseline. Chromium passed 70 files this build missed. Crowser passed 9 files Chromium missed. The engines shared 162 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `67811b3443bea7075fd2a8e98abca9c50028e0073feb8043ae0a2208ddfbf2c5`.
