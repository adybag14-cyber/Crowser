# html/browsers/origin/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/04bdc3a34ffc8637ba4aba4219d8332e024e8b0b) ran every testharness file under `html/browsers/origin/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.40 run](../../../0.3.0-dev.40/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.40 | 18 | 147 |
| Crowser 0.3.0-dev.53 | 87 | 147 |
| Blood 0.1.1 | 101 | 147 |
| Chromium 151 | 93 | 147 |

Crowser gained 69 files and lost 0 against its baseline. Chromium passed 42 files this build missed. Crowser passed 36 files Chromium missed. The engines shared 51 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `4fcb55eea94699a18a6fe67d76eb263a37f38e485484c4329847c1707fbd7606`.
