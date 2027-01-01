# JIT v5 on Linux x86-64

In the quietest of three balanced 12-round runs, v5 improved 19 of 20 framework medians over `08ae1ac`. Updates took 4.4% less time on React, 11.9% less on Preact, 6.0% less on Vue and 0.5% less on Svelte. Svelte filter rose from 5.23 to 5.26 ms. Only Svelte move beat Blood v0.1.14 among the 20 tasks, at 2.68 versus 4.37 ms. Blood had the lower median on all four updates across all three balanced runs. Vue update edged ahead in a separate two-browser run (21.76 versus 22.21 ms), so its ranking depended on the run. V5 beat Blood on all six balanced JS cases.

Results varied with load. In the busiest run, React, Vue and Svelte updates were slower than the baseline. Preact update was faster in every balanced run. A 0.03 ms difference on Svelte update is too small to establish a consistent gain.

## Execution changes

- Scalar literals already had immediate stores. The program now owns stable handles for string and bigint literals. A shared x86-64 assignment routine checks both owners before changing either count. Last-owner strings, slices, symbols, bigints and saturated counts retain typed assignment. Native return still scans the frame, with direct releases for non-final sequential strings and no release for static strings. The string offsets depend on the locked `boa_string` layout. Revalidate the vtable length, kind and sequential refcount offsets when upgrading that crate.
- Branches handle identity, integer comparisons, nullish values and common truth tests directly. NaN, mixed numeric representations, coercion, equal-length distinct strings and potentially exotic callables take guarded paths. Immediate bitwise operations, argument moves, `this`, lexical initialization and locator writes use the active frame or deferred activation. Global own data slots use layout stamps. Length reads cover strings, arrays, ordinary cached data properties and mapped arguments with the original template layout. Up to five parameter aliases fit in the mapped arguments object. Larger maps use a boxed slice.
- Iterator records carry the current direct value, completion flag and cursor. Dense value steps check the realm intrinsic, payload type, borrow state and representation. For-in sites cache up to 64 consecutive enumerable string keys, with layout and prototype invalidation. Holes, custom methods, changing shapes and inherited keys can resume ordinary iteration.
- Eligible same-realm native calls, named invokes and cached accessors leave generated code with roots published. The first borrow of the VM reconstructs frames and the shadow stack, including through a shared context. Throws and pending deadline polls also force restoration. The property name `nextSibling` is used for counters only. A successful host call that needs no VM access resumes through the return trampoline.
- Declarative environments keep up to two bindings inline. Frames with 3–32 bindings reuse the property buffer pool in classes of 8, 16 and 32. The initialization mask preserves temporal dead zones. Page creation, wide frames and the environment object itself can still allocate. Empty pages are released.

## Update counters

With `BOA_JIT_STATS=1`, separate release processes measured load plus `showList("update",182)` minus load alone. The totals across one update of each framework fell from 1,408,283 to 370,106 Rust opcode helper calls (-73.7%) and from 28,280 to 16,319 reconstructed frames. Opcode counters exclude the shared assignment routine and typed ownership fallbacks. Elapsed times are measured separately with counters disabled.

| Framework | Opcode helpers | Direct entries | Rebuilt frames | Avoided rebuild | Native returns | No typed drop |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| React | 439,761 → 135,265 | 122,832 → 122,832 | 6,409 → 6,409 | 94.8% → 94.8% | 108,643 → 108,643 | 70,460 → 105,113 |
| Preact | 561,189 → 128,454 | 47,015 → 47,015 | 16,851 → 5,410 | 64.2% → 88.5% | 24,461 → 24,461 | 12,741 → 24,461 |
| Vue | 376,794 → 97,363 | 89,162 → 89,162 | 3,930 → 3,610 | 95.6% → 96.0% | 70,844 → 70,844 | 23,792 → 67,614 |
| Svelte | 30,539 → 9,024 | 8,985 → 8,986 | 1,090 → 890 | 87.9% → 90.1% | 5,756 → 5,757 | 5,257 → 5,558 |

| Framework | GetPropertyByName frames | Host calls resumed | Host calls restored | Sibling calls resumed | Sibling calls restored |
| --- | ---: | ---: | ---: | ---: | ---: |
| React | 198 → 198 | 143 | 1,276 | 0 | 0 |
| Preact | 12,733 → 2,143 | 3,262 | 980 | 2,986 | 0 |
| Vue | 2 → 2 | 182 | 0 | 0 | 0 |
| Svelte | 0 → 0 | 304 | 100 | 0 | 0 |

