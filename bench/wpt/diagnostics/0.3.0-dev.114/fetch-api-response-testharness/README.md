# fetch/api/response/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/91bbbd27dd29cce4edc1a0753c74bf70e3833fdf) ran every testharness file under `fetch/api/response/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.106 run](../../../0.3.0-dev.106/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.106 | 80 | 100 |
| Crowser 0.3.0-dev.114 | 82 | 100 |
| Blood 0.1.1 | 94 | 100 |
| Chromium 151 | 85 | 100 |

Crowser gained 4 files and lost 2 against its baseline. Chromium passed 12 files this build missed. Crowser passed 9 files Chromium missed. The engines shared 73 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `51736f0472bfe5b8971365a4911f5f3a4f48976ace2e4f0a0f8faa67a2c07ad6`.
