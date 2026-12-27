# css/css-ui/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/8c2cf024eb1b7463b748d81df4899b2d436bd944) ran every reftest file under `css/css-ui/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 874 | 957 |
| Crowser 0.3.0-dev.105 | 873 | 957 |
| Blood 0.1.1 | 902 | 957 |
| Chromium 151 | 921 | 957 |

Crowser gained 0 files and lost 1 against its baseline. Chromium passed 58 files this build missed. Crowser passed 10 files Chromium missed. The engines shared 863 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `f8c1d00b55999ef9e3f11d0d92584b41f6bd11594bf73dc087f5b0b377b95332`.
