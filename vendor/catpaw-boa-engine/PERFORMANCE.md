# Linux x86-64 measurements

Crowser started from `1813d37`. Both Crowser binaries used Rust 1.99.1, thin LTO and 16 codegen units. These tables show the final back-to-back runs of the supplied `run_bench_fast.sh` on the same WSL machine. One-second CPU samples immediately before and after both runs showed 99.9% idle. Each run used Blood 0.1.14 as its comparison. Both Blood columns are included because the timings vary between runs. The CDP driver prints a stale 0.1.13 label for the last executable. The script passed the 0.1.14 binary.

Timings are medians in milliseconds. Lower is faster. The script uses seven microbenchmark rounds, eight interaction rounds, four framework rounds and 24 CDP rounds. The framework driver checked row counts and geometry at each step and compared all row contents on the first measured round.

## Microbenchmarks

| Workload | 1813d37 | Blood paired with baseline | Revised | Blood paired with revised |
| --- | ---: | ---: | ---: | ---: |
| `loop_add_1m` | 0.270 | 0.315 | 0.262 | 0.275 |
| `obj_alloc_50k` | 6.914 | 6.057 | 6.368 | 5.900 |
| `prop_read_500k` | 0.433 | 13.125 | 0.491 | 13.247 |
| `closure_call_200k` | 0.669 | 3.597 | 0.726 | 3.628 |
| `map_get_set_50k` | 4.429 | 6.516 | 4.939 | 6.333 |
| `proxy_get_50k` | 4.293 | 9.699 | 4.189 | 9.361 |
| `dom_create_1k` | 2.829 | 1.504 | 3.264 | 1.585 |
| `dom_clone_1k` | 1.681 | 0.954 | 1.643 | 0.988 |
| `dom_append_1k` | 1.990 | 0.903 | 1.935 | 0.929 |
| `dom_remove_333` | 3.331 | 2.739 | 3.266 | 2.702 |
| `dom_remove_only_333` | 0.884 | 0.490 | 0.766 | 0.478 |
| `dom_insertBefore_move` | 0.336 | 0.280 | 0.360 | 0.296 |
| `dom_text_patch_1k` | 0.855 | 0.600 | 1.024 | 0.591 |
| `dom_sibling_walk_10k` | 1.354 | 0.456 | 1.761 | 0.461 |
| `dom_classname_1k` | 0.684 | 0.609 | 0.740 | 0.610 |
| `dom_innerHTML_1k` | 1.762 | 1.315 | 1.745 | 1.356 |

## Interactions

| Workload | 1813d37 | Blood paired with baseline | Revised | Blood paired with revised |
| --- | ---: | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 4.799 | 2.674 | 4.978 | 2.850 |
| Parse and lay out a 1,000-row template | 3.372 | 2.174 | 3.383 | 2.091 |
| Update 100 of 1,000 live rows | 0.880 | 0.899 | 0.860 | 0.878 |
| Select and read 500 matching rows | 0.549 | 0.435 | 0.575 | 0.404 |
| Dispatch 1,000 bubbling events | 3.031 | 2.222 | 2.749 | 2.261 |
| Restyle and measure 1,000 rows | 0.923 | 0.935 | 0.877 | 0.878 |
| Parse and aggregate 10,000 objects | 2.497 | 4.037 | 2.497 | 4.080 |
| Build, filter and sort 10,000 records | 3.414 | 2.960 | 2.044 | 2.796 |
| Repaint and capture 300 tiles | 2.331 | 2.831 | 2.325 | 2.806 |

## Frameworks

| Workload | 1813d37 | Blood paired with baseline | Revised | Blood paired with revised |
| --- | ---: | ---: | ---: | ---: |
| react load | 113.96 | 44.49 | 116.36 | 44.62 |
| react update | 43.08 | 22.44 | 43.52 | 22.28 |
| react move | 41.56 | 20.63 | 42.95 | 19.97 |
| react filter | 27.94 | 12.59 | 29.24 | 12.52 |
| react restore | 47.25 | 20.49 | 48.43 | 20.58 |
| preact load | 82.37 | 39.71 | 83.41 | 40.19 |
| preact update | 40.07 | 22.22 | 41.29 | 21.70 |
| preact move | 74.97 | 45.36 | 73.50 | 44.77 |
| preact filter | 40.66 | 19.22 | 40.75 | 19.83 |
| preact restore | 94.38 | 31.42 | 82.35 | 32.65 |
| vue load | 71.30 | 36.79 | 77.97 | 35.65 |
| vue update | 27.73 | 19.89 | 30.35 | 18.93 |
| vue move | 27.28 | 15.82 | 29.75 | 15.18 |
| vue filter | 21.24 | 11.36 | 23.20 | 10.77 |
| vue restore | 31.55 | 16.49 | 33.21 | 15.73 |
| svelte load | 85.81 | 35.96 | 94.09 | 35.17 |
| svelte update | 5.49 | 5.06 | 6.11 | 4.66 |
| svelte move | 2.91 | 4.44 | 3.11 | 3.94 |
| svelte filter | 5.26 | 4.29 | 6.08 | 3.82 |
| svelte restore | 19.53 | 11.95 | 22.07 | 11.63 |