The v4 debug probe attributed 12,761 Preact frames to `nextSibling`. The paired release baseline counted all named property reads together. A host call can account for several frames, and the new call counters exclude misses and interpreter calls. The optimized sibling path recorded zero restorations. Other property reads and polls still rebuilt frames.

| Opcode helpers | React | Preact | Vue | Svelte |
| --- | ---: | ---: | ---: | ---: |
| StoreLiteral | 51,668 → 0 | 65,685 → 0 | 72,386 → 0 | 996 → 0 |
| JumpIfLooseDifferent | 0 → 0 | 62,387 → 13,197 | 0 → 0 | 0 → 0 |
| JumpIfLooseNull | 1,000 → 0 | 29,881 → 0 | 3,999 → 0 | 0 → 0 |
| GetArgument | 15,200 → 0 | 26,999 → 0 | 44,989 → 1 | 2,088 → 0 |
| Case | 36,334 → 2,100 | 1,999 → 100 | 20,062 → 2,155 | 100 → 0 |
| PutLexicalValue | 13,001 → 0 | 19,003 → 0 | 31,986 → 0 | 102 → 0 |
| DefVar | 0 → 0 | 28,001 → 0 | 0 → 0 | 2 → 0 |
| DefInitVar | 7,999 → 0 | 28,001 → 0 | 0 → 0 | 2 → 0 |
| JumpIfFalse | 11,696 → 1 | 11,000 → 0 | 27,951 → 2 | 1,998 → 0 |
| JumpIfTrue | 0 → 0 | 6,998 → 0 | 0 → 0 | 0 → 0 |
| BitwiseLiteral | 10,429 → 0 | 0 → 0 | 3,997 → 0 | 6,207 → 0 |
| This | 1,125 → 0 | 0 → 0 | 0 → 0 | 2,728 → 0 |
| GetLocator | 11,636 → 0 | 6 → 0 | 0 → 0 | 3,650 → 1 |
| SetNameByLocator | 11,640 → 17 | 7,007 → 7 | 0 → 0 | 4,044 → 1,207 |
| GetNameGlobal | 1,003 → 4 | 7,998 → 0 | 5,999 → 4 | 2 → 2 |
| GetLengthProperty | 4,000 → 0 | 7,999 → 0 | 4,000 → 0 | 0 → 0 |
| IteratorDone | 23,985 → 0 | 23,995 → 0 | 7,971 → 0 | 97 → 0 |
| IteratorNext | 23,988 → 12 | 23,997 → 4 | 7,970 → 12 | 96 → 5 |
| IteratorValue | 14,996 → 0 | 15,000 → 0 | 5,977 → 0 | 93 → 1 |

The most frequent remaining helper in React, Preact and Vue updates was `GetPropertyByName` (25,023, 25,049 and 28,989 calls). On Svelte, `PrepareNamedCall` led with 1,563 calls. Coercion, mutation and dynamic binding resolution still require fallbacks.

## Allocator sampling

A separate Linux SIGPROF run sampled instruction pointers during 96 updates per framework and build, after four warmups. The gate excluded the reset between updates. Counts cover the entire process, including layout, JIT mappings and GC. The samples cannot isolate binding allocations and the counts vary with load. Page extension accounted for 73 of 2,716 samples on the baseline and 45 of 2,835 on v5. The shared assembly routine `boa_copy_value` accounted for 284 v5 samples. The old copy routine lived in anonymous JIT mappings, so its baseline cost cannot be separated here.

| Framework | Samples | mi_page_free_list_extend | Sample share | mi_wmalloc family |
| --- | ---: | ---: | ---: | ---: |
| React | 1030 → 979 | 31 → 15 | 3.0% → 1.5% | 11 → 21 |
| Preact | 893 → 1030 | 13 → 12 | 1.5% → 1.2% | 44 → 32 |
| Vue | 651 → 676 | 26 → 18 | 4.0% → 2.7% | 18 → 13 |
| Svelte | 142 → 150 | 3 → 0 | 2.1% → 0.0% | 6 → 6 |

## Verification

