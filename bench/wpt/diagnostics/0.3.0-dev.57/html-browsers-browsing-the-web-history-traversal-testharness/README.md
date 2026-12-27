# html/browsers/browsing-the-web/history-traversal/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/a165bf8dc993130723b06fcecc74db82ac624f33) ran every testharness file under `html/browsers/browsing-the-web/history-traversal/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.49 run](../../../0.3.0-dev.49/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.49 | 9 | 59 |
| Crowser 0.3.0-dev.57 | 15 | 59 |
| Blood 0.1.1 | 35 | 59 |
| Chromium 151 | 48 | 59 |

Crowser gained 6 files and lost 0 against its baseline. Chromium passed 33 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 15 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `0467b72cc60410c6d740245d26a1201a875cb8feb39c1c50291bb025e563c99b`.
