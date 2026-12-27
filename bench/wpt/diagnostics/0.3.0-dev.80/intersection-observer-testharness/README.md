# intersection-observer/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/de61f6ec2660151c2c5669ca2954a424b9dceabe) ran every testharness file under `intersection-observer/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.72 run](../../../0.3.0-dev.72/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.72 | 65 | 167 |
| Crowser 0.3.0-dev.80 | 90 | 167 |
| Blood 0.1.1 | 100 | 167 |
| Chromium 151 | 135 | 167 |

Crowser gained 25 files and lost 0 against its baseline. Chromium passed 56 files this build missed. Crowser passed 11 files Chromium missed. The engines shared 79 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `259c4f3327cee099f40754354daf81d2df72abbe51581684f7a9eb439fcd1373`.