- Rust 1.99.1, locked dependencies, six jobs. All-target Clippy with warnings denied, 45 GC tests and 864 workspace tests passed. The workspace count includes the GC tests. The vendored engine was also tested separately with the workspace dependency artifacts, isolating 31 JIT tests and one binding test from unrelated dev dependencies.
- All 275 differential cases agreed between the interpreter and JIT with real collections. The stock release CLI used a no-op collection hook and matched the baseline on all cases. Node 24.13.0 agreed on 273. Both Boa revisions differed from Node when a pending key became non-enumerable or the prototype gained a key during for-in.
- A native getter forced collection, inspected the VM stack and called JS. A second getter threw directly. A DOM probe checked 1,500 successful sibling reads, a throwing `map` callback, a proxy trap and an illegal receiver. Another DOM probe saw both JS callers in all 320 synchronous event callbacks and caught four exceptions from attribute conversion. Full error stacks matched with and without the JIT.
- Test262 `3bdf15a6e251c469fea90cc613486b84272785a7` ran in a network namespace. The extended selection combined the documented core with a reconstruction of the unwind selection. All 20,765 rows matched the baseline, with 18,785 passes, 1,959 skips and 21 existing failures. Unwind additions were statement `try`, `throw`, `generators` and expression `generators`, `await`. Another 1,710 variants covering the arguments object, class arguments, switches, branches, bitwise operations, shifts, equality and `this` also matched, with 1,366 passes, 335 skips and 9 existing failures.
- After warmup, 24 rounds built 50,000 linked 27-field records and 1,563 closures per round. Each collection retained 133,008 managed bytes, 202,744 including tracking and pages, and 40,960 executable bytes. All three readings reached zero on teardown.
- `tests/burst_memory.py` ran 5,000 requests with 200 clients. Aggregate RSS across four workers stayed at 74,964,992 bytes after every burst and after idle.

## Stock fat LTO timings

All values are median milliseconds. Both Crowser builds used `cargo +1.99.1 build --locked --release -j 6` in the dedicated target directory. The lab `bench_frameworks.py` driver interleaved all three binaries, rotating through the six orders twice after one warmup. Every operation checked row count, total height and the last row’s y and height. The first measured round compared every row. The paired `run_bench_fast.sh` runs have separate Blood v0.1.14 controls A and B for the baseline and v5. All Blood columns use v0.1.14.

Average CPU idle from `/proc/stat` was 85.70% during frameworks, 87.51% and 87.68% during the paired scripts, and 89.69% during the balanced JS cases. Other workers were active. Small differences can reflect load. The primary tables use the full run with the highest CPU idle during the 12-round framework test. Both repeats are included below.

| Framework task | 08ae1ac | V5 | Blood | 4r base | 4r Blood A | 4r v5 | 4r Blood B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| React load | 94.45 | 91.19 | 48.15 | 91.58 | 48.69 | 98.37 | 49.91 |
| React update | 30.34 | 28.99 | 24.12 | 34.04 | 24.68 | 29.73 | 23.98 |
| React move | 32.14 | 31.58 | 29.12 | 27.06 | 21.25 | 32.51 | 23.85 |
| React filter | 21.32 | 20.02 | 13.44 | 20.86 | 14.62 | 19.74 | 13.76 |
| React restore | 35.54 | 33.62 | 22.67 | 33.96 | 23.20 | 33.08 | 22.08 |
| Preact load | 58.99 | 57.30 | 42.05 | 57.88 | 42.42 | 56.16 | 42.19 |
| Preact update | 29.76 | 26.22 | 23.62 | 30.29 | 23.57 | 27.18 | 23.62 |
| Preact move | 55.53 | 54.50 | 42.67 | 56.17 | 47.32 | 55.34 | 47.53 |
| Preact filter | 26.45 | 24.95 | 20.65 | 26.27 | 20.46 | 24.63 | 20.48 |
| Preact restore | 44.23 | 42.40 | 33.51 | 48.18 | 33.19 | 46.02 | 33.33 |
| Vue load | 57.07 | 56.04 | 38.91 | 56.19 | 38.15 | 56.74 | 38.97 |
| Vue update | 22.20 | 20.87 | 20.29 | 21.58 | 20.66 | 20.88 | 20.54 |
| Vue move | 20.77 | 19.53 | 16.37 | 20.83 | 17.19 | 19.23 | 16.80 |
| Vue filter | 15.70 | 14.63 | 11.79 | 15.75 | 12.07 | 14.49 | 11.94 |
| Vue restore | 23.70 | 22.31 | 16.78 | 26.43 | 17.34 | 22.27 | 17.31 |
| Svelte load | 80.39 | 79.79 | 42.79 | 78.47 | 42.37 | 83.03 | 43.41 |
| Svelte update | 5.67 | 5.64 | 4.82 | 5.74 | 5.00 | 5.82 | 4.88 |
| Svelte move | 2.73 | 2.68 | 4.37 | 2.78 | 4.26 | 2.81 | 4.41 |
| Svelte filter | 5.23 | 5.26 | 5.05 | 5.22 | 4.23 | 7.54 | 4.37 |
| Svelte restore | 20.67 | 19.99 | 10.29 | 19.73 | 12.45 | 21.20 | 12.72 |

