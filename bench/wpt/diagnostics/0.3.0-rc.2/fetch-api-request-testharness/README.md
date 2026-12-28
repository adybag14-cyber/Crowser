# fetch/api/request/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/8bae5f377f19db613880aaf91eece97ef5fa3c5b) ran every testharness file under `fetch/api/request/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a release build on Linux x64. The [full 0.3.0-dev.135 run](../../../0.3.0-dev.135/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.135 | 78 | 97 |
| Crowser 0.3.0-rc.2 | 79 | 97 |
| Blood 0.1.1 | 81 | 97 |
| Chromium 151 | 77 | 97 |

Crowser gained 1 file and lost 0 against its baseline. Chromium passed 10 files this build missed. Crowser passed 12 files Chromium missed. The engines shared 67 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `b60ea355337d2e84ba86cf3b5c9ddccf7ea389bcd66a845180985dd9e42e1a9f`.
