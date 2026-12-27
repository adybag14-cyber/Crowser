# html/rendering/replaced-elements/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/bd894e9b8c6cd7fce43b4d4b37d51e0bdb370c5c) ran every reftest file under `html/rendering/replaced-elements/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 41 | 65 |
| Crowser 0.3.0-dev.89 | 42 | 65 |
| Blood 0.1.1 | 46 | 65 |
| Chromium 151 | 61 | 65 |

Crowser gained 1 file and lost 0 against its baseline. Chromium passed 21 files this build missed. Crowser passed 2 files Chromium missed. The engines shared 40 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `8b6d96ffe040de62ee283cfe8b8aa68ab8a7d226823563fb4e3575316577bf33`.
