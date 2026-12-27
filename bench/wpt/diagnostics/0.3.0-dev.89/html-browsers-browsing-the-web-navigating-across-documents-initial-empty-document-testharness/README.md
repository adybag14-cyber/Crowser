# html/browsers/browsing-the-web/navigating-across-documents/initial-empty-document/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/bd894e9b8c6cd7fce43b4d4b37d51e0bdb370c5c) ran every testharness file under `html/browsers/browsing-the-web/navigating-across-documents/initial-empty-document/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 1 | 17 |
| Crowser 0.3.0-dev.89 | 2 | 17 |
| Blood 0.1.1 | 3 | 17 |
| Chromium 151 | 13 | 17 |

Crowser gained 1 file and lost 0 against its baseline. Chromium passed 11 files this build missed. Crowser passed 0 files Chromium missed. The engines shared 2 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `8b6d96ffe040de62ee283cfe8b8aa68ab8a7d226823563fb4e3575316577bf33`.
