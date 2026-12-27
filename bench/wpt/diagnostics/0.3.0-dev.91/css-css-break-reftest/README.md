# css/css-break/ directory diagnostic

The [independent Rust build](https://github.com/adybag14-cyber/Crowser/commit/c08dfb16f80b29d66c2518053f9df4c85f6f5cef) ran every reftest file under `css/css-break/` from the [pinned selection](../../../../../tests/wpt/README.md). This is a debug build on Linux x64. The [full 0.3.0-dev.85 run](../../../0.3.0-dev.85/README.md) supplies the baseline and Chromium control. The browser builds and scheduling differ. Directory results do not count toward the full comparison.

| Browser | Passed | Files |
| --- | ---: | ---: |
| Crowser 0.3.0-dev.85 | 373 | 1098 |
| Crowser 0.3.0-dev.91 | 437 | 1098 |
| Blood 0.1.1 | 139 | 1098 |
| Chromium 151 | 926 | 1098 |

Crowser gained 75 files and lost 11 against its baseline. Chromium passed 493 files this build missed. Crowser passed 4 files Chromium missed. The engines shared 433 passes.

[Individual outcomes](per-file.csv.gz) include failures and deadlines. Executable SHA-256 is `6a7dc40fa161958218e0a641238432e9f178548a4924e3ac93c0fe6a7563f189`.
