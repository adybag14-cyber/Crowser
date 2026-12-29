# Crowser 0.3.1 portable rendering verification

The [Windows x64](portable-windows-x64.json) and [Linux musl x64](portable-linux-musl-x64.json) archives were built from [bd005ab](https://github.com/adybag14-cyber/Crowser/commit/bd005ab2f24b6c761b5279341513ce72752b49a9). The executable digests in the result files matched the corresponding BUILD.json files. The [CPU-specific Linux executable](native-linux-x64.json) from the same commit matched the portable result and pixel digests. Each archive passed the checks below.

| Check | Windows | Linux musl |
| --- | ---: | ---: |
| JavaScript results | 27/27 | 27/27 |
| Full list rows | 12,000/12,000 | 12,000/12,000 |
| Captures | 3/3 | 3/3 |
| RGBA pixels | 921,600/921,600 | 921,600/921,600 |

The [driver](../portable.mjs) runs nine self-contained pages with three changing inputs each. The four list operations return all three sets of 1,000 rows in a single command per page. The checks include repeated event dispatch, CSS changes, geometry and two data operations. Each 640 × 480 capture must match every tile pixel. The [independent checker](../portable_check.mjs) rebuilds the expected values and pixel digests.

The Linux musl package also passed 49/49 upstream smoke checks and agreed with Blood on all 364 extraction results. Both met 359 stored expectations. The controller checks included Selenium, BiDi, Playwright, Puppeteer and MCP on Linux, and direct DevTools, Playwright, Puppeteer and MCP on Windows. These checks use local test pages and do not establish equal browsing behavior on arbitrary sites.

## CSS follow-up

The optimized musl CLI passed **19/32** original [CSS cases](../../wpt/0.3.1/portable-css.csv) using the same files as the [dev.17 debug check](../../wpt/0.3.1-dev.17-focused/README.md). All 17 earlier passes held. Both border image source and mask image interpolation finished successfully under the normal deadlines. This subset overlaps the full selection and contributes no additional files. [Raw outcomes](../../wpt/0.3.1/portable-css.json) include the remaining failures.

## Verification from the checkout

```sh
node bench/js/portable_check.mjs bench/js/0.3.1/portable-windows-x64.json bench/js/0.3.1/portable-linux-musl-x64.json
python3 -B tests/wpt/release_css.py --check
```

See the [portable driver instructions](../README.md#portable-correctness-check) for new measurements and the [WPT lab guide](../../../tests/wpt/README.md#linux-musl-download) for the isolated runner.
