# Linux x86-64 inline-cache measurements

The final two runs of `run_bench_fast.sh` used the same WSL machine, Rust 1.99.1, thin LTO and 16 codegen units. The baseline came from `48a6dd8`. Each run included its own Blood v0.1.14 control. The CDP driver labels the last column 0.1.13 even though the script supplies the 0.1.14 binary. One-second CPU idle samples before, between and after the runs were 99.9%, 99.9%, 99.9%.

Times are medians in milliseconds. Lower is faster. The script uses 7 microbenchmark rounds, 8 interaction rounds, 4 framework rounds and 24 CDP rounds. It checks row counts, total height and final row geometry at each step, plus all row contents in the first measured round.

## Results

Crowser improved on 15 of the 16 measured framework interactions relative to the baseline. Preact move fell 30.6% and Vue filter fell 37.6%. Vue update rose from 31.31 to 31.61 ms. Svelte move was the only framework task faster than its paired Blood run. The new scalar call and shape addition paths had no hits during the instrumented framework pass.

Sibling traversal and integer parse-and-sum beat both their paired Blood medians and the 0.45 and 0.28 ms goals. Allocation beat Blood but missed 4.5 ms. Some microbenchmarks slowed down, including property reads, closure calls and setting innerHTML. The tables retain both controls because run-to-run variation matters, especially for the narrow sibling traversal lead.

## Microbenchmarks

| Workload | 48a6dd8 | Blood with baseline | Inline IC | Blood with inline IC |
| --- | ---: | ---: | ---: | ---: |
| `loop_add_1m` | 0.273 | 0.262 | 0.257 | 0.263 |
| `obj_alloc_50k` | 6.338 | 6.193 | 5.583 | 6.112 |
| `prop_read_500k` | 0.497 | 13.560 | 0.512 | 13.558 |
| `closure_call_200k` | 0.700 | 3.713 | 0.734 | 3.681 |
| `map_get_set_50k` | 5.693 | 6.663 | 5.280 | 6.549 |
| `proxy_get_50k` | 4.339 | 9.603 | 4.326 | 9.471 |
| `dom_create_1k` | 2.748 | 1.516 | 3.035 | 1.656 |
| `dom_clone_1k` | 1.484 | 0.999 | 1.576 | 1.026 |
| `dom_append_1k` | 1.898 | 0.915 | 2.054 | 0.996 |
| `dom_remove_333` | 2.522 | 2.569 | 2.791 | 2.857 |
| `dom_remove_only_333` | 0.702 | 0.432 | 0.740 | 0.470 |
| `dom_insertBefore_move` | 0.269 | 0.240 | 0.270 | 0.273 |
| `dom_text_patch_1k` | 0.896 | 0.566 | 0.828 | 0.581 |
| `dom_sibling_walk_10k` | 1.584 | 0.427 | 0.447 | 0.460 |
| `dom_classname_1k` | 0.623 | 0.571 | 0.668 | 0.614 |
| `dom_innerHTML_1k` | 1.363 | 1.328 | 1.931 | 1.669 |

## Interactions

| Workload | 48a6dd8 | Blood with baseline | Inline IC | Blood with inline IC |
| --- | ---: | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 4.777 | 2.834 | 5.030 | 2.737 |
| Parse and lay out a 1,000-row template | 3.303 | 2.165 | 3.077 | 2.035 |
| Update 100 of 1,000 live rows | 0.879 | 0.922 | 0.890 | 0.889 |
| Select and read 500 matching rows | 0.591 | 0.428 | 0.548 | 0.426 |
| Dispatch 1,000 bubbling events | 3.050 | 2.222 | 2.792 | 2.086 |
| Restyle and measure 1,000 rows | 0.978 | 0.972 | 0.981 | 0.959 |
| Parse and aggregate 10,000 objects | 2.385 | 4.061 | 2.441 | 4.096 |
| Build, filter and sort 10,000 records | 2.010 | 2.907 | 1.828 | 2.747 |
| Repaint and capture 300 tiles | 2.556 | 2.798 | 2.365 | 2.728 |

## Frameworks

| Workload | 48a6dd8 | Blood with baseline | Inline IC | Blood with inline IC |
| --- | ---: | ---: | ---: | ---: |
| react load | 104.60 | 45.72 | 101.41 | 46.10 |
| react update | 44.09 | 22.77 | 41.55 | 23.00 |
| react move | 44.15 | 21.27 | 39.27 | 20.25 |
| react filter | 30.89 | 13.08 | 28.44 | 13.44 |
| react restore | 48.72 | 21.67 | 46.43 | 21.56 |
| preact load | 71.34 | 40.41 | 68.26 | 40.67 |
| preact update | 43.06 | 22.12 | 38.08 | 22.85 |
| preact move | 92.74 | 45.77 | 64.34 | 46.23 |
| preact filter | 43.64 | 19.59 | 32.27 | 19.98 |
| preact restore | 67.87 | 31.98 | 52.06 | 32.42 |
| vue load | 63.86 | 37.70 | 63.92 | 36.84 |
| vue update | 31.31 | 20.04 | 31.61 | 19.89 |
| vue move | 30.36 | 16.26 | 29.90 | 15.76 |
| vue filter | 37.88 | 11.54 | 23.63 | 11.70 |
| vue restore | 34.45 | 16.50 | 34.19 | 16.30 |
| svelte load | 86.30 | 36.46 | 82.00 | 35.58 |
| svelte update | 6.33 | 4.62 | 6.09 | 4.47 |
| svelte move | 3.36 | 3.94 | 3.10 | 3.97 |
| svelte filter | 5.93 | 3.68 | 5.55 | 3.84 |
| svelte restore | 23.35 | 11.58 | 21.98 | 11.43 |