## CDP latency

| Workload | 1813d37 | Blood paired with baseline | Revised | Blood paired with revised |
| --- | ---: | ---: | ---: | ---: |
| Navigate + verify 100 paragraphs | 15.741 | 1.437 | 16.007 | 1.360 |
| Evaluate one expression | 0.181 | 0.192 | 0.177 | 0.194 |
| Query 100 DOM nodes | 0.257 | 0.259 | 0.270 | 0.279 |
| Build and read 200 list items | 0.540 | 0.379 | 0.569 | 0.364 |
| Dispatch 50 DOM events | 0.283 | 0.378 | 0.285 | 0.368 |
| Change style and measure geometry | 0.240 | 0.299 | 0.237 | 0.312 |
| Parse and sum 1,000 integers | 0.298 | 0.333 | 0.310 | 0.343 |
| Capture 640x480 PNG | 0.652 | 0.773 | 0.695 | 0.839 |

## Native execution

A separate run with `BOA_JIT_STATS=1` loaded each framework in a fresh browser, then ran update, move, filter and restore, resetting the initial list after update and move. Counts include initialization and resets. A hit counts one local VM run that executed at least one native instruction. It can contain helper calls or side exits. The last column counts native transfers between compiled frames.

| Framework | Compiled blocks | Hits | Local runs | Hit rate | Transfers |
| --- | ---: | ---: | ---: | ---: | ---: |
| React | 202 | 631465 | 674244 | 93.66% | 1513628 |
| Preact | 95 | 841154 | 887172 | 94.81% | 397698 |
| Vue | 140 | 606204 | 640186 | 94.69% | 829192 |
| Svelte | 201 | 166626 | 194495 | 85.67% | 272872 |

## Allocation latency and context creation

A separate 101-round CDP test rotated the execution order of the three browsers. Each expression created 50,000 objects. The top microbenchmark table reports the supplied script’s seven-round median.

| Engine | Median ms | p90 ms | p99 ms | Mean ms |
| --- | ---: | ---: | ---: | ---: |
| 1813d37 | 8.719 | 34.579 | 36.618 | 13.712 |
| Revised | 6.394 | 6.645 | 7.742 | 6.402 |
| Blood 0.1.14 | 5.106 | 7.547 | 8.156 | 5.624 |

A separate release harness timed 100 calls to `Context::default()`, which uses the context builder. The median dropped from 149 to 81 microseconds, with destruction and forced collection outside the timed interval. This measures standalone realm creation. End-to-end navigation includes browser setup and bindings.

## Collection and correctness checks

The isolated baseline opcode profile counted 2,020,526 dispatches across 50 blocks in React update, 1,980,548 across 17 in Preact update, 1,031,740 across 38 in Vue update, 141,875 across 93 in Svelte update and 732,477 across 140 in Svelte restore. Named reads accounted for 265,466, 270,099, 104,463, 17,602 and 52,797 respectively. React’s busiest block occupied 1,248 bytecode bytes. Preact’s top three occupied 1,221, 735 and 2,124 bytes. No collection occurred during those individual update samples.

For a separate diagnostic, one CLI evaluation ran 24 indirect evaluations of the 50,000-record allocation body. Debugger breakpoints timed collector entry to return. They add overhead and the evaluation scope differs from individual browser requests. The baseline had 10 full collections with a median of 11.870 ms. The revision had 16 standalone minor collections with a median of 4.933 ms, and two full collections lasting 26.815 and 25.583 ms. Full collections include a nursery pass. Those nested passes are excluded from the minor count. This experiment still shows costly major pauses.

The 5,000-request test used 200 clients. Aggregate worker RSS stayed at 93,229,056 bytes across five bursts and idle. Listener RSS went from 26,476,544 to 25,305,088 bytes. A separate 24-round test allocated 50,000 linked records per round with collection during calls. Live managed bytes settled at 130,072 after warmup. After dropping the context and forcing collection, managed bytes and tracking bytes were both zero. A second 24-context test also checked that mapped executable bytes returned to zero.

The locked root test suite passed 855 tests and the GC package passed 43. Eight engine tests ran in a temporary harness because the vendored engine's development dependencies were unavailable as a locked workspace test target. A separate deterministic comparison used 140 generated functions across 128,800 calls with numeric edge cases, coercions, short circuits, symbols, objects and exceptions. All function checksums matched across the baseline and revised interpreter and JIT.

A 1,320,000-record test retained rows, cycles, weak keys and nested objects. The baseline, revised interpreter and revised native tier gave the same checksum of 146,092,314 and retained 11,715 expected keys. The repository’s three Test262 selections at `3bdf15a6e251c469fea90cc613486b84272785a7` matched every recorded status and reason across 19,233 variants. They include 17,497 passes, 1,718 skips and 18 pre-existing failures.

## Interpretation

The revised engine met the standalone context and 10,000-record targets. It beat Blood on allocation p90 and p99, while the allocation median was still higher. Svelte move remained the only framework win. Preact restore improved substantially over the baseline. Most other framework timings regressed. The high native entry rates coexist with frequent helper calls, checked VM frame transitions and fallback execution. These measurements do not establish a framework speedup from the compiler.
