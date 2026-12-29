# Portable rendering checks for Crowser 0.3.1-dev.16

The [Windows x64](portable-windows-x64.json) and [Linux musl x64](portable-linux-musl-x64.json) executables came from [the portable build](https://github.com/adybag14-cyber/Crowser/actions/runs/52562842022) of [71e26cd](https://github.com/adybag14-cyber/Crowser/commit/71e26cdd3c886f165eb8789c1d81e5cd51a29514). Both binary digests matched the respective BUILD.json files. These checks verify output. The [CPU-specific Linux executable](native-linux-x64.json) used for timing returned the same job and pixel digests.

| Check per binary | Expected | Windows | Linux musl |
| --- | ---: | ---: | ---: |
| Page and input combinations | 27 | 27 | 27 |
| Complete list rows | 12,000 | 12,000 | 12,000 |
| Captures at 640 × 480 | 3 | 3 | 3 |
| Matching RGBA pixels | 921,600 | 921,600 | 921,600 |

Each page runs three inputs. The test returns all 3,000 rows for a list page together in a single CLI response. It verifies row text, attributes and ordering after each input, as well as layout geometry. The event fixture resets its total before dispatching the next 1,000 events. The paint fixture checks every pixel after each update, including the return to the initial pattern.

## Failure and correction

Dev.15 on both platforms stopped at the first mounted list. Both returned exit 6 with a script error at column 20,001. Detailed command results passed through a console formatter that truncates long strings. Dev.16 passes the settled JSON string to the parser directly. A separate Rust regression covers Unicode text across that boundary, all 3,000 rows and a BigInt. The console formatter and script budgets remain unchanged.

The original three-browser interaction driver uses DevTools and checks the rows outside the timed interval. It did not exercise this CLI return path. Its pages, expectations and measurement method stayed fixed.

## Reproduction

Run the [portable driver](../portable.mjs) on each executable as described in the [lab guide](../README.md#portable-correctness-check). The following command checks the recorded result digests against the original references and independently generated tile pixels.

```sh
cd bench/js
node portable_check.mjs 0.3.1-dev.16/portable-windows-x64.json 0.3.1-dev.16/portable-linux-musl-x64.json
```
