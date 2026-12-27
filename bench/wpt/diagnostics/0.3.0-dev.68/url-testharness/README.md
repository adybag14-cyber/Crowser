# url/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/5a7af88fe0628d89320d11760901735d2a8fb0bd) ran every testharness file under `url/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.60 run](../../../0.3.0-dev.60/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.60 | 41 | 79 |
| Crowser 0.3.0-dev.68 | 47 | 79 |
| Blood 0.1.1 | 76 | 79 |
| Chromium 151 | 49 | 79 |

Crowser gained 8 files and lost 2 against its baseline. Chromium passed 8 files this build missed. Crowser passed 6 files Chromium missed. The engines shared 41 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `4708deb5e9363cf300bf9a1e6ba4f77d5316b2775ba73c0ca3d75f7f30f2185c`.