## CDP

| Workload | 48a6dd8 | Blood with baseline | Inline IC | Blood with inline IC |
| --- | ---: | ---: | ---: | ---: |
| Navigate + verify 100 paragraphs | 2.481 | 1.366 | 2.137 | 1.244 |
| Evaluate one expression | 0.189 | 0.195 | 0.187 | 0.205 |
| Query 100 DOM nodes | 0.273 | 0.271 | 0.256 | 0.269 |
| Build and read 200 list items | 0.559 | 0.357 | 0.584 | 0.375 |
| Dispatch 50 DOM events | 0.284 | 0.371 | 0.283 | 0.380 |
| Change style and measure geometry | 0.262 | 0.322 | 0.250 | 0.311 |
| Parse and sum 1,000 integers | 0.352 | 0.356 | 0.247 | 0.339 |
| Capture 640x480 PNG | 0.728 | 0.906 | 0.668 | 0.864 |

## Native execution

A separate instrumented pass with `BOA_JIT_STATS=1` loaded each page, ran update, move, filter and restore with seed 182, and reset the rows after update and move. Counts include page load. Native entries count local VM runs that completed at least one native step. The other rates are successful fast paths divided by attempts at emitted sites. Named accesses include array length. The binding counters cover emitted lexical accesses. A slot hit may use typed assignment for string, symbol or BigInt ownership. The counters exclude generic interpreter-only operations.

| Framework | Native entries | Named IC | Dense index | Lexical | Direct scalar calls | Inline additions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| react | 617,535/649,376 (95.10%) | 4,738,754/4,981,356 (95.13%) | 27,525/97,837 (28.13%) | 858,035/858,035 (100.00%) | 0 | 0 |
| preact | 698,892/730,988 (95.61%) | 4,077,035/4,356,768 (93.58%) | 1,268,222/1,329,511 (95.39%) | 249,700/249,700 (100.00%) | 0 | 0 |
| vue | 593,286/614,549 (96.54%) | 417,451/544,362 (76.69%) | 106,497/138,323 (76.99%) | 377,668/377,668 (100.00%) | 0 | 0 |
| svelte | 150,549/167,706 (89.77%) | 304,528/318,746 (95.54%) | 12,965/36,210 (35.81%) | 383,539/383,539 (100.00%) | 0 | 0 |

A separate synthetic probe recorded 4,887 direct scalar calls and 4,928 inline shape transitions. Both call and transition loops ran 5,000 iterations. These are excluded from the framework table.

Only checked two-argument integer leaf expressions enter a native callee directly. Calls with observable frames, reentry, exceptions or GC keep the VM transfer path. The native link traversal is a guarded synchronous VM loop calling the actual native getter. Other accessors can still return to dispatch.

## CPU samples

The baseline profile used the process CPU timer and instruction addresses matched to the release symbol table. These are exclusive samples. Inlined work can be attributed to the enclosing symbol. The helper list in each row covers at least 90% of the samples attributed to JIT helpers. The total includes other engine work and generated or external code.

| Operation | All samples | Helper samples | Most frequent helpers and counts |
| --- | ---: | ---: | --- |
| react update | 450 | 115 | GetPropertyByName 36, CopyNamedField 14, leave 8, resume 8, SetPropertyByName 7, call 7, PushBinding 7, GetName 6, assign 4, PushFromRegister 3, JumpIfFalse 3, GetLengthProperty 2 |
| preact update | 531 | 85 | GetPropertyByName 36, assign 6, call 4, leave 4, PushRegisterPair 3, TestType 3, resume 3, GetLengthProperty 2, GetArgumentRange 2, JumpIfFalse 2, PushFromRegister 2, SetPropertyByName 2, PushBinding 2, JumpIfTrue 2, DefInitVar 2, SetPropertyByValue 1, JumpIfLooseEqual 1 |
| preact move | 952 | 85 | GetPropertyByName 33, assign 10, GetName 3, PushBinding 3, StoreRecord 3, PopIntoRegister 3, resume 3, StoreLiteral 3, SetPropertyByName 3, DefInitVar 2, leave 2, PushRegisterPair 2, GetNameAndLocator 2, JumpIfFalse 2, GetArgument 1, call 1, PrepareNamedCall 1 |
| vue update | 377 | 57 | leave 13, call 7, GetPropertyByName 7, PushFromRegister 5, resume 4, PushBinding 4, assign 4, GetArgumentDefaults 2, GetArgument 2, PutLexicalValue 2, GetName 2 |
| vue filter | 270 | 44 | GetPropertyByName 6, GetName 5, leave 5, JumpIfFalse 4, StoreRecord 3, call 3, resume 3, PushFromRegister 3, PushBinding 2, GetArgumentDefaults 1, PopIntoRegister 1, SetName 1, GetArgument 1, SetPropertyByName 1, GetArgumentRange 1 |
| svelte update | 166 | 32 | GetPropertyByName 12, resume 6, leave 3, JumpIfFalse 2, StrictNotEq 2, SetNameByLocator 1, BitwiseLiteral 1, StoreLiteral 1, PushBinding 1 |
| sibling traversal | 175 | 8 | GetPropertyByName 5, JumpIfFalse 3 |

