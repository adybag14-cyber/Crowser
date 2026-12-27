# css/cssom/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/8d11a3d28cf47994621777a05d54d56f49b9571e) ran every testharness file under `css/cssom/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 162 | 270 |
| Crowser 0.3.0-dev.109 | 177 | 270 |
| Blood 0.1.1 | 200 | 270 |
| Chromium 151 | 232 | 270 |

Crowser gained 15 files and lost 0 against its baseline. Chromium passed 64 files this build missed. Crowser passed 9 files Chromium missed. The engines shared 168 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `e17c76a9e9db51ee5097de6f48b613d8d5f40f2141007954bbdb8455f0514e00`.
