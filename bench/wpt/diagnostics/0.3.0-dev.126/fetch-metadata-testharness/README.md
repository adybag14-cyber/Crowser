# fetch/metadata/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/43633ac6753b4d134b0ff7ecffe47cf7d24b4d26) ran every testharness file under `fetch/metadata/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.116 run](../../../0.3.0-dev.116/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.116 | 17 | 82 |
| Crowser 0.3.0-dev.126 | 20 | 82 |
| Blood 0.1.1 | 33 | 82 |
| Chromium 151 | 55 | 82 |

Crowser gained 3 files and lost 0 against its baseline. Chromium passed 35 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 20 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `f48b43cf30aeee7dde5843275dbf202602aa2b2b310877d330da623a2e6c7caf`.
