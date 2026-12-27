# html/syntax/parsing/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/a980d47d9fa5bf53677e02db774a283d241b077d) ran every testharness file under `html/syntax/parsing/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.60 run](../../../0.3.0-dev.60/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.60 | 185 | 237 |
| Crowser 0.3.0-dev.67 | 181 | 237 |
| Blood 0.1.1 | 226 | 237 |
| Chromium 151 | 199 | 237 |

Crowser gained 1 file and lost 5 against its baseline. Chromium passed 26 files this build missed. Crowser passed 8 files Chromium missed. The engines shared 173 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `9e6fa65beed4c5deaab2f7b08477d102f3ba5b7957c2377b6695a1f6daa58ce9`.