In the baseline, prototype owner lookup accounted for 53 of 175 sibling traversal samples. The local interpreter accounted for 323 of 952 Preact move samples and 33 of 270 Vue filter samples. Further sampling found repeated dense record searches, including temporary register reuse for numeric constants. An intermediate parse-and-sum profile collected 85 samples with none in JIT helpers. These profiles do not establish a major GC pause as the cause of the historical Vue or Preact results.

A separate profile used 24 fresh pages per engine and workload, following the benchmark action sequence. It matched instruction addresses to symbol ranges including their sizes. The values below are sample counts, with the total for each profile in the first numeric column. The timer measures CPU use and cannot establish the maximum duration of a pause.

| Workload and engine | Total | Local interpreter | JIT helpers | Directly in minor collector |
| --- | ---: | ---: | ---: | ---: |
| Preact move, baseline | 589 | 181 | 45 | 26 |
| Preact move, inline IC | 431 | 20 | 27 | 21 |
| Vue filter, baseline | 232 | 17 | 33 | 7 |
| Vue filter, inline IC | 138 | 12 | 14 | 0 |

The reduction in local interpreter time on Preact move is consistent with staying in native code when an integer overwrites a temporary array handle. The Vue filter sample is smaller and includes several different sources of work. No single cause is established for its full timing change.

## Implementation boundaries

The native tier reads up to four live cache entries by non-reused layout ID and falls back on a failed guard. Plain objects keep four slots inline. When they spill, the full slice moves to a contiguous allocation. The header and slot offsets are derived from Rust layouts and the locked vector representation. Published code stays read-execute. Inline property additions use a traced target shape and an epoch guard. Counted object handles preserve old-to-young edges. A typed assignment remains necessary for non-object reference owners and exceptional counts.

Depth-indexed lexical records retain their traced parents. A poisoned scope, object environment, absent initialization bit or unsupported binding kind returns to the VM. Array index mapping and reduction require a decoded side-effect-free callback, guarded input representation and a bounded interrupt budget. The slab allocator checks the entire record batch against the remaining collection budget before publishing the first object.

## Verification

Both thin-LTO and stock fat-LTO builds passed. Locked Clippy with all targets and warnings denied passed. The root tests passed 42 unit and 819 integration cases. The collector passed 44 tests. A separate debug harness ran the JIT cases with JIT enabled and disabled on fresh threads, and counted anonymous executable mappings through `/proc/self/maps`. It passed all 14 checks, including 24 rounds of 50,000 linked records with collection inside the loop and 24 context teardowns.

Both release builds matched Node 12.22.9 with nullish coalescing enabled on 128,800 generated cases, 31,200 additional randomized and lexical results and 16 other programs. A separate browser test matched the baseline when a native prototype getter was replaced, restored, shadowed by a throwing own getter and invoked reentrantly. Node comparisons used a no-op collection hook and omitted the WeakRef section unavailable in that Node release. The Rust harness exercised actual collection and WeakRef.

Test262 revision `3bdf15a6e251c469fea90cc613486b84272785a7` produced identical baseline and revised rows across the three repository selections after deduplication. Of 19,233 variants, 17,497 passed, 1,718 were skipped and 18 already failed on the baseline.

The linked-record harness retained 130,032 managed bytes (145,728 with tracking) and 8,192 executable bytes at each round boundary. After context destruction and collection, both the managed heap with tracking and the executable mappings returned to zero. In the separate 5,000-request run with 200 clients, aggregate worker RSS stayed constant and listener RSS decreased by 1,966,080 bytes from the first burst to idle.

| Sample | Listener bytes | Worker bytes | Workers |
| --- | ---: | ---: | ---: |
| 1 | 26,812,416 | 90,394,624 | 4 |
| 2 | 26,669,056 | 90,394,624 | 4 |
| 3 | 25,468,928 | 90,394,624 | 4 |
| 4 | 25,006,080 | 90,394,624 | 4 |
| 5 | 24,846,336 | 90,394,624 | 4 |
| Idle | 24,846,336 | 90,394,624 | 4 |

### Thin-LTO binary SHA-256

- Baseline `c2187a17112987e179df620d41c94ed2eb2cab7220eec492b9be9dbd7075e96c`
- Inline IC `e74cc595b2f4c2d6e02c357e04264f1d1b44f83891ffd06208f7c1caf3749779`