The six JS cases used the same balanced order, one warmup and 12 rounds. Every result was checked. The last four columns are seven-round script measurements.

| JavaScript | 08ae1ac | V5 | Blood | 7r base | 7r Blood A | 7r v5 | 7r Blood B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| loop_add_1m | 0.272 | 0.281 | 0.298 | 0.272 | 0.280 | 0.264 | 0.294 |
| obj_alloc_50k | 5.574 | 5.560 | 6.960 | 5.597 | 6.446 | 5.437 | 6.044 |
| prop_read_500k | 0.524 | 0.520 | 14.032 | 0.534 | 14.029 | 0.531 | 14.011 |
| closure_call_200k | 0.714 | 0.786 | 3.837 | 0.733 | 3.901 | 0.734 | 3.942 |
| map_get_set_50k | 4.720 | 4.607 | 7.531 | 4.468 | 7.127 | 3.976 | 6.597 |
| proxy_get_50k | 4.255 | 4.218 | 10.071 | 4.356 | 9.874 | 4.181 | 9.628 |

| DOM, 7 rounds | 08ae1ac | Blood A | V5 | Blood B |
| --- | ---: | ---: | ---: | ---: |
| dom_create_1k | 2.695 | 1.629 | 2.669 | 1.664 |
| dom_clone_1k | 1.357 | 1.057 | 1.296 | 1.111 |
| dom_append_1k | 1.887 | 0.986 | 2.054 | 1.117 |
| dom_remove_333 | 2.323 | 2.898 | 2.291 | 2.934 |
| dom_remove_only_333 | 0.484 | 0.515 | 0.490 | 0.489 |
| dom_insertBefore_move | 0.290 | 0.284 | 0.281 | 0.296 |
| dom_text_patch_1k | 0.819 | 0.615 | 0.801 | 0.595 |
| dom_sibling_walk_10k | 0.467 | 0.462 | 0.473 | 0.460 |
| dom_classname_1k | 0.694 | 0.618 | 0.681 | 0.609 |
| dom_innerHTML_1k | 1.321 | 1.415 | 1.195 | 1.412 |

| Interactions, 8 rounds | 08ae1ac | Blood A | V5 | Blood B |
| --- | ---: | ---: | ---: | ---: |
| Create and lay out 1,000 rows | 3.067 | 2.729 | 2.950 | 2.801 |
| Parse and lay out a 1,000-row template | 1.919 | 2.225 | 1.567 | 2.089 |
| Update 100 of 1,000 live rows | 0.830 | 0.911 | 0.824 | 0.900 |
| Select and read 500 matching rows | 0.539 | 0.443 | 0.492 | 0.440 |
| Dispatch 1,000 bubbling events | 2.823 | 2.248 | 2.902 | 2.384 |
| Restyle and measure 1,000 rows | 0.821 | 0.973 | 0.888 | 1.000 |
| Parse and aggregate 10,000 objects | 2.322 | 4.232 | 2.218 | 4.223 |
| Build, filter and sort 10,000 records | 2.033 | 2.902 | 1.958 | 3.023 |
| Repaint and capture 300 tiles | 2.313 | 2.850 | 2.611 | 2.975 |

| CDP, 24 rounds | 08ae1ac | Blood A | V5 | Blood B |
| --- | ---: | ---: | ---: | ---: |
| Navigate + verify 100 paragraphs | 1.887 | 1.448 | 1.645 | 1.276 |
| Evaluate one expression | 0.203 | 0.217 | 0.194 | 0.207 |
| Query 100 DOM nodes | 0.286 | 0.300 | 0.272 | 0.283 |
| Build and read 200 list items | 0.499 | 0.383 | 0.506 | 0.371 |
| Dispatch 50 DOM events | 0.297 | 0.387 | 0.291 | 0.393 |
| Change style and measure geometry | 0.254 | 0.340 | 0.252 | 0.325 |
| Parse and sum 1,000 integers | 0.258 | 0.371 | 0.258 | 0.370 |
| Capture 640x480 PNG | 0.733 | 0.960 | 0.690 | 0.895 |

Binary SHA-256 prefixes were `babfc5a3a8cd861d` for the baseline, `ee67f3fe8a385fd1` for v5 and `54abd7f0cb42145f` for Blood.

## Repeatability

The two other balanced runs used the same three binaries and 12 rounds each. CPU idle averaged 77.19% in run 2 and 33.30% in run 3.

