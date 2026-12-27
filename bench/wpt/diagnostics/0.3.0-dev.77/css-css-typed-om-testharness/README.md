# css/css-typed-om/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/2c45b3c1e05a59094e8c37dd449fa57204ad3750) ran every testharness file under `css/css-typed-om/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.65 run](../../../0.3.0-dev.65/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.65 | 214 | 340 |
| Crowser 0.3.0-dev.77 | 243 | 340 |
| Blood 0.1.1 | 245 | 340 |
| Chromium 151 | 211 | 340 |

Crowser gained 29 files and lost 0 against its baseline. Chromium passed 21 files this build missed. Crowser passed 53 files Chromium missed. The engines shared 190 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `21546361ce14592aa454b007d3828df030910345ef1c4a3440e64b3b5aad9ef9`.
