# css/css-anchor-position/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/44528fa1d831a26e8dd726a116288c38ffcc0b2b) ran every testharness file under `css/css-anchor-position/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 78 | 270 |
| Crowser 0.3.0-dev.103 | 100 | 270 |
| Blood 0.1.1 | 35 | 270 |
| Chromium 151 | 251 | 270 |

Crowser gained 27 files and lost 5 against its baseline. Chromium passed 156 files this build missed. Crowser passed 5 files Chromium missed. The engines shared 95 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `be8c4a95ee1e8d7917b7c6f100d51e9f82f9bc6b7e512b25155ddabe6676e3e3`.