| Framework task | 2 base | 2 v5 | 2 Blood | 3 base | 3 v5 | 3 Blood |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| React load | 92.38 | 91.59 | 48.71 | 100.21 | 114.94 | 50.74 |
| React update | 30.35 | 29.00 | 24.04 | 33.76 | 37.90 | 24.80 |
| React move | 31.23 | 31.64 | 27.06 | 34.70 | 37.84 | 28.50 |
| React filter | 21.43 | 20.21 | 13.45 | 25.40 | 25.47 | 15.07 |
| React restore | 35.13 | 33.32 | 23.34 | 36.79 | 40.19 | 26.15 |
| Preact load | 61.87 | 60.74 | 43.81 | 62.37 | 60.73 | 44.76 |
| Preact update | 31.67 | 27.55 | 24.48 | 31.13 | 27.82 | 24.92 |
| Preact move | 57.88 | 53.46 | 41.13 | 60.64 | 59.20 | 42.18 |
| Preact filter | 28.86 | 25.88 | 21.36 | 27.79 | 26.35 | 21.62 |
| Preact restore | 47.11 | 44.04 | 33.85 | 47.64 | 44.59 | 34.89 |
| Vue load | 60.83 | 59.48 | 40.94 | 92.51 | 79.73 | 56.09 |
| Vue update | 23.14 | 21.41 | 21.33 | 29.44 | 30.07 | 28.73 |
| Vue move | 22.07 | 19.75 | 17.06 | 34.32 | 23.57 | 20.24 |
| Vue filter | 17.28 | 15.54 | 12.50 | 22.22 | 19.92 | 15.31 |
| Vue restore | 25.34 | 23.68 | 18.11 | 36.02 | 26.60 | 20.47 |
| Svelte load | 84.72 | 84.72 | 44.48 | 85.91 | 87.34 | 45.39 |
| Svelte update | 6.14 | 6.09 | 5.18 | 6.17 | 6.40 | 5.69 |
| Svelte move | 3.25 | 3.34 | 4.30 | 3.43 | 3.52 | 4.89 |
| Svelte filter | 6.06 | 5.98 | 5.48 | 6.28 | 6.45 | 6.02 |
| Svelte restore | 21.07 | 21.63 | 11.37 | 22.25 | 22.51 | 11.82 |

The unmodified two-browser `bench_frameworks.py` driver also ran for 12 rounds per pair, at 86.96% and 76.12% CPU idle. Each pair had its own Blood v0.1.14 control.

| Framework task | 08ae1ac | Blood A | V5 | Blood B |
| --- | ---: | ---: | ---: | ---: |
| React load | 91.79 | 47.51 | 92.08 | 47.45 |
| React update | 30.43 | 23.73 | 28.99 | 23.77 |
| React move | 31.34 | 26.46 | 35.23 | 29.39 |
| React filter | 20.58 | 13.44 | 19.30 | 13.34 |
| React restore | 34.33 | 22.64 | 34.08 | 22.46 |
| Preact load | 58.86 | 42.49 | 56.71 | 42.65 |
| Preact update | 29.49 | 23.09 | 27.06 | 23.17 |
| Preact move | 52.25 | 41.19 | 53.65 | 41.92 |
| Preact filter | 26.39 | 20.52 | 24.83 | 21.08 |
| Preact restore | 44.91 | 33.00 | 43.33 | 34.05 |
| Vue load | 57.48 | 38.70 | 61.77 | 48.49 |
| Vue update | 21.68 | 19.95 | 21.76 | 22.21 |
| Vue move | 20.51 | 16.16 | 20.29 | 17.38 |
| Vue filter | 15.67 | 11.90 | 15.37 | 12.84 |
| Vue restore | 23.69 | 16.84 | 25.83 | 18.20 |
| Svelte load | 80.09 | 43.56 | 87.92 | 43.07 |
| Svelte update | 5.59 | 4.97 | 5.92 | 4.92 |
| Svelte move | 2.82 | 4.24 | 3.04 | 4.27 |
| Svelte filter | 5.28 | 5.14 | 5.69 | 5.59 |
| Svelte restore | 20.82 | 12.19 | 21.75 | 10.55 |

Two exploratory runs preceded the mapped-arguments optimization. They used the same baseline and Blood binaries. Each group lists baseline, earlier candidate and Blood in that order.

| CPU idle | React update | Preact update | Vue update | Svelte update |
| --- | ---: | ---: | ---: | ---: |
| 30.72% | 32.10 / 30.70 / 26.09 | 31.16 / 29.20 / 24.85 | 24.75 / 22.47 / 22.92 | 6.68 / 6.70 / 5.74 |
| 55.88% | 31.08 / 30.48 / 25.00 | 32.01 / 29.23 / 24.75 | 23.99 / 22.85 / 22.48 | 6.20 / 6.16 / 5.51 |
