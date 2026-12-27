# css/css-multicol/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/c08dfb16f80b29d66c2518053f9df4c85f6f5cef) ran every reftest file under `css/css-multicol/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 262 | 469 |
| Crowser 0.3.0-dev.91 | 269 | 469 |
| Blood 0.1.1 | 227 | 469 |
| Chromium 151 | 459 | 469 |

Crowser gained 8 files and lost 1 against its baseline. Chromium passed 191 files this build missed. Crowser passed 1 file Chromium missed. The engines shared 268 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `6a7dc40fa161958218e0a641238432e9f178548a4924e3ac93c0fe6a7563f189`.
