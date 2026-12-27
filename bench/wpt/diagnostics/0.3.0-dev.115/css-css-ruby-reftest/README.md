# css/css-ruby/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/cfbbd7f45931d95bfa383201ed544513204161c6) ran every reftest file under `css/css-ruby/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.106 run](../../../0.3.0-dev.106/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.106 | 42 | 143 |
| Crowser 0.3.0-dev.115 | 36 | 143 |
| Blood 0.1.1 | 33 | 143 |
| Chromium 151 | 65 | 143 |

Crowser gained 4 files and lost 10 against its baseline. Chromium passed 34 files this build missed. Crowser passed 5 files Chromium missed. The engines shared 31 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `f964a39cf73d7be88c602446a4726407574c92094cd7c4c250e945d548d48a6d`.
