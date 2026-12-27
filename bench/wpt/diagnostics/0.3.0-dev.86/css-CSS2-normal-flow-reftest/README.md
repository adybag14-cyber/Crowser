# css/CSS2/normal-flow/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/e7f06aeafe7b02a472ef5d38db387eee2b8c657f) ran every reftest file under `css/CSS2/normal-flow/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 649 | 795 |
| Crowser 0.3.0-dev.86 | 723 | 795 |
| Blood 0.1.1 | 712 | 795 |
| Chromium 151 | 790 | 795 |

Crowser gained 74 files and lost 0 against its baseline. Chromium passed 68 files this build missed. Crowser passed 1 file Chromium missed. The engines shared 722 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `2b28eb9c62aff48da6234bd414df3c73cd2b4ca26abe22952e9d701fe784dd28`.
